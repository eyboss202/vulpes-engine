//! Validation of materials and projects. Validation never modifies files;
//! it produces a list of [`Issue`]s with actionable messages.

use std::path::Path;

use serde::Serialize;

use crate::asset::AssetId;
use crate::asset::AssetKind;
use crate::assetdb::AssetDatabase;
use crate::material::{Material, TextureSlot};
use crate::mesh::{MeshAsset, load_geometry};
use crate::names::ProjectPath;
use crate::scene::Scene;

/// How serious an issue is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Worth knowing; the asset still works.
    Warning,
    /// The asset (or project) cannot be used as intended.
    Error,
}

/// One validation finding.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    /// Severity.
    pub severity: Severity,
    /// Stable machine-readable code, e.g. `texture-missing`.
    pub code: &'static str,
    /// Human-readable, actionable message.
    pub message: String,
    /// Project-relative file the issue is about, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Asset the issue is about, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<AssetId>,
}

impl Issue {
    pub(crate) fn error(code: &'static str, message: impl Into<String>) -> Self {
        Issue {
            severity: Severity::Error,
            code,
            message: message.into(),
            file: None,
            asset: None,
        }
    }

    pub(crate) fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Issue {
            severity: Severity::Warning,
            ..Issue::error(code, message)
        }
    }

    pub(crate) fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    pub(crate) fn for_asset(mut self, id: AssetId) -> Self {
        self.asset = Some(id);
        self
    }
}

/// Returns `true` if any issue is an error.
pub fn has_errors(issues: &[Issue]) -> bool {
    issues.iter().any(|i| i.severity == Severity::Error)
}

/// Supported image formats for textures in Stage 1.
pub const SUPPORTED_TEXTURE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg"];

/// Checks that a texture file exists, is inside the project and is a
/// decodable PNG or JPEG. Returns a message describing the problem.
pub fn check_texture_file(project_root: &Path, texture: &ProjectPath) -> Result<(), String> {
    let path = texture.to_fs(project_root);
    let ext = Path::new(texture.file_name())
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if !ext
        .as_deref()
        .is_some_and(|e| SUPPORTED_TEXTURE_EXTENSIONS.contains(&e))
    {
        return Err(format!(
            "'{texture}' is not a PNG or JPEG file; convert it to PNG or JPEG and assign it again"
        ));
    }
    if !path.is_file() {
        return Err(format!(
            "texture '{texture}' does not exist; restore the file or assign another texture"
        ));
    }
    let reader = image::ImageReader::open(&path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("texture '{texture}' cannot be read: {e}"))?;
    match reader.format() {
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg) => {}
        _ => {
            return Err(format!(
                "texture '{texture}' is not really a PNG or JPEG image (the content does not match)"
            ));
        }
    }
    reader
        .into_dimensions()
        .map(|_| ())
        .map_err(|e| format!("texture '{texture}' is damaged or unsupported: {e}"))
}

fn check_unit(issues: &mut Vec<Issue>, name: &str, v: f32) {
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        issues.push(Issue::error(
            "value-out-of-range",
            format!("{name} is {v}, but must be between 0 and 1"),
        ));
    }
}

/// Checks a scene's own structure: names, duplicate entity ids, parents,
/// transforms and light values. Cheap (no file access).
pub fn validate_scene_structure(scene: &Scene) -> Vec<Issue> {
    let mut issues = Vec::new();
    if scene.name.trim().is_empty() {
        issues.push(Issue::warning(
            "name-empty",
            "the scene has no name; give it a name so it is easy to find",
        ));
    }
    if let Some(env) = &scene.environment {
        let colors = env
            .sky_color
            .iter()
            .chain(&env.horizon_color)
            .chain(&env.ground_color);
        if colors.clone().any(|c| !c.is_finite() || *c < 0.0)
            || !(env.intensity.is_finite() && env.intensity >= 0.0)
        {
            issues.push(Issue::error(
                "value-out-of-range",
                "the scene environment has a colour or intensity below zero or not a number",
            ));
        }
        if !(env.exposure.is_finite() && env.exposure.abs() <= crate::scene::MAX_EXPOSURE) {
            issues.push(Issue::error(
                "value-out-of-range",
                format!(
                    "the scene exposure must be a number between -{max} and {max} EV",
                    max = crate::scene::MAX_EXPOSURE
                ),
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for e in &scene.entities {
        if !seen.insert(e.id) {
            issues.push(Issue::error(
                "scene-duplicate-entity",
                format!(
                    "entity '{}' has the same id as another entity in this scene",
                    e.name
                ),
            ));
        }
    }
    let parents = scene.effective_parents();
    let owners = scene.collider_owners();
    for e in &scene.entities {
        let label = if e.name.trim().is_empty() {
            "(unnamed)"
        } else {
            e.name.as_str()
        };
        if let Some(p) = e.parent {
            if scene.entity(p).is_none() {
                issues.push(Issue::warning(
                    "scene-missing-parent",
                    format!("entity '{label}' refers to a parent that does not exist; it is shown at the top level"),
                ));
            } else if parents.get(&e.id).copied().flatten().is_none() {
                issues.push(Issue::error(
                    "scene-parent-cycle",
                    format!(
                        "entity '{label}' is part of a parent cycle; it is shown at the top level"
                    ),
                ));
            }
        }
        let finite = e
            .translation
            .iter()
            .chain(&e.rotation)
            .chain(&e.scale)
            .all(|v| v.is_finite());
        if !finite {
            issues.push(Issue::error(
                "scene-invalid-transform",
                format!("entity '{label}' has a transform with invalid numbers"),
            ));
        } else if e.scale.contains(&0.0) {
            issues.push(Issue::warning(
                "scene-zero-scale",
                format!("entity '{label}' has a zero scale component and is invisible"),
            ));
        }
        if let Some(camera) = &e.camera
            && !(camera.fov_y_degrees.is_finite() && (1.0..=170.0).contains(&camera.fov_y_degrees))
        {
            issues.push(Issue::error(
                "value-out-of-range",
                format!("camera '{label}' has a field of view outside 1–170 degrees"),
            ));
        }
        if let Some(light) = &e.light
            && light.kind != crate::scene::LightKind::Directional
        {
            let range = light.range();
            let (inner, outer) = light.cone_degrees();
            if !(range.is_finite() && range > 0.0) {
                issues.push(Issue::error(
                    "value-out-of-range",
                    format!("light '{label}' needs a range above zero"),
                ));
            }
            if light.kind == crate::scene::LightKind::Spot
                && !(inner.is_finite()
                    && outer.is_finite()
                    && 0.0 <= inner
                    && inner <= outer
                    && outer < 90.0)
            {
                issues.push(Issue::error(
                    "value-out-of-range",
                    format!(
                        "spot light '{label}' needs cone angles with 0 ≤ inner ≤ outer < 90 degrees"
                    ),
                ));
            }
        }
        if let Some(light) = &e.light
            && !(light.intensity.is_finite() && light.intensity >= 0.0)
        {
            issues.push(Issue::error(
                "value-out-of-range",
                format!("light '{label}' has an intensity below zero or not a number"),
            ));
        }
        validate_physics(e, label, &owners, &mut issues);
    }
    issues
}

fn validate_physics(
    e: &crate::scene::Entity,
    label: &str,
    owners: &std::collections::HashMap<crate::scene::EntityId, Option<crate::scene::EntityId>>,
    issues: &mut Vec<Issue>,
) {
    use crate::scene::{BodyKind, ColliderShape};
    let positive = |v: f32| v.is_finite() && v > 0.0;
    if let Some(body) = &e.rigid_body {
        if body.kind == BodyKind::Dynamic && !positive(body.mass) {
            issues.push(Issue::error(
                "value-out-of-range",
                format!("rigid body '{label}' needs a mass above zero"),
            ));
        }
        if !owners.values().any(|o| *o == Some(e.id)) {
            issues.push(Issue::warning(
                "physics-body-without-collider",
                format!(
                    "rigid body '{label}' has no collider, so it passes through everything; add a collider to it or a child"
                ),
            ));
        }
    }
    if let Some(c) = &e.collider {
        let dims_ok = match c.shape {
            ColliderShape::Box => c.size().iter().all(|&v| positive(v)),
            ColliderShape::Sphere => positive(c.radius()),
            ColliderShape::Capsule => {
                positive(c.radius()) && c.height().is_finite() && c.height() >= 0.0
            }
        };
        if !dims_ok || !c.center.iter().all(|v| v.is_finite()) {
            issues.push(Issue::error(
                "value-out-of-range",
                format!("collider '{label}' needs a size or radius above zero"),
            ));
        }
        if !(c.friction.is_finite() && c.friction >= 0.0)
            || !(c.restitution.is_finite() && (0.0..=1.0).contains(&c.restitution))
        {
            issues.push(Issue::error(
                "value-out-of-range",
                format!(
                    "collider '{label}' needs a friction of at least 0 and a bounciness between 0 and 1"
                ),
            ));
        }
    }
}

/// Validates a scene: its structure plus every mesh and material it
/// references (by UUID, in `db`).
pub fn validate_scene(scene: &Scene, db: &AssetDatabase) -> Vec<Issue> {
    let mut issues = validate_scene_structure(scene);
    for e in &scene.entities {
        let Some(r) = &e.mesh_renderer else { continue };
        match db.by_id(r.mesh) {
            None => issues.push(Issue::error(
                "scene-missing-mesh",
                format!(
                    "entity '{}' uses mesh {} which is not in the project; import it again or pick another mesh",
                    e.name, r.mesh
                ),
            )),
            Some(entry) if entry.kind != AssetKind::Mesh => issues.push(Issue::error(
                "scene-wrong-kind",
                format!("entity '{}' uses '{}' as a mesh, but it is a {}", e.name, entry.path, entry.kind),
            )),
            Some(_) => {}
        }
        if let Some(m) = r.material {
            match db.by_id(m) {
                None => issues.push(Issue::error(
                    "scene-missing-material",
                    format!(
                        "entity '{}' uses material {m} which is not in the project; pick another material",
                        e.name
                    ),
                )),
                Some(entry) if entry.kind != AssetKind::Material => issues.push(Issue::error(
                    "scene-wrong-kind",
                    format!("entity '{}' uses '{}' as a material, but it is a {}", e.name, entry.path, entry.kind),
                )),
                Some(_) => {}
            }
        }
    }
    issues
}

/// Validates a mesh descriptor at `descriptor` (project path): the source
/// file must exist inside the mesh folder and load as triangle geometry.
pub fn validate_mesh(
    mesh: &MeshAsset,
    descriptor: &ProjectPath,
    project_root: &Path,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    if mesh.name.trim().is_empty() {
        issues.push(Issue::warning(
            "name-empty",
            "the mesh has no name; give it a name so it is easy to find",
        ));
    }
    let source = match mesh.source_path(project_root, descriptor) {
        Ok(p) => p,
        Err(e) => {
            issues.push(Issue::error(
                "mesh-source-invalid",
                format!("mesh '{}': {e}", mesh.name),
            ));
            return issues;
        }
    };
    if !source.is_file() {
        issues.push(Issue::error(
            "mesh-source-missing",
            format!(
                "mesh '{}': source file '{}' does not exist next to {descriptor}; restore it or fix `source`",
                mesh.name, mesh.source
            ),
        ));
        return issues;
    }
    match load_geometry(&source) {
        Ok(g) => {
            for note in g.notes {
                issues.push(Issue::warning(
                    "mesh-partial",
                    format!("mesh '{}': {note}", mesh.name),
                ));
            }
        }
        Err(e) => issues.push(Issue::error(
            "mesh-invalid",
            format!(
                "mesh '{}': '{}' cannot be loaded: {e}",
                mesh.name, mesh.source
            ),
        )),
    }
    issues
}

/// Validates a material's values and texture references.
pub fn validate_material(material: &Material, project_root: &Path) -> Vec<Issue> {
    let mut issues = Vec::new();
    if material.name.trim().is_empty() {
        issues.push(Issue::warning(
            "name-empty",
            "the material has no name; give it a name so it is easy to find",
        ));
    }
    for (i, c) in material.base_color_factor.iter().enumerate() {
        check_unit(&mut issues, &format!("base color component {i}"), *c);
    }
    check_unit(&mut issues, "metallic factor", material.metallic_factor);
    check_unit(&mut issues, "roughness factor", material.roughness_factor);
    check_unit(
        &mut issues,
        "occlusion strength",
        material.occlusion_strength,
    );
    check_unit(&mut issues, "alpha cutoff", material.alpha_cutoff);
    if !material.normal_scale.is_finite() {
        issues.push(Issue::error(
            "value-out-of-range",
            "normal scale must be a finite number",
        ));
    }
    for (i, c) in material.emissive_factor.iter().enumerate() {
        if !c.is_finite() || *c < 0.0 {
            issues.push(Issue::error(
                "value-out-of-range",
                format!("emissive component {i} is {c}, but must be zero or positive"),
            ));
        }
    }
    for slot in TextureSlot::ALL {
        if let Some(tex) = material.texture(slot)
            && let Err(message) = check_texture_file(project_root, tex)
        {
            issues.push(
                Issue::error(
                    "texture-invalid",
                    format!("{} texture: {message}", slot.label()),
                )
                .in_file(tex.as_str()),
            );
        }
    }
    for issue in &mut issues {
        issue.asset = Some(material.id);
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn valid_material_has_no_issues() {
        let dir = tempfile::tempdir().unwrap();
        write_png(&dir.path().join("assets/t.png"));
        let mut m = Material::new("Ok");
        m.base_color_texture = Some(ProjectPath::new("assets/t.png").unwrap());
        assert_eq!(validate_material(&m, dir.path()), vec![]);
    }

    #[test]
    fn out_of_range_values() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Material::new("Bad");
        m.roughness_factor = 1.5;
        m.metallic_factor = f32::NAN;
        m.emissive_factor = [-1.0, 0.0, 0.0];
        let issues = validate_material(&m, dir.path());
        assert_eq!(issues.len(), 3, "{issues:#?}");
        assert!(has_errors(&issues));
        assert!(issues.iter().all(|i| i.asset == Some(m.id)));
    }

    #[test]
    fn missing_and_fake_textures() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/fake.png"), b"not an image").unwrap();
        std::fs::write(dir.path().join("assets/tex.bmp"), b"BM").unwrap();
        let mut m = Material::new("T");
        m.base_color_texture = Some(ProjectPath::new("assets/missing.png").unwrap());
        m.normal_texture = Some(ProjectPath::new("assets/fake.png").unwrap());
        m.emissive_texture = Some(ProjectPath::new("assets/tex.bmp").unwrap());
        let issues = validate_material(&m, dir.path());
        assert_eq!(issues.len(), 3, "{issues:#?}");
        assert!(issues[0].message.contains("does not exist"));
        assert!(
            issues[1].message.contains("damaged"),
            "{}",
            issues[1].message
        );
        assert!(issues[2].message.contains("not a PNG or JPEG"));
        assert_eq!(issues[0].file.as_deref(), Some("assets/missing.png"));
    }
}

#[cfg(test)]
mod physics_tests {
    use super::*;
    use crate::scene::{BodyKind, Collider, ColliderShape, RigidBody};

    #[test]
    fn physics_components_are_checked() {
        let mut s = Scene::new("P");
        let ball = s.add_entity("Ball", None);
        let ghost = s.add_entity("Ghost", None);
        let wall = s.add_entity("Wall", None);
        s.entity_mut(ball).unwrap().rigid_body = Some(RigidBody::default());
        s.entity_mut(ball).unwrap().collider = Some(Collider {
            shape: ColliderShape::Sphere,
            radius: Some(0.3),
            restitution: 0.6,
            ..Collider::default()
        });
        s.entity_mut(ghost).unwrap().rigid_body = Some(RigidBody {
            kind: BodyKind::Kinematic,
            mass: 0.0,
        });
        s.entity_mut(wall).unwrap().collider = Some(Collider::default());
        let issues = validate_scene_structure(&s);
        let codes: Vec<_> = issues.iter().map(|i| i.code).collect();
        assert_eq!(codes, ["physics-body-without-collider"], "{issues:#?}");
        assert!(issues[0].message.contains("Ghost"));

        s.entity_mut(ball)
            .unwrap()
            .rigid_body
            .as_mut()
            .unwrap()
            .mass = -1.0;
        let c = s.entity_mut(wall).unwrap().collider.as_mut().unwrap();
        c.size = Some([1.0, 0.0, 1.0]);
        c.restitution = 2.0;
        let errors = validate_scene_structure(&s)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        assert_eq!(errors, 3, "mass, size and restitution");
    }

    #[test]
    fn exposure_is_checked() {
        let mut s = Scene::new("E");
        for (ev, ok) in [
            (0.0, true),
            (-16.0, true),
            (3.5, true),
            (16.5, false),
            (f32::NAN, false),
        ] {
            s.environment.as_mut().unwrap().exposure = ev;
            let issues = validate_scene_structure(&s);
            assert_eq!(issues.is_empty(), ok, "exposure {ev}: {issues:#?}");
            if !ok {
                assert!(issues[0].message.contains("exposure"));
            }
        }
    }
}
