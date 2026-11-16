//! OS-standard locations for Vulpes's own data (never inside projects).

use std::path::{Path, PathBuf};

/// Environment variable that relocates all Vulpes directories under one
/// root (used by tests and portable setups).
pub const HOME_OVERRIDE_ENV: &str = "VULPES_HOME";

/// Where Vulpes keeps configuration, data, logs and caches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    /// Settings and the Hub's project list.
    pub config: PathBuf,
    /// Persistent application data.
    pub data: PathBuf,
    /// Log files.
    pub logs: PathBuf,
    /// Disposable caches.
    pub cache: PathBuf,
}

impl AppDirs {
    /// OS-standard directories, or everything under `$VULPES_HOME` if set:
    ///
    /// | OS | config | data | logs | cache |
    /// |---|---|---|---|---|
    /// | Linux/BSD | `$XDG_CONFIG_HOME/vulpes` | `$XDG_DATA_HOME/vulpes` | `$XDG_STATE_HOME/vulpes/logs` | `$XDG_CACHE_HOME/vulpes` |
    /// | macOS | `~/Library/Application Support/vulpes/config` | `…/vulpes/data` | `~/Library/Logs/vulpes` | `~/Library/Caches/vulpes` |
    /// | Windows | `%APPDATA%\vulpes\config` | `%APPDATA%\vulpes\data` | `%LOCALAPPDATA%\vulpes\logs` | `%LOCALAPPDATA%\vulpes\cache` |
    ///
    /// (ADR 0008: implemented here instead of the `directories` crate,
    /// whose dependency tree includes an MPL-2.0 crate.)
    pub fn detect() -> AppDirs {
        if let Some(root) = env_path(HOME_OVERRIDE_ENV) {
            return AppDirs::under(&root);
        }
        match home_dir() {
            Some(home) => platform_dirs(&home),
            // No home directory (unusual sandboxes): use a folder in the
            // working directory rather than failing.
            None => AppDirs::under(Path::new(".vulpes-home")),
        }
    }

    /// All directories under one root.
    pub fn under(root: &Path) -> AppDirs {
        AppDirs {
            config: root.join("config"),
            data: root.join("data"),
            logs: root.join("logs"),
            cache: root.join("cache"),
        }
    }

    /// Path of the Hub's registry file.
    pub fn hub_registry_file(&self) -> PathBuf {
        self.config.join("hub.toml")
    }

    /// Path of the shared settings file.
    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.toml")
    }

    /// Log file for an application.
    pub fn log_file(&self, app: crate::launch::AppId) -> PathBuf {
        self.logs.join(format!("{}.log", app.executable_stem()))
    }
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// The user's home directory.
pub fn home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        env_path("USERPROFILE")
    } else {
        env_path("HOME")
    }
}

/// The user's documents folder (best effort: `~/Documents`, or the home
/// directory if that does not exist).
pub fn documents_dir() -> Option<PathBuf> {
    let home = home_dir()?;
    let docs = home.join("Documents");
    Some(if docs.is_dir() { docs } else { home })
}

#[cfg(target_os = "windows")]
fn platform_dirs(home: &Path) -> AppDirs {
    let roaming = env_path("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"));
    let local = env_path("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData/Local"));
    AppDirs {
        config: roaming.join("vulpes").join("config"),
        data: roaming.join("vulpes").join("data"),
        logs: local.join("vulpes").join("logs"),
        cache: local.join("vulpes").join("cache"),
    }
}

#[cfg(target_os = "macos")]
fn platform_dirs(home: &Path) -> AppDirs {
    let support = home.join("Library/Application Support/vulpes");
    AppDirs {
        config: support.join("config"),
        data: support.join("data"),
        logs: home.join("Library/Logs/vulpes"),
        cache: home.join("Library/Caches/vulpes"),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_dirs(home: &Path) -> AppDirs {
    let xdg = |var: &str, default: &str| env_path(var).unwrap_or_else(|| home.join(default));
    AppDirs {
        config: xdg("XDG_CONFIG_HOME", ".config").join("vulpes"),
        data: xdg("XDG_DATA_HOME", ".local/share").join("vulpes"),
        logs: xdg("XDG_STATE_HOME", ".local/state")
            .join("vulpes")
            .join("logs"),
        cache: xdg("XDG_CACHE_HOME", ".cache").join("vulpes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_root_layout() {
        let d = AppDirs::under(Path::new("/x"));
        assert_eq!(d.hub_registry_file(), Path::new("/x/config/hub.toml"));
        assert_eq!(
            d.log_file(crate::launch::AppId::Hub),
            Path::new("/x/logs/vulpes-hub.log")
        );
    }

    #[test]
    fn platform_dirs_are_under_home_and_distinct() {
        let home = Path::new("/home/someone");
        let d = platform_dirs(home);
        for p in [&d.config, &d.data, &d.logs, &d.cache] {
            assert!(p.to_string_lossy().contains("vulpes"), "{}", p.display());
        }
        assert_ne!(d.config, d.cache);
    }
}
