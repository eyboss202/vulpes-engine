//! Rendering scene assets: resolves a `vulpes_core::Scene`'s meshes and
//! materials (by UUID, through the asset database), keeps their GPU
//! versions cached, and draws every mesh renderer with its world
//! transform, lit by the scene's first directional light.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use glam::{Mat4, Vec3};
use vulpes_core::{
    AssetDatabase, AssetId, EntityId, LightKind, Material, ProjectPath, Scene, TextureSlot,
};

use crate::camera::Camera;
use crate::preview::{
    DrawItem, GpuMaterial, GpuMesh, Lighting, MAX_PUNCTUAL_LIGHTS, PreviewRenderer, PreviewTarget,
    PunctualLight,
};
use crate::textures::{MaterialTextures, TextureCache};

type FileStamp = (PathBuf, Option<SystemTime>, u64);

fn stamp(path: &Path) -> FileStamp {
    let meta = std::fs::metadata(path).ok();
    (
        path.to_path_buf(),
        meta.as_ref().and_then(|m| m.modified().ok()),
        meta.as_ref().map(|m| m.len()).unwrap_or(0),
    )
}

struct CachedMaterial {
    material: Material,
    paths: Vec<Option<ProjectPath>>,
    textures: MaterialTextures,
    gpu: GpuMaterial,
}

/// What the last [`SceneRenderer::render`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneRenderInfo {
    /// World-space bounds of everything drawn (for framing the camera).
    pub bounds: Option<(Vec3, Vec3)>,
    /// World-space bounds of each drawn entity (for picking).
    pub entity_bounds: Vec<(EntityId, Vec3, Vec3)>,
    /// Number of objects drawn.
    pub drawn: usize,
    /// Triangles in the objects drawn (each object counted once, not per
    /// pass).
    pub triangles: u64,
    /// Lights used: the directional light (if the scene has one) plus the
    /// point and spot lights, at most [`MAX_PUNCTUAL_LIGHTS`] of them.
    pub lights: usize,
    /// Lights in the scene that were left out because of the limit.
    pub lights_dropped: usize,
    /// The directional light cast shadows (a shadow map was rendered for
    /// the opaque and masked objects).
    pub shadows: bool,
    /// Problems: missing meshes or materials, unloadable files.
    pub problems: Vec<String>,
}

/// GPU caches for drawing scenes.
#[derive(Default)]
pub struct SceneRenderer {
    meshes: HashMap<AssetId, (FileStamp, Result<GpuMesh, String>)>,
    materials: HashMap<AssetId, CachedMaterial>,
    default_material: Option<GpuMaterial>,
    textures: TextureCache,
    check_textures: bool,
    /// Draw the ground grid (editor views).
    pub show_grid: bool,
}

impl std::fmt::Debug for SceneRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneRenderer")
            .field("meshes", &self.meshes.len())
            .field("materials", &self.materials.len())
            .finish_non_exhaustive()
    }
}

/// The lighting a scene defines: its first directional light (in entity
/// order; `fallback` if it has none) with shadows, plus up to
/// [`MAX_PUNCTUAL_LIGHTS`] point and spot lights.
pub fn scene_lighting(scene: &Scene, fallback: &Lighting) -> Lighting {
    let world = scene.world_transforms();
    let intensity_of = |l: &vulpes_core::Light| {
        if l.intensity.is_finite() {
            l.intensity.max(0.0)
        } else {
            0.0
        }
    };
    let mut lighting = scene
        .entities
        .iter()
        .find_map(|e| {
            let light = e
                .light
                .as_ref()
                .filter(|l| l.kind == LightKind::Directional)?;
            let m = world.get(&e.id)?;
            // The light shines along the entity's -Z axis, so the direction
            // towards the light is +Z.
            let towards = m.transform_vector3(Vec3::Z).normalize_or(Vec3::Y);
            Some(Lighting {
                light_direction: towards,
                light_color: Vec3::from(light.color).max(Vec3::ZERO) * intensity_of(light),
                shadows: true,
                ..*fallback
            })
        })
        .unwrap_or(*fallback);
    let mut count = 0;
    for e in &scene.entities {
        if count == MAX_PUNCTUAL_LIGHTS {
            break;
        }
        let Some(light) = e
            .light
            .as_ref()
            .filter(|l| l.kind != LightKind::Directional)
        else {
            continue;
        };
        let Some(m) = world.get(&e.id) else { continue };
        let (inner, outer) = light.cone_degrees();
        lighting.punctual[count] = PunctualLight {
            position: m.transform_point3(Vec3::ZERO),
            direction: m.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
            color: Vec3::from(light.color).max(Vec3::ZERO) * intensity_of(light),
            range: light.range(),
            spot: (light.kind == LightKind::Spot).then(|| {
                let outer = outer.clamp(0.1, 89.0);
                (inner.clamp(0.0, outer).to_radians(), outer.to_radians())
            }),
        };
        count += 1;
    }
    lighting.punctual_count = count;
    if let Some(env) = &scene.environment {
        let k = if env.intensity.is_finite() {
            env.intensity.max(0.0)
        } else {
            0.0
        };
        let c = |v: [f32; 3]| Vec3::from(v).max(Vec3::ZERO);
        lighting.sky = c(env.sky_color) * k;
        lighting.horizon = c(env.horizon_color) * k;
        lighting.ground = c(env.ground_color) * k;
        lighting.sky_background =
            Some([c(env.sky_color), c(env.horizon_color), c(env.ground_color)]);
        lighting.exposure = if env.exposure.is_finite() {
            let max = vulpes_core::scene::MAX_EXPOSURE;
            env.exposure.clamp(-max, max).exp2()
        } else {
            1.0
        };
    }
    lighting
}

fn world_bounds(model: Mat4, (min, max): (Vec3, Vec3)) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let c = Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        let p = model.transform_point3(c);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

impl SceneRenderer {
    /// Re-checks texture and mesh files on the next render (call when files
    /// may have changed). Only changed files are loaded again.
    pub fn reload_files(&mut self) {
        self.check_textures = true;
    }

    fn mesh(
        &mut self,
        renderer: &PreviewRenderer,
        device: &wgpu::Device,
        root: &Path,
        db: &AssetDatabase,
        id: AssetId,
    ) -> Result<(), String> {
        let entry = db
            .mesh(id)
            .ok_or_else(|| format!("mesh {id} is not in the project"))?;
        let mesh = entry.mesh().expect("filtered to meshes");
        let path = mesh.source_path(root, &entry.path)?;
        let key = stamp(&path);
        if self.meshes.get(&id).is_some_and(|(k, _)| *k == key) {
            return self.meshes[&id]
                .1
                .as_ref()
                .map(|_| ())
                .map_err(Clone::clone);
        }
        let result = vulpes_core::mesh::load_geometry(&path)
            .map(|g| renderer.upload_mesh(device, &g))
            .map_err(|e| format!("mesh '{}': {e}", mesh.name));
        let out = result.as_ref().map(|_| ()).map_err(Clone::clone);
        self.meshes.insert(id, (key, result));
        out
    }

    fn material(
        &mut self,
        renderer: &PreviewRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        root: &Path,
        material: &Material,
        check_textures: bool,
    ) -> Vec<(TextureSlot, String)> {
        let paths: Vec<Option<ProjectPath>> = TextureSlot::ALL
            .iter()
            .map(|s| material.texture(*s).cloned())
            .collect();
        if let Some(c) = self.materials.get_mut(&material.id) {
            let mut rebuild = c.paths != paths;
            let mut textures = None;
            if !rebuild && check_textures {
                let t = self.textures.load_material(root, material);
                rebuild = !t.same_as(&c.textures);
                textures = Some(t);
            }
            if !rebuild {
                if c.material != *material {
                    renderer.update_factors(queue, &mut c.gpu, material);
                    c.material = material.clone();
                }
                return c.textures.errors.clone();
            }
            let textures = textures.unwrap_or_else(|| self.textures.load_material(root, material));
            c.gpu = renderer.create_material(device, queue, material, &textures);
            c.material = material.clone();
            c.paths = paths;
            c.textures = textures;
            return c.textures.errors.clone();
        }
        let textures = self.textures.load_material(root, material);
        let gpu = renderer.create_material(device, queue, material, &textures);
        let errors = textures.errors.clone();
        self.materials.insert(
            material.id,
            CachedMaterial {
                material: material.clone(),
                paths,
                textures,
                gpu,
            },
        );
        errors
    }

    /// Draws `scene` into `target`. Materials are taken from `overrides`
    /// first (e.g. a material being edited and not yet saved), then from
    /// `db`. Entities whose mesh cannot be found or loaded are skipped and
    /// reported in [`SceneRenderInfo::problems`].
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        renderer: &PreviewRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &PreviewTarget,
        project_root: &Path,
        scene: &Scene,
        db: &AssetDatabase,
        overrides: &[&Material],
        camera: &dyn Camera,
    ) -> SceneRenderInfo {
        let check = std::mem::take(&mut self.check_textures);
        if check {
            // Mesh stamps are compared on every render anyway.
            self.meshes.retain(|id, _| db.mesh(*id).is_some());
        }
        if self.default_material.is_none() {
            self.default_material = Some(renderer.create_material(
                device,
                queue,
                &Material::new("Default"),
                &MaterialTextures::default(),
            ));
        }
        let mut info = SceneRenderInfo::default();
        let world = scene.world_transforms();

        // Resolve and upload everything first; then borrow the caches for
        // drawing.
        let mut plan: Vec<(EntityId, AssetId, Option<AssetId>, Mat4)> = Vec::new();
        for e in &scene.entities {
            let Some(r) = &e.mesh_renderer else { continue };
            if let Err(problem) = self.mesh(renderer, device, project_root, db, r.mesh) {
                info.problems
                    .push(format!("'{}' is not drawn: {problem}", e.name));
                continue;
            }
            let material = match r.material {
                None => None,
                Some(id) => {
                    let found = overrides
                        .iter()
                        .find(|m| m.id == id)
                        .map(|m| (*m).clone())
                        .or_else(|| db.material(id).cloned());
                    match found {
                        Some(m) => {
                            for (slot, err) in
                                self.material(renderer, device, queue, project_root, &m, check)
                            {
                                info.problems.push(format!(
                                    "'{}': {} texture: {err}",
                                    e.name,
                                    slot.label()
                                ));
                            }
                            Some(id)
                        }
                        None => {
                            info.problems.push(format!(
                                "'{}' uses material {id}, which is not in the project; drawn with the default material",
                                e.name
                            ));
                            None
                        }
                    }
                }
            };
            let model = world.get(&e.id).copied().unwrap_or(Mat4::IDENTITY);
            plan.push((e.id, r.mesh, material, model));
        }

        let default = self.default_material.as_ref().expect("created above");
        let mut items = Vec::with_capacity(plan.len());
        for (entity, mesh_id, material_id, model) in &plan {
            let Some((_, Ok(mesh))) = self.meshes.get(mesh_id) else {
                continue;
            };
            let material = material_id
                .and_then(|id| self.materials.get(&id))
                .map(|c| &c.gpu)
                .unwrap_or(default);
            let (lo, hi) = world_bounds(*model, mesh.bounds);
            info.entity_bounds.push((*entity, lo, hi));
            info.bounds = Some(match info.bounds {
                Some((a, b)) => (a.min(lo), b.max(hi)),
                None => (lo, hi),
            });
            info.triangles += u64::from(mesh.triangle_count());
            items.push(DrawItem {
                mesh,
                material,
                model: *model,
            });
        }
        info.drawn = items.len();
        let lighting = scene_lighting(scene, &renderer.lighting);
        let kinds = |directional: bool| {
            scene
                .entities
                .iter()
                .filter_map(|e| e.light.as_ref())
                .filter(|l| (l.kind == LightKind::Directional) == directional)
                .count()
        };
        let punctual = kinds(false);
        info.lights = kinds(true).min(1) + lighting.punctual_count;
        info.lights_dropped = punctual - lighting.punctual_count;
        info.shadows = lighting.shadows && items.iter().any(|i| i.material.casts_shadow());
        renderer.render_items(
            device,
            queue,
            encoder,
            target,
            &items,
            camera,
            &lighting,
            self.show_grid,
        );
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;
    use vulpes_core::Light;

    #[test]
    fn lighting_follows_the_first_light_entity() {
        let fallback = Lighting::default();
        let mut scene = Scene::new("S");
        scene.entities.clear();
        scene.environment = None;
        assert_eq!(scene_lighting(&scene, &fallback), fallback);

        let id = scene.add_entity("Lamp", None);
        let e = scene.entity_mut(id).unwrap();
        e.light = Some(Light {
            color: [1.0, 0.5, 0.0],
            intensity: 2.0,
            ..Light::default()
        });
        // Rotate so -Z points straight down: the light comes from above.
        e.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2).to_array();
        let l = scene_lighting(&scene, &fallback);
        assert!((l.light_direction - Vec3::Y).length() < 1e-4, "{l:?}");
        assert_eq!(l.light_color, Vec3::new(2.0, 1.0, 0.0));
    }

    #[test]
    fn world_bounds_cover_rotated_boxes() {
        let m = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4);
        let (lo, hi) = world_bounds(m, (Vec3::splat(-1.0), Vec3::splat(1.0)));
        assert!((hi.x - 2f32.sqrt()).abs() < 1e-4);
        assert!((lo.y + 1.0).abs() < 1e-4);
    }

    #[test]
    fn punctual_lights_are_collected_up_to_the_limit() {
        let mut scene = Scene::new("S");
        for i in 0..10 {
            let id = scene.add_entity(format!("Lamp {i}"), None);
            let e = scene.entity_mut(id).unwrap();
            e.translation = [i as f32, 2.0, 0.0];
            e.light = Some(if i % 2 == 0 {
                Light::point()
            } else {
                Light::spot()
            });
        }
        let l = scene_lighting(&scene, &Lighting::default());
        assert!(l.shadows, "the sun is still the directional light");
        assert_eq!(l.punctual_count, MAX_PUNCTUAL_LIGHTS);
        assert_eq!(l.punctual[0].position, Vec3::new(0.0, 2.0, 0.0));
        assert!(l.punctual[0].spot.is_none());
        let (inner, outer) = l.punctual[1].spot.unwrap();
        assert!(inner < outer);
        assert_eq!(l.punctual[1].direction, Vec3::NEG_Z);
    }

    #[test]
    fn environment_sets_ambient_and_background() {
        let mut scene = Scene::new("Sky");
        let env = scene.environment.clone().unwrap();
        let l = scene_lighting(&scene, &Lighting::default());
        assert_eq!(l.sky, Vec3::from(env.sky_color) * env.intensity);
        assert!(l.sky_background.is_some());
        assert_eq!(l.exposure, 1.0, "0 EV");
        for (ev, multiplier) in [(2.0, 4.0), (-1.0, 0.5), (99.0, 65536.0), (f32::NAN, 1.0)] {
            scene.environment.as_mut().unwrap().exposure = ev;
            let l = scene_lighting(&scene, &Lighting::default());
            assert_eq!(l.exposure, multiplier, "{ev} EV");
        }
        scene.environment = None;
        let l = scene_lighting(&scene, &Lighting::default());
        assert_eq!(l.sky, Lighting::default().sky);
        assert!(l.sky_background.is_none());
        assert_eq!(l.exposure, 1.0, "no environment, no exposure");
    }
}
