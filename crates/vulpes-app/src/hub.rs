//! Hub data: the list of known projects and recent work, stored in the OS
//! config directory (`hub.toml`). Removing a project from this list never
//! touches the project's files.
//!
//! Several Vulpes processes may update this file (the Hub adds projects,
//! Material Studio records recent work), so every change is a
//! read-modify-write through [`HubRegistry::update`], saved atomically.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use vulpes_core::atomic::atomic_write;
use vulpes_core::{AssetId, CoreError, Project};

use crate::dirs::AppDirs;

/// How many recent-work entries are kept.
pub const MAX_RECENT_WORK: usize = 20;

/// A project the Hub knows about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownProject {
    /// Project root folder (absolute).
    pub path: PathBuf,
    /// Last known display name (refreshed whenever the project is read).
    pub name: String,
    /// Project id, if the project could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    /// Last time it was opened from any Vulpes tool (Unix seconds).
    #[serde(default)]
    pub last_opened: u64,
}

/// Something recently opened in a focused tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentWork {
    /// Project root folder.
    pub project: PathBuf,
    /// Asset id.
    pub asset: AssetId,
    /// Asset display name at the time.
    pub name: String,
    /// Application stem that opened it (e.g. `vulpes-material-studio`).
    pub application: String,
    /// When (Unix seconds).
    pub when: u64,
}

/// Contents of `hub.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HubRegistry {
    /// Format version of this file.
    #[serde(default)]
    pub format_version: u32,
    /// Known projects.
    #[serde(default)]
    pub projects: Vec<KnownProject>,
    /// Recently opened assets, newest first.
    #[serde(default)]
    pub recent_work: Vec<RecentWork>,
}

/// State of a known project on disk, for display.
#[derive(Debug, Clone)]
pub enum ProjectAvailability {
    /// The project opens.
    Available(Box<Project>),
    /// The folder is gone (moved, deleted, unmounted drive).
    Missing,
    /// The folder exists but the project cannot be opened.
    Broken(String),
}

/// Errors for Hub data.
#[derive(Debug, thiserror::Error)]
pub enum HubError {
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error("'{}' is already in the project list", .0.display())]
    AlreadyListed(PathBuf),
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Canonical form used to compare project folders. On Windows the result
/// has no verbatim prefix (`\\?\C:\...`) when the path does not need it,
/// also for folders that no longer exist.
fn normalize(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| dunce::simplified(path).to_path_buf())
}

impl HubRegistry {
    /// Loads the registry; a missing file is an empty registry. A corrupt
    /// file is reported (the caller may offer to reset it).
    pub fn load(dirs: &AppDirs) -> Result<HubRegistry, HubError> {
        let path = dirs.hub_registry_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map(HubRegistry::simplify_paths)
                .map_err(|e| {
                    HubError::Core(CoreError::Parse {
                        path,
                        message: e.to_string(),
                    })
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HubRegistry::default()),
            Err(e) => Err(CoreError::io("read", path, e).into()),
        }
    }

    /// Drops the Windows verbatim prefix (`\\?\C:\...`) that versions before
    /// increment 28 stored, so paths display normally.
    fn simplify_paths(mut self) -> HubRegistry {
        for p in &mut self.projects {
            p.path = dunce::simplified(&p.path).to_path_buf();
        }
        for w in &mut self.recent_work {
            w.project = dunce::simplified(&w.project).to_path_buf();
        }
        self
    }

    /// Saves atomically.
    pub fn save(&self, dirs: &AppDirs) -> Result<(), HubError> {
        let text = toml::to_string_pretty(self).map_err(|e| CoreError::Serialize {
            what: "hub registry",
            message: e.to_string(),
        })?;
        atomic_write(&dirs.hub_registry_file(), text.as_bytes())?;
        Ok(())
    }

    /// Reloads from disk, applies `change`, saves, and returns the result.
    pub fn update<T>(
        dirs: &AppDirs,
        change: impl FnOnce(&mut HubRegistry) -> Result<T, HubError>,
    ) -> Result<(HubRegistry, T), HubError> {
        let mut reg = HubRegistry::load(dirs)?;
        let out = change(&mut reg)?;
        reg.save(dirs)?;
        Ok((reg, out))
    }

    /// Index of the project at `path`.
    pub fn position(&self, path: &Path) -> Option<usize> {
        let path = normalize(path);
        self.projects
            .iter()
            .position(|p| normalize(&p.path) == path)
    }

    /// Adds an existing project (import). Fails if it is not a valid project
    /// or is already listed.
    pub fn add_existing(&mut self, path: &Path) -> Result<Project, HubError> {
        let project = Project::open(path)?;
        let root = normalize(project.root());
        if self.position(&root).is_some() {
            return Err(HubError::AlreadyListed(root));
        }
        self.projects.push(KnownProject {
            path: root,
            name: project.name().to_string(),
            id: Some(project.id()),
            last_opened: now(),
        });
        Ok(project)
    }

    /// Records that a project was opened (adds it if unknown).
    pub fn touch(&mut self, project: &Project) {
        let root = normalize(project.root());
        match self.position(&root) {
            Some(i) => {
                let entry = &mut self.projects[i];
                entry.last_opened = now();
                entry.name = project.name().to_string();
                entry.id = Some(project.id());
            }
            None => self.projects.push(KnownProject {
                path: root,
                name: project.name().to_string(),
                id: Some(project.id()),
                last_opened: now(),
            }),
        }
    }

    /// Removes a project from the list. **Never touches files.** Returns
    /// whether something was removed.
    pub fn remove(&mut self, path: &Path) -> bool {
        match self.position(path) {
            Some(i) => {
                let removed = self.projects.remove(i);
                self.recent_work
                    .retain(|w| normalize(&w.project) != normalize(&removed.path));
                true
            }
            None => false,
        }
    }

    /// Records recently opened work (newest first, deduplicated, bounded).
    pub fn record_work(
        &mut self,
        project: &Project,
        asset: AssetId,
        name: &str,
        application: &str,
    ) {
        let root = normalize(project.root());
        self.recent_work
            .retain(|w| !(w.asset == asset && normalize(&w.project) == root));
        self.recent_work.insert(
            0,
            RecentWork {
                project: root,
                asset,
                name: name.to_string(),
                application: application.to_string(),
                when: now(),
            },
        );
        self.recent_work.truncate(MAX_RECENT_WORK);
        self.touch(project);
    }

    /// Projects sorted by most recently opened.
    pub fn projects_by_recent(&self) -> Vec<&KnownProject> {
        let mut v: Vec<_> = self.projects.iter().collect();
        v.sort_by(|a, b| b.last_opened.cmp(&a.last_opened).then(a.name.cmp(&b.name)));
        v
    }
}

/// Checks whether a known project can currently be opened.
pub fn availability(project: &KnownProject) -> ProjectAvailability {
    if !project.path.exists() {
        return ProjectAvailability::Missing;
    }
    match Project::open(&project.path) {
        Ok(p) => ProjectAvailability::Available(Box::new(p)),
        Err(e) => ProjectAvailability::Broken(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, AppDirs) {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(&dir.path().join("home"));
        (dir, dirs)
    }

    #[test]
    fn empty_when_missing() {
        let (_d, dirs) = setup();
        assert_eq!(HubRegistry::load(&dirs).unwrap(), HubRegistry::default());
    }

    #[test]
    fn import_touch_remove_round_trip() {
        let (d, dirs) = setup();
        let p = Project::create(&d.path().join("Game"), "Game").unwrap();
        HubRegistry::update(&dirs, |r| r.add_existing(p.root())).unwrap();
        let err = HubRegistry::update(&dirs, |r| r.add_existing(p.root())).unwrap_err();
        assert!(matches!(err, HubError::AlreadyListed(_)));

        let reg = HubRegistry::load(&dirs).unwrap();
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].name, "Game");
        assert!(matches!(
            availability(&reg.projects[0]),
            ProjectAvailability::Available(_)
        ));

        let (reg, removed) = HubRegistry::update(&dirs, |r| Ok(r.remove(p.root()))).unwrap();
        assert!(removed);
        assert!(reg.projects.is_empty());
        assert!(
            p.manifest_path().is_file(),
            "removing from the list keeps files"
        );
    }

    #[test]
    fn import_rejects_non_projects() {
        let (d, dirs) = setup();
        let err = HubRegistry::update(&dirs, |r| r.add_existing(d.path())).unwrap_err();
        assert!(matches!(err, HubError::Core(CoreError::NotAProject { .. })));
    }

    #[test]
    fn availability_reports_missing_and_broken() {
        let (d, _) = setup();
        let missing = KnownProject {
            path: d.path().join("gone"),
            name: "Gone".into(),
            id: None,
            last_opened: 0,
        };
        assert!(matches!(
            availability(&missing),
            ProjectAvailability::Missing
        ));
        let broken_dir = d.path().join("broken");
        std::fs::create_dir_all(&broken_dir).unwrap();
        std::fs::write(broken_dir.join("vulpes-project.toml"), "x = [").unwrap();
        let broken = KnownProject {
            path: broken_dir,
            ..missing
        };
        assert!(matches!(
            availability(&broken),
            ProjectAvailability::Broken(_)
        ));
    }

    #[test]
    fn recent_work_is_deduplicated_and_bounded() {
        let (d, dirs) = setup();
        let p = Project::create(&d.path().join("P"), "P").unwrap();
        let id = AssetId::new();
        let mut reg = HubRegistry::default();
        reg.record_work(&p, id, "A", "vulpes-material-studio");
        reg.record_work(&p, id, "A renamed", "vulpes-material-studio");
        assert_eq!(reg.recent_work.len(), 1);
        assert_eq!(reg.recent_work[0].name, "A renamed");
        for _ in 0..MAX_RECENT_WORK + 5 {
            reg.record_work(&p, AssetId::new(), "x", "vulpes-material-studio");
        }
        assert_eq!(reg.recent_work.len(), MAX_RECENT_WORK);
        assert_eq!(
            reg.projects.len(),
            1,
            "recording work also lists the project"
        );
        reg.save(&dirs).unwrap();
        assert_eq!(HubRegistry::load(&dirs).unwrap(), reg);
    }

    #[test]
    fn corrupt_registry_is_reported() {
        let (_d, dirs) = setup();
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(dirs.hub_registry_file(), "projects = 5").unwrap();
        assert!(HubRegistry::load(&dirs).is_err());
    }

    /// Stored and compared paths never carry the Windows verbatim prefix
    /// (`\\?\C:\...`) that `Path::canonicalize` returns there.
    #[test]
    fn project_paths_have_no_verbatim_prefix() {
        let (d, dirs) = setup();
        let p = Project::create(&d.path().join("Game"), "Game").unwrap();
        let (reg, _) = HubRegistry::update(&dirs, |r| r.add_existing(p.root())).unwrap();
        let stored = reg.projects[0].path.to_string_lossy().into_owned();
        assert!(!stored.starts_with(r"\\?\"), "{stored}");
        assert!(reg.projects[0].path.is_absolute());
    }

    /// Registries written before increment 28 on Windows hold verbatim
    /// paths; they load simplified and still match the same project.
    #[cfg(windows)]
    #[test]
    fn verbatim_paths_from_older_registries_are_simplified() {
        let (d, dirs) = setup();
        let p = Project::create(&d.path().join("Game"), "Game").unwrap();
        let verbatim = p.root().canonicalize().unwrap();
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"));
        let old = HubRegistry {
            projects: vec![KnownProject {
                path: verbatim.clone(),
                name: "Game".into(),
                id: Some(p.id()),
                last_opened: 1,
            }],
            ..HubRegistry::default()
        };
        old.save(&dirs).unwrap();

        let reg = HubRegistry::load(&dirs).unwrap();
        assert_eq!(reg.projects[0].path, dunce::simplified(&verbatim));
        assert_eq!(reg.position(p.root()), Some(0));
        let err = HubRegistry::update(&dirs, |r| r.add_existing(p.root())).unwrap_err();
        assert!(matches!(err, HubError::AlreadyListed(_)));
    }
}
