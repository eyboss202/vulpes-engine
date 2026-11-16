//! User settings shared by all Vulpes applications (`settings.toml` in the
//! OS config directory).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vulpes_core::CoreError;
use vulpes_core::atomic::atomic_write;

use crate::dirs::AppDirs;

/// Allowed range for [`Settings::ui_scale`].
pub const UI_SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.75..=2.0;

/// User settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Folder proposed for new projects.
    pub default_project_location: PathBuf,
    /// UI scale factor applied on top of the OS scale.
    pub ui_scale: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let base = crate::dirs::documents_dir().unwrap_or_else(|| PathBuf::from("."));
        Settings {
            default_project_location: base.join("Vulpes Projects"),
            ui_scale: 1.0,
        }
    }
}

impl Settings {
    /// Loads settings; a missing file gives defaults, a corrupt one is an
    /// error the caller reports (and may replace with defaults).
    pub fn load(dirs: &AppDirs) -> Result<Settings, CoreError> {
        let path = dirs.settings_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Settings>(&text)
                .map(Settings::sanitized)
                .map_err(|e| CoreError::Parse {
                    path,
                    message: e.to_string(),
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(CoreError::io("read", path, e)),
        }
    }

    /// Saves atomically.
    pub fn save(&self, dirs: &AppDirs) -> Result<(), CoreError> {
        let text = toml::to_string_pretty(&self.clone().sanitized()).map_err(|e| {
            CoreError::Serialize {
                what: "settings",
                message: e.to_string(),
            }
        })?;
        atomic_write(&dirs.settings_file(), text.as_bytes())
    }

    /// Clamps values into their valid ranges.
    pub fn sanitized(mut self) -> Settings {
        if !self.ui_scale.is_finite() {
            self.ui_scale = 1.0;
        }
        self.ui_scale = self
            .ui_scale
            .clamp(*UI_SCALE_RANGE.start(), *UI_SCALE_RANGE.end());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_clamping() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        assert_eq!(Settings::load(&dirs).unwrap(), Settings::default());
        let s = Settings {
            default_project_location: dir.path().join("projects"),
            ui_scale: 9.0,
        };
        s.save(&dirs).unwrap();
        let loaded = Settings::load(&dirs).unwrap();
        assert_eq!(loaded.ui_scale, 2.0);
        assert_eq!(loaded.default_project_location, dir.path().join("projects"));
    }

    #[test]
    fn partial_file_uses_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(dirs.settings_file(), "ui_scale = 1.25\n").unwrap();
        let s = Settings::load(&dirs).unwrap();
        assert_eq!(s.ui_scale, 1.25);
        assert_eq!(
            s.default_project_location,
            Settings::default().default_project_location
        );
    }
}
