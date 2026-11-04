//! Stage 1 material model: glTF 2.0 metallic-roughness PBR (master prompt
//! §0.5), stored as a TOML asset (`*.material.toml`).
//!
//! Fields missing from a file take the glTF 2.0 specification defaults.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::asset::{AssetId, AssetKind, CURRENT_FORMAT_VERSION};
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::names::ProjectPath;
use crate::project::check_format_version;

/// glTF 2.0 alpha modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaMode {
    /// Alpha is ignored; fully opaque.
    #[default]
    Opaque,
    /// Alpha below `alpha_cutoff` is fully transparent, otherwise opaque.
    Mask,
    /// Alpha blending.
    Blend,
}

impl AlphaMode {
    /// All modes, for UI pickers.
    pub const ALL: [AlphaMode; 3] = [AlphaMode::Opaque, AlphaMode::Mask, AlphaMode::Blend];

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            AlphaMode::Opaque => "Opaque",
            AlphaMode::Mask => "Mask",
            AlphaMode::Blend => "Blend",
        }
    }
}

/// The texture slots of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureSlot {
    BaseColor,
    MetallicRoughness,
    Normal,
    Occlusion,
    Emissive,
}

impl TextureSlot {
    /// All slots, in display order.
    pub const ALL: [TextureSlot; 5] = [
        TextureSlot::BaseColor,
        TextureSlot::MetallicRoughness,
        TextureSlot::Normal,
        TextureSlot::Occlusion,
        TextureSlot::Emissive,
    ];

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            TextureSlot::BaseColor => "Base color",
            TextureSlot::MetallicRoughness => "Metallic-roughness",
            TextureSlot::Normal => "Normal",
            TextureSlot::Occlusion => "Occlusion",
            TextureSlot::Emissive => "Emissive",
        }
    }

    /// Whether the texture holds color (sRGB) data rather than linear data.
    pub fn is_srgb(self) -> bool {
        matches!(self, TextureSlot::BaseColor | TextureSlot::Emissive)
    }

    /// Name of the field in the material file.
    pub fn field_name(self) -> &'static str {
        match self {
            TextureSlot::BaseColor => "base_color_texture",
            TextureSlot::MetallicRoughness => "metallic_roughness_texture",
            TextureSlot::Normal => "normal_texture",
            TextureSlot::Occlusion => "occlusion_texture",
            TextureSlot::Emissive => "emissive_texture",
        }
    }
}

fn one() -> f32 {
    1.0
}
fn half() -> f32 {
    0.5
}
fn white() -> [f32; 4] {
    [1.0; 4]
}
fn material_kind() -> AssetKind {
    AssetKind::Material
}

/// A material asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// Asset format version.
    pub format_version: u32,
    /// Stable asset id.
    pub id: AssetId,
    /// Asset kind; always `material`.
    #[serde(default = "material_kind")]
    pub kind: AssetKind,
    /// Display name.
    pub name: String,

    /// Linear RGBA multiplier for the base color.
    #[serde(default = "white")]
    pub base_color_factor: [f32; 4],
    /// Base color texture (sRGB).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_color_texture: Option<ProjectPath>,

    /// Metalness, 0 (dielectric) to 1 (metal).
    #[serde(default = "one")]
    pub metallic_factor: f32,
    /// Perceptual roughness, 0 (smooth) to 1 (rough).
    #[serde(default = "one")]
    pub roughness_factor: f32,
    /// Metallic (blue channel) and roughness (green channel) texture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_texture: Option<ProjectPath>,

    /// Tangent-space normal map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_texture: Option<ProjectPath>,
    /// Scale applied to the normal map's X and Y.
    #[serde(default = "one")]
    pub normal_scale: f32,

    /// Ambient occlusion texture (red channel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occlusion_texture: Option<ProjectPath>,
    /// Occlusion strength, 0 (none) to 1 (full).
    #[serde(default = "one")]
    pub occlusion_strength: f32,

    /// Linear RGB emitted light.
    #[serde(default)]
    pub emissive_factor: [f32; 3],
    /// Emissive texture (sRGB).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_texture: Option<ProjectPath>,

    /// How alpha is interpreted.
    #[serde(default)]
    pub alpha_mode: AlphaMode,
    /// Cutoff for [`AlphaMode::Mask`].
    #[serde(default = "half")]
    pub alpha_cutoff: f32,
    /// Whether back faces are rendered.
    #[serde(default)]
    pub double_sided: bool,
}

impl Material {
    /// A new material with a fresh id and friendly defaults (light grey,
    /// non-metallic, medium roughness).
    pub fn new(name: impl Into<String>) -> Self {
        Material {
            format_version: CURRENT_FORMAT_VERSION,
            id: AssetId::new(),
            kind: AssetKind::Material,
            name: name.into(),
            base_color_factor: [0.8, 0.8, 0.8, 1.0],
            base_color_texture: None,
            metallic_factor: 0.0,
            roughness_factor: 0.5,
            metallic_roughness_texture: None,
            normal_texture: None,
            normal_scale: 1.0,
            occlusion_texture: None,
            occlusion_strength: 1.0,
            emissive_factor: [0.0; 3],
            emissive_texture: None,
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
        }
    }

    /// Texture assigned to `slot`.
    pub fn texture(&self, slot: TextureSlot) -> Option<&ProjectPath> {
        match slot {
            TextureSlot::BaseColor => self.base_color_texture.as_ref(),
            TextureSlot::MetallicRoughness => self.metallic_roughness_texture.as_ref(),
            TextureSlot::Normal => self.normal_texture.as_ref(),
            TextureSlot::Occlusion => self.occlusion_texture.as_ref(),
            TextureSlot::Emissive => self.emissive_texture.as_ref(),
        }
    }

    /// Mutable access to the texture assigned to `slot`.
    pub fn texture_mut(&mut self, slot: TextureSlot) -> &mut Option<ProjectPath> {
        match slot {
            TextureSlot::BaseColor => &mut self.base_color_texture,
            TextureSlot::MetallicRoughness => &mut self.metallic_roughness_texture,
            TextureSlot::Normal => &mut self.normal_texture,
            TextureSlot::Occlusion => &mut self.occlusion_texture,
            TextureSlot::Emissive => &mut self.emissive_texture,
        }
    }

    /// Parses a material from TOML text. `path` is used for messages.
    pub fn from_toml(path: &Path, text: &str) -> Result<Material> {
        check_format_version(path, text)?;
        let material: Material = toml::from_str(text).map_err(|e| CoreError::Parse {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if material.kind != AssetKind::Material {
            return Err(CoreError::WrongAssetKind {
                path: path.to_path_buf(),
                expected: "material",
                found: material.kind.to_string(),
            });
        }
        Ok(material)
    }

    /// Serializes to TOML.
    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| CoreError::Serialize {
            what: "material",
            message: e.to_string(),
        })
    }

    /// Loads a material file.
    pub fn load(path: &Path) -> Result<Material> {
        let text = fs::read_to_string(path).map_err(|e| CoreError::io("read", path, e))?;
        Material::from_toml(path, &text)
    }

    /// Saves atomically (see [`crate::atomic`]).
    pub fn save(&self, path: &Path) -> Result<()> {
        atomic_write(path, self.to_toml()?.as_bytes())?;
        tracing::info!(path = %path.display(), id = %self.id, "saved material");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured() -> Material {
        let mut m = Material::new("Brick");
        m.base_color_texture = Some(ProjectPath::new("assets/textures/brick.png").unwrap());
        m.normal_texture = Some(ProjectPath::new("assets/textures/brick_n.png").unwrap());
        m.normal_scale = 0.75;
        m.alpha_mode = AlphaMode::Mask;
        m.alpha_cutoff = 0.3;
        m.double_sided = true;
        m.emissive_factor = [0.1, 0.2, 0.3];
        m
    }

    #[test]
    fn toml_round_trip() {
        let m = textured();
        let text = m.to_toml().unwrap();
        assert!(text.contains("alpha_mode = \"mask\""), "{text}");
        assert!(text.contains("kind = \"material\""));
        let back = Material::from_toml(Path::new("m.material.toml"), &text).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn missing_fields_use_gltf_defaults() {
        let text =
            "format_version = 0\nid = '6f1c0d3e-6a4b-4f6e-9d2a-1b2c3d4e5f60'\nname = 'Min'\n";
        let m = Material::from_toml(Path::new("m"), text).unwrap();
        assert_eq!(m.base_color_factor, [1.0; 4]);
        assert_eq!(m.metallic_factor, 1.0);
        assert_eq!(m.roughness_factor, 1.0);
        assert_eq!(m.alpha_mode, AlphaMode::Opaque);
        assert_eq!(m.alpha_cutoff, 0.5);
        assert!(!m.double_sided);
    }

    #[test]
    fn unknown_fields_are_reported() {
        let text = "format_version = 0\nid = '6f1c0d3e-6a4b-4f6e-9d2a-1b2c3d4e5f60'\nname = 'X'\nroughnes = 0.2\n";
        let err = Material::from_toml(Path::new("m"), text).unwrap_err();
        assert!(err.to_string().contains("roughnes"), "{err}");
    }

    #[test]
    fn newer_format_is_rejected() {
        let text = "format_version = 3\nid = '6f1c0d3e-6a4b-4f6e-9d2a-1b2c3d4e5f60'\nname = 'X'\n";
        let err = Material::from_toml(Path::new("m"), text).unwrap_err();
        assert!(matches!(err, CoreError::UnsupportedFormatVersion { .. }));
    }

    #[test]
    fn save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Brick.material.toml");
        let m = textured();
        m.save(&path).unwrap();
        assert_eq!(Material::load(&path).unwrap(), m);
    }

    #[test]
    fn texture_slots_accessors() {
        let mut m = Material::new("x");
        let p = ProjectPath::new("assets/a.png").unwrap();
        for slot in TextureSlot::ALL {
            *m.texture_mut(slot) = Some(p.clone());
            assert_eq!(m.texture(slot), Some(&p));
        }
    }
}
