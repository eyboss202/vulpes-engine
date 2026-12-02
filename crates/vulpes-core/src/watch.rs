//! File watching for change propagation between tools (ADR 0004).
//!
//! [`ProjectWatcher`] reports that something under `assets/` changed; the
//! caller then runs [`crate::assetdb::AssetDatabase::rescan`] to learn
//! exactly what changed. Events for temporary/backup files written during
//! atomic saves and for `.vulpes/` are filtered out.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::atomic::is_save_artifact;
use crate::error::{CoreError, Result};
use crate::project::{ASSETS_DIR, Project};

/// Watches a project's `assets/` directory.
#[derive(Debug)]
pub struct ProjectWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<notify::Result<notify::Event>>,
    assets_dir: PathBuf,
}

impl ProjectWatcher {
    /// Starts watching `project`.
    pub fn new(project: &Project) -> Result<ProjectWatcher> {
        let assets_dir = project.assets_dir();
        std::fs::create_dir_all(&assets_dir)
            .map_err(|e| CoreError::io("create directory", &assets_dir, e))?;
        // Canonicalize so that event paths (which are canonical on some
        // platforms, e.g. /private/var on macOS) match.
        let assets_dir = dunce::canonicalize(&assets_dir).unwrap_or(assets_dir);
        let (tx, rx) = channel();
        let mut watcher = notify::recommended_watcher(tx).map_err(watch_err)?;
        watcher
            .watch(&assets_dir, RecursiveMode::Recursive)
            .map_err(watch_err)?;
        Ok(ProjectWatcher {
            _watcher: watcher,
            rx,
            assets_dir,
        })
    }

    /// Drains pending events without blocking. Returns the relevant changed
    /// paths (deduplicated); empty if nothing relevant happened.
    pub fn poll(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            self.collect(event, &mut out);
        }
        out
    }

    /// Waits up to `timeout` for a relevant change, then keeps collecting
    /// for `settle` so that bursts (temp file + rename) are reported once.
    pub fn wait(&self, timeout: Duration, settle: Duration) -> Vec<PathBuf> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        while out.is_empty() {
            let now = Instant::now();
            if now >= deadline {
                return out;
            }
            match self.rx.recv_timeout(deadline - now) {
                Ok(event) => self.collect(event, &mut out),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return out,
            }
        }
        let settle_until = Instant::now() + settle;
        while let Some(left) = settle_until.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(event) => self.collect(event, &mut out),
                Err(_) => break,
            }
        }
        out
    }

    fn collect(&self, event: notify::Result<notify::Event>, out: &mut Vec<PathBuf>) {
        let event = match event {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("file watcher error: {e}");
                return;
            }
        };
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        for path in event.paths {
            if is_relevant(&self.assets_dir, &path) && !out.contains(&path) {
                out.push(path);
            }
        }
    }
}

fn is_relevant(assets_dir: &Path, path: &Path) -> bool {
    if is_save_artifact(path) {
        return false;
    }
    let rel = path.strip_prefix(assets_dir).unwrap_or(path);
    !rel.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        s.starts_with('.') && s != "." && s != ".."
    }) && !path.ends_with(ASSETS_DIR)
}

fn watch_err(e: notify::Error) -> CoreError {
    CoreError::Watch(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;

    #[test]
    fn reports_saved_material_and_ignores_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "W").unwrap();
        let watcher = ProjectWatcher::new(&project).unwrap();
        Material::new("M")
            .save(&project.assets_dir().join("M.material.toml"))
            .unwrap();
        let changed = watcher.wait(Duration::from_secs(10), Duration::from_millis(200));
        assert!(
            changed.iter().any(|p| p.ends_with("M.material.toml")),
            "{changed:?}"
        );
        assert!(changed.iter().all(|p| !is_save_artifact(p)), "{changed:?}");
    }

    #[test]
    fn relevance_filter() {
        let a = Path::new("/p/assets");
        assert!(is_relevant(a, Path::new("/p/assets/x.material.toml")));
        assert!(!is_relevant(
            a,
            Path::new("/p/assets/.x.material.toml.1.tmp")
        ));
        assert!(!is_relevant(a, Path::new("/p/assets/x.material.toml.bak")));
        assert!(!is_relevant(
            a,
            Path::new("/p/assets/.hidden/x.material.toml")
        ));
    }
}
