//! The asset database: an in-memory index of a project's asset files,
//! rebuilt by scanning `assets/`, with change detection between scans.
//!
//! The Editor keeps one database per open project and calls
//! [`AssetDatabase::rescan`] when the file watcher reports changes; the
//! returned [`AssetChange`]s say which assets were added, modified or
//! removed. Assets are identified by their UUID, so a renamed file shows up
//! as `Removed` + `Added` with the same id.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::asset::{AssetId, AssetKind};
use crate::atomic::is_save_artifact;
use crate::error::{CoreError, Result};
use crate::material::Material;
use crate::mesh::MeshAsset;
use crate::names::ProjectPath;
use crate::project::{ASSETS_DIR, Project};
use crate::scene::Scene;
use crate::validate::{Issue, SUPPORTED_TEXTURE_EXTENSIONS};

/// Parsed contents of an asset file.
#[derive(Debug, Clone, PartialEq)]
pub enum AssetContent {
    Material(Material),
    Mesh(MeshAsset),
    Scene(Scene),
}

/// One asset file known to the database.
#[derive(Debug, Clone)]
pub struct AssetEntry {
    /// Project-relative path.
    pub path: ProjectPath,
    /// Kind (from the file suffix).
    pub kind: AssetKind,
    /// Parsed contents, or the error message if the file is invalid.
    pub content: Result<AssetContent, String>,
    fingerprint: u64,
}

impl AssetEntry {
    /// The asset id, if the file could be parsed.
    pub fn id(&self) -> Option<AssetId> {
        match &self.content {
            Ok(AssetContent::Material(m)) => Some(m.id),
            Ok(AssetContent::Mesh(m)) => Some(m.id),
            Ok(AssetContent::Scene(s)) => Some(s.id),
            Err(_) => None,
        }
    }

    /// Display name: the asset's name, or the file stem if it is invalid.
    pub fn display_name(&self) -> String {
        match &self.content {
            Ok(AssetContent::Material(m)) if !m.name.trim().is_empty() => m.name.clone(),
            Ok(AssetContent::Mesh(m)) if !m.name.trim().is_empty() => m.name.clone(),
            Ok(AssetContent::Scene(s)) if !s.name.trim().is_empty() => s.name.clone(),
            _ => self.kind.file_stem(self.path.file_name()).to_string(),
        }
    }

    /// The material, if this is a valid material asset.
    pub fn material(&self) -> Option<&Material> {
        match &self.content {
            Ok(AssetContent::Material(m)) => Some(m),
            _ => None,
        }
    }

    /// The scene, if this is a valid scene asset.
    pub fn scene(&self) -> Option<&Scene> {
        match &self.content {
            Ok(AssetContent::Scene(s)) => Some(s),
            _ => None,
        }
    }

    /// The mesh descriptor, if this is a valid mesh asset.
    pub fn mesh(&self) -> Option<&MeshAsset> {
        match &self.content {
            Ok(AssetContent::Mesh(m)) => Some(m),
            _ => None,
        }
    }
}

/// A change detected by [`AssetDatabase::rescan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetChange {
    Added {
        path: ProjectPath,
        id: Option<AssetId>,
    },
    Modified {
        path: ProjectPath,
        id: Option<AssetId>,
    },
    Removed {
        path: ProjectPath,
        id: Option<AssetId>,
    },
}

impl AssetChange {
    /// The asset id involved, if known.
    pub fn id(&self) -> Option<AssetId> {
        match self {
            AssetChange::Added { id, .. }
            | AssetChange::Modified { id, .. }
            | AssetChange::Removed { id, .. } => *id,
        }
    }

    /// The file involved.
    pub fn path(&self) -> &ProjectPath {
        match self {
            AssetChange::Added { path, .. }
            | AssetChange::Modified { path, .. }
            | AssetChange::Removed { path, .. } => path,
        }
    }
}

/// Index of all asset files in a project.
#[derive(Debug, Clone)]
pub struct AssetDatabase {
    root: PathBuf,
    entries: BTreeMap<ProjectPath, AssetEntry>,
}

impl AssetDatabase {
    /// Scans the project's `assets/` directory.
    pub fn scan(project: &Project) -> Result<AssetDatabase> {
        let mut db = AssetDatabase {
            root: project.root().to_path_buf(),
            entries: BTreeMap::new(),
        };
        db.rescan()?;
        Ok(db)
    }

    /// Project root this database indexes.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Re-reads the asset directory and returns what changed since the last
    /// scan.
    pub fn rescan(&mut self) -> Result<Vec<AssetChange>> {
        let mut found = BTreeMap::new();
        let mut files = Vec::new();
        collect_files(&self.root.join(ASSETS_DIR), &mut files)?;
        for file in files {
            let Some(kind) = AssetKind::from_path(&file) else {
                continue;
            };
            let path = ProjectPath::from_fs(&self.root, &file)?;
            let bytes = match fs::read(&file) {
                Ok(b) => b,
                // Deleted between listing and reading: treat as absent.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(CoreError::io("read", &file, e)),
            };
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            let fingerprint = hasher.finish();
            let content = match self.entries.get(&path) {
                Some(old) if old.fingerprint == fingerprint => old.content.clone(),
                _ => parse(kind, &file, &bytes),
            };
            found.insert(
                path.clone(),
                AssetEntry {
                    path,
                    kind,
                    content,
                    fingerprint,
                },
            );
        }

        let mut changes = Vec::new();
        for (path, old) in &self.entries {
            match found.get(path) {
                None => changes.push(AssetChange::Removed {
                    path: path.clone(),
                    id: old.id(),
                }),
                Some(new) if new.fingerprint != old.fingerprint => {
                    changes.push(AssetChange::Modified {
                        path: path.clone(),
                        id: new.id(),
                    })
                }
                Some(_) => {}
            }
        }
        for (path, new) in &found {
            if !self.entries.contains_key(path) {
                changes.push(AssetChange::Added {
                    path: path.clone(),
                    id: new.id(),
                });
            }
        }
        self.entries = found;
        Ok(changes)
    }

    /// All entries, sorted by path.
    pub fn entries(&self) -> impl Iterator<Item = &AssetEntry> {
        self.entries.values()
    }

    /// Number of asset files.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the project has no asset files.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry at a project path.
    pub fn get(&self, path: &ProjectPath) -> Option<&AssetEntry> {
        self.entries.get(path)
    }

    /// Entry with the given id (the first one, if ids are duplicated).
    pub fn by_id(&self, id: AssetId) -> Option<&AssetEntry> {
        self.entries.values().find(|e| e.id() == Some(id))
    }

    /// Material with the given id.
    pub fn material(&self, id: AssetId) -> Option<&Material> {
        self.by_id(id).and_then(AssetEntry::material)
    }

    /// Mesh entry with the given id.
    pub fn mesh(&self, id: AssetId) -> Option<&AssetEntry> {
        self.by_id(id).filter(|e| e.mesh().is_some())
    }

    /// Issues found while indexing: unreadable files and duplicate ids.
    pub fn issues(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut seen: HashMap<AssetId, &ProjectPath> = HashMap::new();
        for entry in self.entries.values() {
            match (&entry.content, entry.id()) {
                (Err(msg), _) => issues.push(
                    Issue::error(
                        "asset-unreadable",
                        format!("cannot load '{}': {msg}", entry.path),
                    )
                    .in_file(entry.path.as_str()),
                ),
                (Ok(_), Some(id)) => {
                    if let Some(first) = seen.get(&id) {
                        issues.push(
                            Issue::error(
                                "duplicate-id",
                                format!(
                                    "'{}' has the same id as '{first}' (probably a copied file); \
                                     give one of them a new id with `vulpes asset new-id` or delete the copy",
                                    entry.path
                                ),
                            )
                            .in_file(entry.path.as_str())
                            .for_asset(id),
                        );
                    } else {
                        seen.insert(id, &entry.path);
                    }
                }
                (Ok(_), None) => {}
            }
        }
        issues
    }
}

fn parse(kind: AssetKind, file: &Path, bytes: &[u8]) -> Result<AssetContent, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_string())?;
    match kind {
        AssetKind::Material => Material::from_toml(file, text)
            .map(AssetContent::Material)
            .map_err(|e| e.to_string()),
        AssetKind::Mesh => MeshAsset::from_toml(file, text)
            .map(AssetContent::Mesh)
            .map_err(|e| e.to_string()),
        AssetKind::Scene => Scene::from_toml(file, text)
            .map(AssetContent::Scene)
            .map_err(|e| e.to_string()),
    }
}

/// Recursively lists files under `dir`, skipping hidden entries and save
/// artifacts. A missing directory yields no files.
fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(CoreError::io("read directory", dir, e)),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        if hidden || is_save_artifact(&path) {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            collect_files(&path, out)?;
        } else if ft.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Lists image files (PNG/JPEG by extension) under the project's `assets/`
/// directory, for texture pickers.
pub fn list_image_files(project: &Project) -> Result<Vec<ProjectPath>> {
    let mut files = Vec::new();
    collect_files(&project.assets_dir(), &mut files)?;
    let mut images: Vec<ProjectPath> = files
        .iter()
        .filter(|f| {
            f.extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .is_some_and(|e| SUPPORTED_TEXTURE_EXTENSIONS.contains(&e.as_str()))
        })
        .filter_map(|f| ProjectPath::from_fs(project.root(), f).ok())
        .collect();
    images.sort();
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Test").unwrap();
        (dir, p)
    }

    #[test]
    fn scan_and_detect_changes() {
        let (_d, p) = project();
        let a_path = p.assets_dir().join("A.material.toml");
        let mut a = Material::new("A");
        a.save(&a_path).unwrap();
        std::fs::write(p.assets_dir().join("notes.txt"), "ignored").unwrap();

        let mut db = AssetDatabase::scan(&p).unwrap();
        assert_eq!(db.len(), 1);
        assert_eq!(db.material(a.id).unwrap().name, "A");
        assert!(db.rescan().unwrap().is_empty(), "no changes without edits");

        a.roughness_factor = 0.9;
        a.save(&a_path).unwrap();
        let b = Material::new("B");
        b.save(&p.assets_dir().join("sub/B.material.toml")).unwrap();
        let changes = db.rescan().unwrap();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(changes.contains(&AssetChange::Modified {
            path: ProjectPath::new("assets/A.material.toml").unwrap(),
            id: Some(a.id)
        }));
        assert!(changes.contains(&AssetChange::Added {
            path: ProjectPath::new("assets/sub/B.material.toml").unwrap(),
            id: Some(b.id)
        }));
        assert_eq!(db.material(a.id).unwrap().roughness_factor, 0.9);

        std::fs::remove_file(&a_path).unwrap();
        let changes = db.rescan().unwrap();
        assert_eq!(changes.len(), 1);
        assert!(matches!(&changes[0], AssetChange::Removed { id: Some(id), .. } if *id == a.id));
    }

    #[test]
    fn corrupt_and_duplicate_assets_are_reported() {
        let (_d, p) = project();
        std::fs::write(p.assets_dir().join("Bad.material.toml"), "name = [").unwrap();
        let m = Material::new("Orig");
        m.save(&p.assets_dir().join("Orig.material.toml")).unwrap();
        m.save(&p.assets_dir().join("Copy.material.toml")).unwrap();
        let db = AssetDatabase::scan(&p).unwrap();
        let issues = db.issues();
        let codes: Vec<_> = issues.iter().map(|i| i.code).collect();
        assert_eq!(
            codes,
            vec!["asset-unreadable", "duplicate-id"],
            "{issues:#?}"
        );
        let bad = db
            .get(&ProjectPath::new("assets/Bad.material.toml").unwrap())
            .unwrap();
        assert_eq!(bad.display_name(), "Bad");
        assert!(bad.id().is_none());
    }

    #[test]
    fn save_artifacts_and_hidden_files_are_ignored() {
        let (_d, p) = project();
        std::fs::write(p.assets_dir().join(".x.material.toml.1.tmp"), "x").unwrap();
        std::fs::write(p.assets_dir().join("X.material.toml.bak"), "x").unwrap();
        assert!(AssetDatabase::scan(&p).unwrap().is_empty());
    }

    #[test]
    fn lists_images() {
        let (_d, p) = project();
        std::fs::create_dir_all(p.assets_dir().join("tex")).unwrap();
        std::fs::write(p.assets_dir().join("tex/b.PNG"), "x").unwrap();
        std::fs::write(p.assets_dir().join("a.jpg"), "x").unwrap();
        std::fs::write(p.assets_dir().join("c.gif"), "x").unwrap();
        let imgs: Vec<_> = list_image_files(&p)
            .unwrap()
            .into_iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(imgs, vec!["assets/a.jpg", "assets/tex/b.PNG"]);
    }
}
