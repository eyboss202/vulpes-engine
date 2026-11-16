//! Asset identity: stable UUIDs and asset kinds.

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::CoreError;

/// Highest asset/project `format_version` this build understands.
/// Format v0 is unstable (ADR 0005).
pub const CURRENT_FORMAT_VERSION: u32 = 0;

/// Stable identifier of an asset, generated once at creation (UUID v4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AssetId(Uuid);

impl AssetId {
    /// Generates a new random id.
    pub fn new() -> Self {
        AssetId(Uuid::new_v4())
    }

    /// The underlying UUID.
    pub fn uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for AssetId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

impl FromStr for AssetId {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s.trim())
            .map(AssetId)
            .map_err(|e| CoreError::InvalidName {
                name: s.to_string(),
                reason: format!("not a valid asset id (UUID): {e}"),
            })
    }
}

/// The kinds of asset Vulpes understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Material,
    Mesh,
    Scene,
}

impl AssetKind {
    /// All kinds, for iteration.
    pub const ALL: &'static [AssetKind] = &[AssetKind::Material, AssetKind::Mesh, AssetKind::Scene];

    /// File-name suffix that identifies assets of this kind.
    pub fn file_suffix(self) -> &'static str {
        match self {
            AssetKind::Material => ".material.toml",
            AssetKind::Mesh => ".mesh.toml",
            AssetKind::Scene => ".scene.toml",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Material => "material",
            AssetKind::Mesh => "mesh",
            AssetKind::Scene => "scene",
        }
    }

    /// Detects the asset kind from a file name, if it is an asset file.
    pub fn from_path(path: &Path) -> Option<AssetKind> {
        let name = path.file_name()?.to_str()?;
        AssetKind::ALL
            .iter()
            .copied()
            .find(|k| name.len() > k.file_suffix().len() && name.ends_with(k.file_suffix()))
    }

    /// Strips this kind's suffix from a file name.
    pub fn file_stem(self, file_name: &str) -> &str {
        file_name
            .strip_suffix(self.file_suffix())
            .unwrap_or(file_name)
    }
}

impl fmt::Display for AssetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_round_trip() {
        let a = AssetId::new();
        let b = AssetId::new();
        assert_ne!(a, b);
        assert_eq!(a.to_string().parse::<AssetId>().unwrap(), a);
        assert!("not-a-uuid".parse::<AssetId>().is_err());
    }

    #[test]
    fn kind_from_path() {
        assert_eq!(
            AssetKind::from_path(Path::new("a/Brick.material.toml")),
            Some(AssetKind::Material)
        );
        assert_eq!(AssetKind::from_path(Path::new(".material.toml")), None);
        assert_eq!(AssetKind::from_path(Path::new("a/brick.png")), None);
        assert_eq!(
            AssetKind::Material.file_stem("Brick.material.toml"),
            "Brick"
        );
    }
}
