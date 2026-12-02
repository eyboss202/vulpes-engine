//! Headless rendering tests. They need a wgpu adapter; on machines without
//! a GPU a software adapter (e.g. Mesa lavapipe) is used. If no adapter is
//! available at all the tests are skipped with an explicit message.
//!
//! Every test saves its image to `target/screenshots/render-*.png` for
//! visual inspection.

use std::path::PathBuf;
use std::sync::Arc;

use image::{Rgba, RgbaImage};
use vulpes_core::{AlphaMode, Material, TextureSlot};
use vulpes_render::headless::{GpuTestGuard, gpu_test_guard};
use vulpes_render::{HeadlessGpu, MaterialTextures, OrbitCamera, PreviewRenderer, PreviewShape};

const SIZE: (u32, u32) = (256, 256);

/// A headless GPU that holds the process-wide GPU test lock until dropped
/// (see `GpuTestGuard`: parallel devices crashed lavapipe in CI).
struct TestGpu {
    gpu: HeadlessGpu,
    // Declared last so it is released after the device is dropped.
    _guard: GpuTestGuard,
}

impl std::ops::Deref for TestGpu {
    type Target = HeadlessGpu;
    fn deref(&self) -> &HeadlessGpu {
        &self.gpu
    }
}

fn gpu() -> Option<(TestGpu, PreviewRenderer)> {
    let guard = gpu_test_guard();
    match HeadlessGpu::new() {
        Ok(gpu) => {
            eprintln!("rendering on {}", gpu.adapter);
            let renderer = PreviewRenderer::new(&gpu.device, &gpu.queue);
            Some((TestGpu { gpu, _guard: guard }, renderer))
        }
        Err(e) => {
            eprintln!("SKIPPED: {e}");
            None
        }
    }
}

fn save(name: &str, img: &RgbaImage) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screenshots");
    std::fs::create_dir_all(&dir).unwrap();
    img.save(dir.join(format!("render-{name}.png"))).unwrap();
}

fn render(
    gpu: &HeadlessGpu,
    r: &PreviewRenderer,
    m: &Material,
    tex: &MaterialTextures,
    shape: PreviewShape,
) -> RgbaImage {
    gpu.render_material(r, m, tex, shape, &OrbitCamera::default(), SIZE)
        .expect("render")
}

fn center(img: &RgbaImage) -> [u8; 4] {
    img.get_pixel(img.width() / 2, img.height() / 2).0
}

/// Background pixel on the same row as the center (the background is a
/// vertical gradient).
fn corner(img: &RgbaImage) -> [u8; 4] {
    img.get_pixel(2, img.height() / 2).0
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

#[test]
fn default_material_on_every_shape() {
    let Some((gpu, r)) = gpu() else { return };
    let m = Material::new("Default");
    for shape in PreviewShape::ALL {
        let img = render(&gpu, &r, &m, &MaterialTextures::default(), shape);
        save(&format!("default-{}", shape.label().to_lowercase()), &img);
        // Top-left corner is background for every shape.
        let bg = img.get_pixel(2, 2).0;
        assert!(
            luma(center(&img)) > luma(bg) + 25.0,
            "{shape:?}: object must be visibly lit against the background ({:?} vs {:?})",
            center(&img),
            bg
        );
    }
}

#[test]
fn base_color_factor_tints_the_object() {
    let Some((gpu, r)) = gpu() else { return };
    let mut m = Material::new("Red");
    m.base_color_factor = [0.8, 0.05, 0.05, 1.0];
    let img = render(
        &gpu,
        &r,
        &m,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    save("red", &img);
    let [cr, cg, cb, _] = center(&img);
    assert!(
        cr > cg.saturating_add(40) && cr > cb.saturating_add(40),
        "{:?}",
        center(&img)
    );
}

#[test]
fn metallic_and_roughness_change_the_result() {
    let Some((gpu, r)) = gpu() else { return };
    let mut smooth_metal = Material::new("Chrome");
    smooth_metal.metallic_factor = 1.0;
    smooth_metal.roughness_factor = 0.1;
    let mut rough_plastic = Material::new("Plastic");
    rough_plastic.metallic_factor = 0.0;
    rough_plastic.roughness_factor = 0.9;
    let a = render(
        &gpu,
        &r,
        &smooth_metal,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    let b = render(
        &gpu,
        &r,
        &rough_plastic,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    save("metal-smooth", &a);
    save("plastic-rough", &b);
    let diff: u64 = a
        .pixels()
        .zip(b.pixels())
        .map(|(p, q)| u64::from(p.0[0].abs_diff(q.0[0])))
        .sum();
    assert!(
        diff > 100_000,
        "materials must look different (diff {diff})"
    );
}

#[test]
fn base_color_texture_is_sampled() {
    let Some((gpu, r)) = gpu() else { return };
    let checker = RgbaImage::from_fn(64, 64, |x, y| {
        if (x / 8 + y / 8) % 2 == 0 {
            Rgba([230, 230, 230, 255])
        } else {
            Rgba([20, 60, 200, 255])
        }
    });
    let mut tex = MaterialTextures::default();
    tex.set(TextureSlot::BaseColor, Arc::new(checker));
    let mut m = Material::new("Checker");
    m.base_color_factor = [1.0; 4];
    let img = render(&gpu, &r, &m, &tex, PreviewShape::Cube);
    save("checker-cube", &img);
    // A textured face shows both bright and blue texels.
    let (mut bright, mut blue) = (0, 0);
    for p in img.pixels() {
        if p.0[0] > 150 && p.0[2] > 150 {
            bright += 1;
        }
        if p.0[2] > p.0[0].saturating_add(40) {
            blue += 1;
        }
    }
    assert!(bright > 500 && blue > 500, "bright {bright}, blue {blue}");
}

#[test]
fn alpha_mask_discards_and_emissive_glows() {
    let Some((gpu, r)) = gpu() else { return };
    let mut hidden = Material::new("Masked");
    hidden.alpha_mode = AlphaMode::Mask;
    hidden.alpha_cutoff = 0.5;
    hidden.base_color_factor = [1.0, 1.0, 1.0, 0.2];
    let img = render(
        &gpu,
        &r,
        &hidden,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    save("masked", &img);
    let bg = luma(corner(&img));
    assert!(
        (luma(center(&img)) - bg).abs() < 8.0,
        "masked object must not be drawn"
    );

    let mut blend = Material::new("Glass");
    blend.alpha_mode = AlphaMode::Blend;
    blend.base_color_factor = [1.0, 1.0, 1.0, 0.3];
    let img = render(
        &gpu,
        &r,
        &blend,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    save("blend", &img);
    let c = luma(center(&img));
    assert!(c > bg + 5.0, "blended object is visible");

    let mut glow = Material::new("Glow");
    glow.base_color_factor = [0.0, 0.0, 0.0, 1.0];
    glow.emissive_factor = [0.0, 2.0, 0.0];
    let img = render(
        &gpu,
        &r,
        &glow,
        &MaterialTextures::default(),
        PreviewShape::Sphere,
    );
    save("emissive", &img);
    let [cr, cg, _, _] = center(&img);
    assert!(cg > 150 && cg > cr.saturating_add(80), "{:?}", center(&img));
}

#[test]
fn double_sided_plane_is_visible_from_below() {
    let Some((gpu, r)) = gpu() else { return };
    let below = OrbitCamera {
        pitch: -0.6,
        ..OrbitCamera::default()
    };
    let mut m = Material::new("Leaf");
    m.base_color_factor = [0.2, 0.7, 0.2, 1.0];
    let single = gpu
        .render_material(
            &r,
            &m,
            &MaterialTextures::default(),
            PreviewShape::Plane,
            &below,
            SIZE,
        )
        .unwrap();
    m.double_sided = true;
    let double = gpu
        .render_material(
            &r,
            &m,
            &MaterialTextures::default(),
            PreviewShape::Plane,
            &below,
            SIZE,
        )
        .unwrap();
    save("plane-below-single", &single);
    save("plane-below-double", &double);
    assert!(
        (luma(center(&single)) - luma(corner(&single))).abs() < 8.0,
        "back face culled"
    );
    // The back face is lit only by the dim "ground" ambient light, but it is
    // drawn and keeps its green tint.
    let [r_, g_, _, _] = center(&double);
    assert!(
        g_ > r_.saturating_add(4),
        "double-sided back face drawn: {:?}",
        center(&double)
    );
    assert_ne!(center(&double), center(&single));
}

#[test]
fn imported_mesh_is_framed_and_lit() {
    let Some((gpu, r)) = gpu() else { return };
    // A large box far from the origin, as an imported glTF mesh might be
    // (units in centimetres, placed off-centre). Built through the core
    // geometry type so the core → render conversion is exercised.
    let cube = PreviewShape::Cube.mesh();
    let mut g = vulpes_core::MeshGeometry::default();
    for v in &cube.vertices {
        let p = v.position;
        g.positions
            .push([p[0] * 60.0 + 500.0, p[1] * 60.0 - 200.0, p[2] * 60.0]);
        g.normals.push(v.normal);
        g.uvs.push(v.uv);
        g.tangents.push(v.tangent);
    }
    g.indices = cube.indices.clone();
    let mesh = r.upload_mesh(&gpu.device, &g);
    assert!(mesh.bounds.0.x > 400.0, "bounds come from the data");

    let mut m = Material::new("Painted");
    m.base_color_factor = [0.2, 0.6, 0.9, 1.0];
    let img = gpu
        .render_material(
            &r,
            &m,
            &MaterialTextures::default(),
            &mesh,
            &OrbitCamera::default(),
            SIZE,
        )
        .expect("render");
    save("imported-mesh", &img);
    let c = center(&img);
    assert!(
        c[2] > c[0] && luma(c) > luma(corner(&img)) + 10.0,
        "the mesh fills the centre: {c:?} vs background {:?}",
        corner(&img)
    );
}

mod scenes {
    use super::*;
    use vulpes_core::{AssetDatabase, MeshRenderer, Project, Scene, ops};
    use vulpes_render::{PreviewTarget, SceneRenderer};

    fn project_with_cube() -> (tempfile::TempDir, Project, vulpes_core::AssetId) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("P"), "P").unwrap();
        let file = dir.path().join("Cube.gltf");
        std::fs::write(&file, PreviewShape::Cube.mesh().to_gltf("Cube")).unwrap();
        let (_, mesh) = ops::import_mesh(&p, &file, None).unwrap();
        (dir, p, mesh.id)
    }

    fn render_scene(
        gpu: &HeadlessGpu,
        r: &PreviewRenderer,
        sr: &mut SceneRenderer,
        p: &Project,
        scene: &Scene,
        overrides: &[&Material],
    ) -> (RgbaImage, vulpes_render::SceneRenderInfo) {
        let db = AssetDatabase::scan(p).unwrap();
        let target = PreviewTarget::new(&gpu.device, SIZE.0, SIZE.1);
        // Frame using a first pass's bounds.
        let mut camera = OrbitCamera::default();
        for _ in 0..2 {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let info = sr.render(
                r,
                &gpu.device,
                &gpu.queue,
                &mut enc,
                &target,
                p.root(),
                scene,
                &db,
                overrides,
                &camera,
            );
            gpu.queue.submit([enc.finish()]);
            if let Some((lo, hi)) = info.bounds {
                camera = OrbitCamera::framing((lo + hi) * 0.5, (hi - lo).length() * 0.5);
                camera.yaw = 0.0;
                camera.pitch = 0.3;
            }
        }
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let info = sr.render(
            r,
            &gpu.device,
            &gpu.queue,
            &mut enc,
            &target,
            p.root(),
            scene,
            &db,
            overrides,
            &camera,
        );
        gpu.queue.submit([enc.finish()]);
        (gpu.read_texture(&target.color).unwrap(), info)
    }

    #[test]
    fn two_objects_with_their_own_materials_and_transforms() {
        let Some((gpu, r)) = gpu() else { return };
        let (_d, p, cube) = project_with_cube();
        let (path, mut red) = ops::create_material(&p, None, "Red").unwrap();
        red.base_color_factor = [0.9, 0.05, 0.05, 1.0];
        red.save(&path.to_fs(p.root())).unwrap();
        let (path, mut blue) = ops::create_material(&p, None, "Blue").unwrap();
        blue.base_color_factor = [0.05, 0.1, 0.9, 1.0];
        blue.save(&path.to_fs(p.root())).unwrap();

        let mut scene = Scene::new("Two");
        for (name, x, mat) in [("Left", -1.3, red.id), ("Right", 1.3, blue.id)] {
            let id = scene.add_entity(name, None);
            let e = scene.entity_mut(id).unwrap();
            e.translation = [x, 0.0, 0.0];
            e.mesh_renderer = Some(MeshRenderer {
                mesh: cube,
                material: Some(mat),
            });
        }
        let mut sr = SceneRenderer::default();
        let (img, info) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[]);
        save("scene-two-cubes", &img);
        assert_eq!(info.drawn, 2);
        assert!(info.problems.is_empty(), "{:?}", info.problems);
        assert_eq!(info.triangles, 24, "two cubes of 12 triangles");
        assert_eq!((info.lights, info.lights_dropped), (1, 0), "the sun");
        assert!(info.shadows);
        let (lo, hi) = info.bounds.unwrap();
        assert!(
            (lo.x + 2.1).abs() < 1e-3 && (hi.x - 2.1).abs() < 1e-3,
            "{lo} {hi}"
        );
        let (w, h) = (img.width(), img.height());
        let left = img.get_pixel(w / 4, h / 2).0;
        let right = img.get_pixel(3 * w / 4, h / 2).0;
        assert!(left[0] > left[2] + 30, "left is red: {left:?}");
        assert!(right[2] > right[0] + 30, "right is blue: {right:?}");

        // An unsaved override replaces the material on disk.
        let mut green = blue.clone();
        green.base_color_factor = [0.05, 0.9, 0.05, 1.0];
        let (img, _) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[&green]);
        let right = img.get_pixel(3 * w / 4, h / 2).0;
        assert!(right[1] > right[2] + 30, "override is used: {right:?}");
    }

    #[test]
    fn exposure_brightens_and_darkens_objects_and_sky() {
        let Some((gpu, r)) = gpu() else { return };
        let (_d, p, cube) = project_with_cube();
        let mut scene = Scene::new("Exposed");
        let id = scene.add_entity("Box", None);
        scene.entity_mut(id).unwrap().mesh_renderer = Some(MeshRenderer {
            mesh: cube,
            material: None,
        });
        let mut shots = Vec::new();
        for ev in [0.0, 2.0, -2.0] {
            scene.environment.as_mut().unwrap().exposure = ev;
            let mut sr = SceneRenderer::default();
            let (img, _) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[]);
            // The object in the middle, the sky at the top edge.
            let sky = img.get_pixel(img.width() / 2, 2).0;
            shots.push((luma(center(&img)), luma(sky)));
            if ev != 0.0 {
                save(&format!("scene-exposure-{ev:+}"), &img);
            }
        }
        let [(object, sky), (object_up, sky_up), (object_down, sky_down)] = shots[..] else {
            unreachable!()
        };
        assert!(object_up > object + 10.0, "+2 EV: {object} -> {object_up}");
        assert!(
            object_down < object - 10.0,
            "-2 EV: {object} -> {object_down}"
        );
        assert!(
            sky_up >= sky && sky_down < sky - 10.0,
            "sky: {sky_down} {sky} {sky_up}"
        );
    }

    #[test]
    fn missing_assets_are_reported_and_lights_change_shading() {
        let Some((gpu, r)) = gpu() else { return };
        let (_d, p, cube) = project_with_cube();
        let mut scene = Scene::new("S");
        let id = scene.add_entity("Box", None);
        scene.entity_mut(id).unwrap().mesh_renderer = Some(MeshRenderer {
            mesh: cube,
            material: Some(vulpes_core::AssetId::new()),
        });
        let ghost = scene.add_entity("Ghost", None);
        scene.entity_mut(ghost).unwrap().mesh_renderer = Some(MeshRenderer {
            mesh: vulpes_core::AssetId::new(),
            material: None,
        });
        let mut sr = SceneRenderer::default();
        let (lit, info) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[]);
        assert_eq!(info.drawn, 1);
        assert_eq!(info.problems.len(), 2, "{:?}", info.problems);
        assert!(
            info.problems
                .iter()
                .any(|m| m.contains("'Ghost' is not drawn"))
        );

        // Turning the sun off darkens the object.
        for e in &mut scene.entities {
            if let Some(l) = &mut e.light {
                l.intensity = 0.0;
            }
        }
        let (dark, _) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[]);
        save("scene-lit", &lit);
        save("scene-unlit", &dark);
        assert!(luma(center(&lit)) > luma(center(&dark)) + 20.0);

        // Lights beyond the limit are counted as dropped.
        for i in 0..10 {
            let lamp = scene.add_entity(format!("Lamp {i}"), None);
            scene.entity_mut(lamp).unwrap().light = Some(vulpes_core::Light::point());
        }
        let (_, info) = render_scene(&gpu, &r, &mut sr, &p, &scene, &[]);
        assert_eq!((info.lights, info.lights_dropped), (9, 2));
        assert_eq!(info.triangles, 12);
    }

    /// A dark scene (sun off) with a large ground plane and one extra light
    /// entity; returns the luminance at two ground points.
    fn ground_lit_by(light: vulpes_core::Light, rotation: glam::Quat, at: [f32; 2]) -> (f32, f32) {
        let (gpu, r) = gpu().expect("checked by caller");
        let (dir, p, _) = project_with_cube();
        let file = dir.path().join("Plane.gltf");
        std::fs::write(&file, PreviewShape::Plane.mesh().to_gltf("Plane")).unwrap();
        let (_, plane) = ops::import_mesh(&p, &file, None).unwrap();
        let mut scene = Scene::new("Night");
        scene.entities[0].light.as_mut().unwrap().intensity = 0.0;
        let g = scene.add_entity("Ground", None);
        let e = scene.entity_mut(g).unwrap();
        e.scale = [4.0, 1.0, 4.0];
        e.mesh_renderer = Some(MeshRenderer {
            mesh: plane.id,
            material: None,
        });
        let lamp = scene.add_entity("Lamp", None);
        let e = scene.entity_mut(lamp).unwrap();
        e.translation = [0.0, 1.0, 0.0];
        e.rotation = rotation.to_array();
        e.light = Some(light);
        let db = AssetDatabase::scan(&p).unwrap();
        let target = PreviewTarget::new(&gpu.device, SIZE.0, SIZE.1);
        let camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.9,
            distance: 9.0,
            max_distance: 30.0,
            ..OrbitCamera::default()
        };
        let mut sr = SceneRenderer::default();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        sr.render(
            &r,
            &gpu.device,
            &gpu.queue,
            &mut enc,
            &target,
            p.root(),
            &scene,
            &db,
            &[],
            &camera,
        );
        gpu.queue.submit([enc.finish()]);
        let img = gpu.read_texture(&target.color).unwrap();
        save(
            &format!(
                "scene-{:?}-light",
                scene.entities[2].light.as_ref().unwrap().kind
            )
            .to_lowercase(),
            &img,
        );
        let vp = camera.view_proj(1.0);
        let lum = |x: f32| {
            let s = vp.project_point3(glam::Vec3::new(x, 0.0, 0.0));
            let px = ((s.x + 1.0) * 0.5 * SIZE.0 as f32) as u32;
            let py = ((1.0 - s.y) * 0.5 * SIZE.1 as f32) as u32;
            luma(img.get_pixel(px, py).0)
        };
        (lum(at[0]), lum(at[1]))
    }

    #[test]
    fn point_lights_fall_off_with_distance() {
        if gpu().is_none() {
            return;
        }
        let (near, far) = ground_lit_by(
            vulpes_core::Light::point(),
            glam::Quat::IDENTITY,
            [0.0, 2.4],
        );
        assert!(near > far + 40.0, "near {near} far {far}");
    }

    #[test]
    fn spot_lights_only_light_their_cone() {
        if gpu().is_none() {
            return;
        }
        // Pointing straight down: -Z rotated onto -Y.
        let down = glam::Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let mut spot = vulpes_core::Light::spot();
        spot.inner_cone_degrees = Some(15.0);
        spot.outer_cone_degrees = Some(20.0);
        let (inside, outside) = ground_lit_by(spot, down, [0.0, 1.2]);
        assert!(inside > outside + 40.0, "inside {inside} outside {outside}");
    }

    #[test]
    fn objects_cast_shadows_on_others() {
        let Some((gpu, r)) = gpu() else { return };
        let (dir, p, cube) = project_with_cube();
        let file = dir.path().join("Plane.gltf");
        std::fs::write(&file, PreviewShape::Plane.mesh().to_gltf("Plane")).unwrap();
        let (_, plane) = ops::import_mesh(&p, &file, None).unwrap();

        let mut scene = Scene::new("Shadows");
        // The sun shines from +X and above, so the cube's shadow falls to -X.
        let towards_light = glam::Vec3::new(1.0, 1.0, 0.0).normalize();
        scene.entities[0].rotation =
            glam::Quat::from_rotation_arc(glam::Vec3::Z, towards_light).to_array();
        let ground = scene.add_entity("Ground", None);
        let e = scene.entity_mut(ground).unwrap();
        e.scale = [3.0, 1.0, 3.0];
        e.mesh_renderer = Some(MeshRenderer {
            mesh: plane.id,
            material: None,
        });
        let b = scene.add_entity("Box", None);
        let e = scene.entity_mut(b).unwrap();
        e.translation = [0.0, 1.0, 0.0];
        e.mesh_renderer = Some(MeshRenderer {
            mesh: cube,
            material: None,
        });

        let db = AssetDatabase::scan(&p).unwrap();
        let target = PreviewTarget::new(&gpu.device, SIZE.0, SIZE.1);
        let camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.6,
            distance: 9.0,
            max_distance: 30.0,
            ..OrbitCamera::default()
        };
        let mut sr = SceneRenderer::default();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        sr.render(
            &r,
            &gpu.device,
            &gpu.queue,
            &mut enc,
            &target,
            p.root(),
            &scene,
            &db,
            &[],
            &camera,
        );
        gpu.queue.submit([enc.finish()]);
        let img = gpu.read_texture(&target.color).unwrap();
        save("scene-shadow", &img);

        let vp = camera.view_proj(1.0);
        let pixel = |x: f32| {
            let s = vp.project_point3(glam::Vec3::new(x, 0.0, 0.3));
            let px = ((s.x + 1.0) * 0.5 * SIZE.0 as f32) as u32;
            let py = ((1.0 - s.y) * 0.5 * SIZE.1 as f32) as u32;
            img.get_pixel(px, py).0
        };
        let shadowed = pixel(-2.0);
        let lit = pixel(2.5);
        assert!(
            luma(lit) > luma(shadowed) + 25.0,
            "lit {lit:?} vs shadowed {shadowed:?}"
        );
    }
}

#[test]
fn ground_grid_is_drawn_in_scene_views() {
    let Some((gpu, r)) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let p = vulpes_core::Project::create(&dir.path().join("P"), "P").unwrap();
    let mut scene = vulpes_core::Scene::new("Empty");
    scene.environment = None;
    let db = vulpes_core::AssetDatabase::scan(&p).unwrap();
    let target = vulpes_render::PreviewTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut sr = vulpes_render::SceneRenderer::default();
    sr.show_grid = true;
    let camera = OrbitCamera {
        pitch: 0.5,
        distance: 8.0,
        ..OrbitCamera::default()
    };
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    sr.render(
        &r,
        &gpu.device,
        &gpu.queue,
        &mut enc,
        &target,
        p.root(),
        &scene,
        &db,
        &[],
        &camera,
    );
    gpu.queue.submit([enc.finish()]);
    let img = gpu.read_texture(&target.color).unwrap();
    save("grid", &img);
    // Grid lines make the ground visibly different from the plain
    // background gradient.
    let lines = (SIZE.1 / 2..SIZE.1)
        .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .filter(|(x, y)| {
            let p = img.get_pixel(*x, *y).0;
            let bg = img.get_pixel(*x, 2).0;
            luma(p) > luma(bg) + 25.0
        })
        .count();
    assert!(lines > 500, "grid pixels: {lines}");

    // With objects, shadows and a framed camera (as in the Editor).
    let file = dir.path().join("Plane.gltf");
    std::fs::write(&file, PreviewShape::Plane.mesh().to_gltf("Plane")).unwrap();
    let (_, plane) = vulpes_core::ops::import_mesh(&p, &file, None).unwrap();
    let mut scene = vulpes_core::Scene::new("Ground");
    let g = scene.add_entity("Ground", None);
    let e = scene.entity_mut(g).unwrap();
    e.scale = [3.0, 1.0, 2.0];
    e.mesh_renderer = Some(vulpes_core::MeshRenderer {
        mesh: plane.id,
        material: None,
    });
    let db = vulpes_core::AssetDatabase::scan(&p).unwrap();
    let camera = OrbitCamera::framing(glam::Vec3::ZERO, 4.3);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    sr.render(
        &r,
        &gpu.device,
        &gpu.queue,
        &mut enc,
        &target,
        p.root(),
        &scene,
        &db,
        &[],
        &camera,
    );
    gpu.queue.submit([enc.finish()]);
    let img = gpu.read_texture(&target.color).unwrap();
    save("grid-with-objects", &img);
}

#[test]
fn scene_environment_is_the_background_and_lights_metals() {
    let Some((gpu, r)) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let p = vulpes_core::Project::create(&dir.path().join("P"), "P").unwrap();
    let file = dir.path().join("Sphere.gltf");
    std::fs::write(&file, PreviewShape::Sphere.mesh().to_gltf("Sphere")).unwrap();
    let (_, sphere) = vulpes_core::ops::import_mesh(&p, &file, None).unwrap();
    let (mpath, mut chrome) = vulpes_core::ops::create_material(&p, None, "Chrome").unwrap();
    chrome.metallic_factor = 1.0;
    chrome.roughness_factor = 0.05;
    chrome.base_color_factor = [0.95, 0.95, 0.95, 1.0];
    chrome.save(&mpath.to_fs(p.root())).unwrap();

    let mut scene = vulpes_core::Scene::new("Sky");
    scene.entities[0].light.as_mut().unwrap().intensity = 0.0;
    let id = scene.add_entity("Ball", None);
    scene.entity_mut(id).unwrap().mesh_renderer = Some(vulpes_core::MeshRenderer {
        mesh: sphere.id,
        material: Some(chrome.id),
    });
    let db = vulpes_core::AssetDatabase::scan(&p).unwrap();
    let target = vulpes_render::PreviewTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut sr = vulpes_render::SceneRenderer::default();
    let camera = OrbitCamera::default();
    let mut shot = |scene: &vulpes_core::Scene| {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        sr.render(
            &r,
            &gpu.device,
            &gpu.queue,
            &mut enc,
            &target,
            p.root(),
            scene,
            &db,
            &[],
            &camera,
        );
        gpu.queue.submit([enc.finish()]);
        gpu.read_texture(&target.color).unwrap()
    };
    let sky = shot(&scene);
    save("scene-environment", &sky);
    let mut plain = scene.clone();
    plain.environment = None;
    let theme = shot(&plain);

    let top = |img: &RgbaImage| img.get_pixel(SIZE.0 / 2, 3).0;
    assert!(luma(top(&sky)) > luma(top(&theme)) + 40.0, "sky background");
    assert!(top(&sky)[2] > top(&sky)[0], "the default sky is blue");
    // With the sun off, the chrome ball shows the environment.
    assert!(luma(center(&sky)) > luma(center(&theme)) + 20.0);
}
