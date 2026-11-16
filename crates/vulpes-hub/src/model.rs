//! Hub state and operations, independent of the UI so they can be tested
//! without a window. Every operation calls the shared crates; this module
//! only adds user-facing error messages and keeps the in-memory view of
//! `hub.toml` in sync.

use std::path::{Path, PathBuf};

use vulpes_app::AppDirs;
use vulpes_app::hub::{self, HubError, HubRegistry, KnownProject, ProjectAvailability, RecentWork};
use vulpes_app::launch::{AppId, LaunchArgs};
use vulpes_app::settings::Settings;
use vulpes_core::project::suggest_folder_name;
use vulpes_core::{AssetDatabase, Project};

pub use vulpes_app::launch::{Launcher, SystemLauncher};

/// Status of a listed project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowStatus {
    /// Opens fine.
    Ok { assets: usize },
    /// The folder no longer exists.
    Missing,
    /// The folder exists but cannot be opened.
    Broken(String),
}

/// A project row in the Hub.
#[derive(Debug, Clone)]
pub struct ProjectRow {
    /// Registry entry.
    pub known: KnownProject,
    /// Availability, checked on refresh.
    pub status: RowStatus,
}

/// The Hub's state.
#[derive(Debug)]
pub struct HubModel {
    /// Vulpes data directories.
    pub dirs: AppDirs,
    /// The project list and recent work (mirror of `hub.toml`).
    pub registry: HubRegistry,
    /// User settings (mirror of `settings.toml`).
    pub settings: Settings,
    /// Projects with availability, most recent first.
    pub rows: Vec<ProjectRow>,
    /// Set when `hub.toml` is unreadable; saving is blocked until reset.
    pub registry_error: Option<String>,
    /// Set when `settings.toml` is unreadable (defaults are in use).
    pub settings_error: Option<String>,
}

impl HubModel {
    /// Loads Hub data from `dirs`.
    pub fn load(dirs: AppDirs) -> HubModel {
        let (registry, registry_error) = match HubRegistry::load(&dirs) {
            Ok(r) => (r, None),
            Err(e) => (HubRegistry::default(), Some(e.to_string())),
        };
        let (settings, settings_error) = match Settings::load(&dirs) {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(e.to_string())),
        };
        let mut model = HubModel {
            dirs,
            registry,
            settings,
            rows: Vec::new(),
            registry_error,
            settings_error,
        };
        model.rebuild_rows();
        model
    }

    /// Re-reads `hub.toml` (other tools may have changed it) and rechecks
    /// every project on disk.
    pub fn refresh(&mut self) {
        if self.registry_error.is_none() {
            match HubRegistry::load(&self.dirs) {
                Ok(r) => self.registry = r,
                Err(e) => self.registry_error = Some(e.to_string()),
            }
        }
        self.rebuild_rows();
    }

    fn rebuild_rows(&mut self) {
        self.rows = self
            .registry
            .projects_by_recent()
            .into_iter()
            .map(|known| {
                let status = match hub::availability(known) {
                    ProjectAvailability::Available(p) => RowStatus::Ok {
                        assets: AssetDatabase::scan(&p).map(|db| db.len()).unwrap_or(0),
                    },
                    ProjectAvailability::Missing => RowStatus::Missing,
                    ProjectAvailability::Broken(e) => RowStatus::Broken(e),
                };
                ProjectRow {
                    known: known.clone(),
                    status,
                }
            })
            .collect();
    }

    fn update<T>(
        &mut self,
        change: impl FnOnce(&mut HubRegistry) -> Result<T, HubError>,
    ) -> Result<T, String> {
        if let Some(e) = &self.registry_error {
            return Err(format!(
                "The project list cannot be changed because it could not be read ({e}). \
                 Reset the project list in Settings first."
            ));
        }
        let (reg, out) = HubRegistry::update(&self.dirs, change).map_err(|e| e.to_string())?;
        self.registry = reg;
        self.rebuild_rows();
        Ok(out)
    }

    /// The folder a new project called `name` would be created in.
    pub fn new_project_folder(location: &Path, name: &str) -> PathBuf {
        location.join(suggest_folder_name(name))
    }

    /// Creates a project in `location` and adds it to the list.
    pub fn create_project(&mut self, name: &str, location: &Path) -> Result<Project, String> {
        if location.as_os_str().is_empty() {
            return Err("Choose a location for the project.".to_string());
        }
        let folder = Self::new_project_folder(location, name);
        let project = Project::create(&folder, name).map_err(|e| e.to_string())?;
        self.update(|r| {
            r.touch(&project);
            Ok(())
        })?;
        tracing::info!(path = %folder.display(), "project created from the Hub");
        Ok(project)
    }

    /// Adds an existing project folder to the list.
    pub fn import_project(&mut self, path: &Path) -> Result<Project, String> {
        self.update(|r| r.add_existing(path))
    }

    /// Removes a project from the list. Never touches its files.
    pub fn remove_project(&mut self, path: &Path) -> Result<(), String> {
        let removed = self.update(|r| Ok(r.remove(path)))?;
        if removed {
            Ok(())
        } else {
            Err(format!("'{}' is not in the project list.", path.display()))
        }
    }

    /// Renames a project (its manifest display name; the folder stays).
    pub fn rename_project(&mut self, path: &Path, new_name: &str) -> Result<(), String> {
        let mut project = Project::open(path).map_err(|e| e.to_string())?;
        project.rename(new_name).map_err(|e| e.to_string())?;
        self.update(|r| {
            r.touch(&project);
            Ok(())
        })
    }

    /// Opens a project in `app` (Editor or Material Studio).
    pub fn open_project(
        &mut self,
        launcher: &dyn Launcher,
        app: AppId,
        path: &Path,
    ) -> Result<(), String> {
        let project = Project::open(path).map_err(|e| {
            format!("{e}\n\nIf the project was moved, remove it from the list and import it again from its new location.")
        })?;
        launcher
            .launch(app, &LaunchArgs::project(project.root()))
            .map_err(|e| e.to_string())?;
        // Recording "last opened" is best effort; a failure must not hide
        // the fact that the app was launched.
        if let Err(e) = self.update(|r| {
            r.touch(&project);
            Ok(())
        }) {
            tracing::warn!("could not update the project list: {e}");
        }
        Ok(())
    }

    /// Reopens recent work in the tool that recorded it.
    pub fn open_recent(
        &mut self,
        launcher: &dyn Launcher,
        work: &RecentWork,
    ) -> Result<(), String> {
        let app = if work.application == AppId::Editor.executable_stem() {
            AppId::Editor
        } else {
            AppId::MaterialStudio
        };
        Project::open(&work.project).map_err(|e| e.to_string())?;
        launcher
            .launch(app, &LaunchArgs::asset(&work.project, work.asset))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Starts an application without a project.
    pub fn launch_standalone(&self, launcher: &dyn Launcher, app: AppId) -> Result<(), String> {
        launcher
            .launch(app, &LaunchArgs::default())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Saves settings.
    pub fn save_settings(&mut self) -> Result<(), String> {
        self.settings = self.settings.clone().sanitized();
        self.settings.save(&self.dirs).map_err(|e| e.to_string())?;
        self.settings_error = None;
        Ok(())
    }

    /// Replaces an unreadable `hub.toml` with an empty list, keeping the old
    /// file as `hub.toml.corrupt` for manual recovery.
    pub fn reset_registry(&mut self) -> Result<(), String> {
        let file = self.dirs.hub_registry_file();
        if file.exists() {
            let backup = file.with_extension("toml.corrupt");
            std::fs::rename(&file, &backup)
                .map_err(|e| format!("could not move '{}' aside: {e}", file.display()))?;
        }
        self.registry = HubRegistry::default();
        self.registry.save(&self.dirs).map_err(|e| e.to_string())?;
        self.registry_error = None;
        self.rebuild_rows();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use vulpes_app::launch::LaunchError;

    #[derive(Default)]
    struct FakeLauncher {
        launched: RefCell<Vec<(AppId, LaunchArgs)>>,
    }

    impl Launcher for FakeLauncher {
        fn launch(&self, app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError> {
            self.launched.borrow_mut().push((app, args.clone()));
            Ok(1)
        }
        fn locate(&self, app: AppId) -> Result<PathBuf, LaunchError> {
            Ok(PathBuf::from(app.executable_name()))
        }
    }

    fn model() -> (tempfile::TempDir, HubModel) {
        let dir = tempfile::tempdir().unwrap();
        let m = HubModel::load(AppDirs::under(&dir.path().join("home")));
        (dir, m)
    }

    #[test]
    fn create_lists_and_opens_in_editor() {
        let (d, mut m) = model();
        let project = m.create_project("Space Game", d.path()).unwrap();
        assert_eq!(project.root(), d.path().join("Space-Game"));
        assert_eq!(m.rows.len(), 1);
        assert_eq!(m.rows[0].status, RowStatus::Ok { assets: 0 });

        let launcher = FakeLauncher::default();
        m.open_project(&launcher, AppId::Editor, project.root())
            .unwrap();
        let launched = launcher.launched.borrow();
        assert_eq!(launched[0].0, AppId::Editor);
        assert_eq!(launched[0].1.project.as_deref(), Some(project.root()));
    }

    #[test]
    fn create_rejects_bad_input() {
        let (d, mut m) = model();
        assert!(m.create_project("  ", d.path()).is_err());
        assert!(m.create_project("X", Path::new("")).is_err());
        m.create_project("Dup", d.path()).unwrap();
        std::fs::write(d.path().join("Dup/extra.txt"), "x").unwrap();
        assert!(
            m.create_project("Dup", d.path()).is_err(),
            "non-empty folder"
        );
    }

    #[test]
    fn import_remove_keeps_files() {
        let (d, mut m) = model();
        let p = Project::create(&d.path().join("Existing"), "Existing").unwrap();
        m.import_project(p.root()).unwrap();
        assert!(m.import_project(p.root()).is_err(), "already listed");
        m.remove_project(p.root()).unwrap();
        assert!(m.rows.is_empty());
        assert!(p.manifest_path().is_file());
        assert!(m.remove_project(p.root()).is_err());
    }

    #[test]
    fn missing_and_broken_projects_are_flagged() {
        let (d, mut m) = model();
        let p = m.create_project("Gone", d.path()).unwrap();
        let b = m.create_project("Broken", d.path()).unwrap();
        std::fs::write(b.manifest_path(), "name = [").unwrap();
        std::fs::remove_dir_all(p.root()).unwrap();
        m.refresh();
        let status = |name: &str| {
            m.rows
                .iter()
                .find(|r| r.known.name == name)
                .unwrap()
                .status
                .clone()
        };
        assert_eq!(status("Gone"), RowStatus::Missing);
        assert!(matches!(status("Broken"), RowStatus::Broken(_)));
        let launcher = FakeLauncher::default();
        let err = m
            .open_project(&launcher, AppId::Editor, p.root())
            .unwrap_err();
        assert!(err.contains("remove it from the list"), "{err}");
        assert!(launcher.launched.borrow().is_empty());
    }

    #[test]
    fn rename_updates_manifest_and_list() {
        let (d, mut m) = model();
        let p = m.create_project("Old", d.path()).unwrap();
        m.rename_project(p.root(), "New Name").unwrap();
        assert_eq!(Project::open(p.root()).unwrap().name(), "New Name");
        assert_eq!(m.rows[0].known.name, "New Name");
        assert!(m.rename_project(p.root(), "").is_err());
    }

    #[test]
    fn corrupt_registry_blocks_changes_until_reset() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(dir.path());
        std::fs::create_dir_all(&dirs.config).unwrap();
        std::fs::write(dirs.hub_registry_file(), "projects = 1").unwrap();
        let mut m = HubModel::load(dirs.clone());
        assert!(m.registry_error.is_some());
        assert!(m.create_project("P", dir.path()).is_err());
        m.reset_registry().unwrap();
        assert!(
            dirs.hub_registry_file()
                .with_extension("toml.corrupt")
                .is_file()
        );
        m.import_project(&dir.path().join("P")).unwrap();
        assert_eq!(m.rows.len(), 1);
    }

    #[test]
    fn recent_work_reopens_in_recorded_tool() {
        let (d, mut m) = model();
        let p = m.create_project("R", d.path()).unwrap();
        let id = vulpes_core::AssetId::new();
        let work = RecentWork {
            project: p.root().to_path_buf(),
            asset: id,
            name: "Steel".into(),
            application: AppId::MaterialStudio.executable_stem().into(),
            when: 0,
        };
        let launcher = FakeLauncher::default();
        m.open_recent(&launcher, &work).unwrap();
        assert_eq!(launcher.launched.borrow()[0].0, AppId::MaterialStudio);
        assert_eq!(launcher.launched.borrow()[0].1.asset, Some(id));
    }

    #[test]
    fn settings_save_round_trip() {
        let (d, mut m) = model();
        m.settings.default_project_location = d.path().join("projects");
        m.settings.ui_scale = 1.25;
        m.save_settings().unwrap();
        let again = HubModel::load(m.dirs.clone());
        assert_eq!(again.settings.ui_scale, 1.25);
    }
}
