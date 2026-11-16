//! Projects: a directory with a `vulpes-project.toml` manifest and an
//! `assets/` directory (ADR 0005).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::asset::CURRENT_FORMAT_VERSION;
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::names::validate_display_name;

/// File name of the project manifest.
pub const MANIFEST_FILE_NAME: &str = "vulpes-project.toml";
/// Directory holding the project's assets.
pub const ASSETS_DIR: &str = "assets";
/// Directory holding derived data (caches, locks); never version-controlled.
pub const DERIVED_DIR: &str = ".vulpes";

/// Contents of `vulpes-project.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectManifest {
    /// Project format version (v0 is unstable).
    pub format_version: u32,
    /// Stable project identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Vulpes version that created the project (informational).
    pub engine_version: String,
    /// Scene the Editor opens with the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_scene: Option<crate::asset::AssetId>,
}

/// An opened project.
#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    manifest: ProjectManifest,
}

impl Project {
    /// Creates a new project in `dir`, which must not exist or be empty.
    pub fn create(dir: &Path, name: &str) -> Result<Project> {
        let name = validate_display_name(name)?;
        if dir.exists() {
            if !dir.is_dir() {
                return Err(CoreError::ProjectLocation {
                    path: dir.to_path_buf(),
                    reason: "a file with this name already exists".to_string(),
                });
            }
            let mut entries =
                fs::read_dir(dir).map_err(|e| CoreError::io("read directory", dir, e))?;
            if entries.next().is_some() {
                return Err(CoreError::ProjectLocation {
                    path: dir.to_path_buf(),
                    reason: "the folder is not empty; choose an empty or new folder, \
                             or import it if it already is a Vulpes project"
                        .to_string(),
                });
            }
        }
        fs::create_dir_all(dir.join(ASSETS_DIR))
            .map_err(|e| CoreError::io("create directory", dir.join(ASSETS_DIR), e))?;

        let manifest = ProjectManifest {
            format_version: CURRENT_FORMAT_VERSION,
            id: Uuid::new_v4(),
            name,
            engine_version: crate::ENGINE_VERSION.to_string(),
            default_scene: None,
        };
        let root = dir.to_path_buf();
        let project = Project { root, manifest };
        project.save_manifest()?;
        atomic_write(
            &dir.join(".gitignore"),
            b"# Vulpes derived data (caches, thumbnails, locks)\n.vulpes/\n",
        )?;
        tracing::info!(path = %dir.display(), "created project");
        Ok(project)
    }

    /// Opens the project whose root is `dir` (or whose manifest is `dir`).
    pub fn open(dir: &Path) -> Result<Project> {
        let root = if dir.file_name().is_some_and(|n| n == MANIFEST_FILE_NAME) {
            dir.parent().unwrap_or(Path::new(".")).to_path_buf()
        } else {
            dir.to_path_buf()
        };
        let manifest_path = root.join(MANIFEST_FILE_NAME);
        if !manifest_path.is_file() {
            return Err(CoreError::NotAProject { path: root });
        }
        let text = fs::read_to_string(&manifest_path)
            .map_err(|e| CoreError::io("read", &manifest_path, e))?;
        let manifest = parse_manifest(&manifest_path, &text)?;
        Ok(Project { root, manifest })
    }

    /// Opens the project containing `start`: `start` itself or the nearest
    /// parent folder with a manifest.
    pub fn discover(start: &Path) -> Result<Project> {
        let abs = start
            .canonicalize()
            .map_err(|e| CoreError::io("open", start, e))?;
        let mut dir = Some(abs.as_path());
        while let Some(d) = dir {
            if Project::is_project_dir(d) {
                return Project::open(d);
            }
            dir = d.parent();
        }
        Err(CoreError::NotAProject {
            path: start.to_path_buf(),
        })
    }

    /// Returns `true` if `dir` contains a project manifest.
    pub fn is_project_dir(dir: &Path) -> bool {
        dir.join(MANIFEST_FILE_NAME).is_file()
    }

    /// Project root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Parsed manifest.
    pub fn manifest(&self) -> &ProjectManifest {
        &self.manifest
    }

    /// Display name.
    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    /// Stable project id.
    pub fn id(&self) -> Uuid {
        self.manifest.id
    }

    /// Path of the manifest file.
    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_FILE_NAME)
    }

    /// Path of the `assets/` directory.
    pub fn assets_dir(&self) -> PathBuf {
        self.root.join(ASSETS_DIR)
    }

    /// Path of the derived-data directory (`.vulpes/`).
    pub fn derived_dir(&self) -> PathBuf {
        self.root.join(DERIVED_DIR)
    }

    /// Renames the project (display name only; the folder is unchanged).
    pub fn rename(&mut self, new_name: &str) -> Result<()> {
        self.manifest.name = validate_display_name(new_name)?;
        self.save_manifest()
    }

    /// Sets (or clears) the scene the Editor opens with this project and
    /// saves the manifest.
    pub fn set_default_scene(&mut self, scene: Option<crate::asset::AssetId>) -> Result<()> {
        self.manifest.default_scene = scene;
        self.save_manifest()
    }

    /// Re-reads the manifest from disk (another tool may have changed it).
    pub fn reload_manifest(&mut self) -> Result<()> {
        let path = self.manifest_path();
        let text = fs::read_to_string(&path).map_err(|e| CoreError::io("read", &path, e))?;
        self.manifest = parse_manifest(&path, &text)?;
        Ok(())
    }

    fn save_manifest(&self) -> Result<()> {
        let text = toml::to_string_pretty(&self.manifest).map_err(|e| CoreError::Serialize {
            what: "project manifest",
            message: e.to_string(),
        })?;
        atomic_write(&self.manifest_path(), text.as_bytes())
    }
}

fn parse_manifest(path: &Path, text: &str) -> Result<ProjectManifest> {
    check_format_version(path, text)?;
    toml::from_str(text).map_err(|e| CoreError::Parse {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Rejects files whose `format_version` is newer than this build supports,
/// before attempting a full parse (newer files may have unknown fields).
pub(crate) fn check_format_version(path: &Path, text: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Header {
        format_version: Option<i64>,
    }
    if let Ok(Header {
        format_version: Some(v),
    }) = toml::from_str::<Header>(text)
        && v > i64::from(CURRENT_FORMAT_VERSION)
    {
        return Err(CoreError::UnsupportedFormatVersion {
            path: path.to_path_buf(),
            found: u32::try_from(v).unwrap_or(u32::MAX),
            supported: CURRENT_FORMAT_VERSION,
        });
    }
    Ok(())
}

/// Suggests a folder name for a project display name: keeps letters,
/// digits, `-` and `_`, replaces everything else with `-`.
pub fn suggest_folder_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "vulpes-project".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_open() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("My Game");
        let created = Project::create(&dir, "  My Game ").unwrap();
        assert_eq!(created.name(), "My Game");
        assert!(dir.join(ASSETS_DIR).is_dir());
        assert!(dir.join(".gitignore").is_file());

        let opened = Project::open(&dir).unwrap();
        assert_eq!(opened.id(), created.id());
        assert_eq!(opened.manifest().format_version, CURRENT_FORMAT_VERSION);
        // Opening via the manifest path works too.
        let via_manifest = Project::open(&dir.join(MANIFEST_FILE_NAME)).unwrap();
        assert_eq!(via_manifest.id(), created.id());
    }

    #[test]
    fn create_refuses_non_empty_folder() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("something.txt"), "x").unwrap();
        let err = Project::create(tmp.path(), "P").unwrap_err();
        assert!(matches!(err, CoreError::ProjectLocation { .. }));
    }

    #[test]
    fn create_accepts_existing_empty_folder() {
        let tmp = tempfile::tempdir().unwrap();
        Project::create(tmp.path(), "P").unwrap();
        assert!(Project::is_project_dir(tmp.path()));
    }

    #[test]
    fn open_reports_missing_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let err = Project::open(tmp.path()).unwrap_err();
        assert!(matches!(err, CoreError::NotAProject { .. }));
        assert!(err.to_string().contains(MANIFEST_FILE_NAME));
    }

    #[test]
    fn open_reports_corrupt_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(MANIFEST_FILE_NAME), "name = [unclosed").unwrap();
        let err = Project::open(tmp.path()).unwrap_err();
        assert!(matches!(err, CoreError::Parse { .. }), "{err}");
    }

    #[test]
    fn open_rejects_newer_format() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join(MANIFEST_FILE_NAME),
            "format_version = 7\nid = '00000000-0000-0000-0000-000000000000'\nname='x'\nengine_version='9'\nfuture = 1\n",
        )
        .unwrap();
        let err = Project::open(tmp.path()).unwrap_err();
        assert!(
            matches!(err, CoreError::UnsupportedFormatVersion { found: 7, .. }),
            "{err}"
        );
    }

    #[test]
    fn discover_searches_upward() {
        let tmp = tempfile::tempdir().unwrap();
        let p = Project::create(tmp.path(), "Up").unwrap();
        let deep = p.assets_dir().join("a/b");
        fs::create_dir_all(&deep).unwrap();
        assert_eq!(Project::discover(&deep).unwrap().id(), p.id());
        let other = tempfile::tempdir().unwrap();
        assert!(matches!(
            Project::discover(other.path()),
            Err(CoreError::NotAProject { .. })
        ));
    }

    #[test]
    fn rename_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "Old").unwrap();
        p.rename("New").unwrap();
        assert_eq!(Project::open(tmp.path()).unwrap().name(), "New");
        assert!(p.rename(" ").is_err());
    }

    #[test]
    fn folder_name_suggestions() {
        assert_eq!(suggest_folder_name("My Cool Game!"), "My-Cool-Game");
        assert_eq!(suggest_folder_name("???"), "vulpes-project");
    }

    #[test]
    fn default_scene_is_saved_and_omitted_when_unset() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::create(&dir.path().join("D"), "D").unwrap();
        let text = fs::read_to_string(p.manifest_path()).unwrap();
        assert!(!text.contains("default_scene"), "{text}");
        let id = crate::asset::AssetId::new();
        p.set_default_scene(Some(id)).unwrap();
        assert_eq!(
            Project::open(p.root()).unwrap().manifest().default_scene,
            Some(id)
        );
        let mut other = Project::open(p.root()).unwrap();
        p.set_default_scene(None).unwrap();
        other.reload_manifest().unwrap();
        assert_eq!(other.manifest().default_scene, None);
    }
}
