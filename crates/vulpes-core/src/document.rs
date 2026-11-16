//! An open, editable asset (material or scene): the state shared by
//! Material Studio and the Editor (one implementation, ADR 0004).
//!
//! A [`MaterialDocument`] tracks the saved and current versions, undo/redo,
//! the advisory lock (or read-only mode), and changes made to the file by
//! other programs.

use std::path::{Path, PathBuf};

use crate::asset::AssetId;
use crate::error::{CoreError, Result};
use crate::history::History;
use crate::lock::{AssetLock, LockInfo, LockOutcome, current_lock};
use crate::material::Material;
use crate::names::ProjectPath;
use crate::ops;
use crate::project::Project;
use crate::scene::Scene;
use crate::validate::{Issue, validate_material, validate_scene_structure};

/// An asset type that can be opened as an [`AssetDocument`].
pub trait DocumentAsset: Clone + PartialEq + std::fmt::Debug {
    /// Asset id.
    fn asset_id(&self) -> AssetId;
    /// Display name.
    fn asset_name(&self) -> &str;
    /// Loads an asset file.
    fn load_file(path: &Path) -> Result<Self>;
    /// Saves atomically.
    fn save_file(&self, path: &Path) -> Result<()>;
    /// Finds the asset with `id` in `project`.
    fn find(project: &Project, id: AssetId) -> Result<(ProjectPath, Self)>;
    /// Saves a copy as a new asset (new id) named `name` in `folder`.
    fn save_as_new(
        &self,
        project: &Project,
        folder: Option<&ProjectPath>,
        name: &str,
    ) -> Result<(ProjectPath, Self)>;
    /// Issues that can be found from the asset alone. Cheap: UIs call it
    /// every frame.
    fn issues(&self, project_root: &Path) -> Vec<Issue>;
    /// Serializes to the asset's text format.
    fn to_text(&self) -> Result<String>;
    /// Parses the asset's text format (`path` is used in messages).
    fn from_text(path: &Path, text: &str) -> Result<Self>;
}

impl DocumentAsset for Material {
    fn asset_id(&self) -> AssetId {
        self.id
    }
    fn asset_name(&self) -> &str {
        &self.name
    }
    fn load_file(path: &Path) -> Result<Self> {
        Material::load(path)
    }
    fn save_file(&self, path: &Path) -> Result<()> {
        self.save(path)
    }
    fn find(project: &Project, id: AssetId) -> Result<(ProjectPath, Self)> {
        ops::find_material(project, id)
    }
    fn save_as_new(
        &self,
        project: &Project,
        folder: Option<&ProjectPath>,
        name: &str,
    ) -> Result<(ProjectPath, Self)> {
        ops::save_material_as(project, self, folder, name)
    }
    fn issues(&self, project_root: &Path) -> Vec<Issue> {
        validate_material(self, project_root)
    }
    fn to_text(&self) -> Result<String> {
        self.to_toml()
    }
    fn from_text(path: &Path, text: &str) -> Result<Self> {
        Material::from_toml(path, text)
    }
}

impl DocumentAsset for Scene {
    fn asset_id(&self) -> AssetId {
        self.id
    }
    fn asset_name(&self) -> &str {
        &self.name
    }
    fn load_file(path: &Path) -> Result<Self> {
        Scene::load(path)
    }
    fn save_file(&self, path: &Path) -> Result<()> {
        self.save(path)
    }
    fn find(project: &Project, id: AssetId) -> Result<(ProjectPath, Self)> {
        ops::find_scene(project, id)
    }
    fn save_as_new(
        &self,
        project: &Project,
        folder: Option<&ProjectPath>,
        name: &str,
    ) -> Result<(ProjectPath, Self)> {
        ops::save_scene_as(project, self, folder, name)
    }
    fn issues(&self, _project_root: &Path) -> Vec<Issue> {
        validate_scene_structure(self)
    }
    fn to_text(&self) -> Result<String> {
        self.to_toml()
    }
    fn from_text(path: &Path, text: &str) -> Result<Self> {
        Scene::from_toml(path, text)
    }
}

/// Folder (inside the project's derived data) where unsaved edits are kept
/// for crash recovery.
pub const RECOVERY_DIR: &str = "recovery";

/// An open material.
pub type MaterialDocument = AssetDocument<Material>;
/// An open scene.
pub type SceneDocument = AssetDocument<Scene>;

/// How a document was opened.
#[derive(Debug)]
pub enum OpenResult<T: DocumentAsset = Material> {
    /// Opened for editing (lock held).
    Editable(Box<AssetDocument<T>>),
    /// Another tool holds the lock; the caller may offer read-only mode via
    /// [`MaterialDocument::open_read_only`].
    Locked(LockInfo),
}

/// What happened to the file on disk since it was loaded or saved.
#[derive(Debug, Clone, PartialEq)]
pub enum DiskState<T = Material> {
    /// The file matches what this document last loaded or saved.
    Unchanged,
    /// Another program changed the file; contains the new version.
    Changed(Box<T>),
    /// The file was deleted or moved.
    Missing,
    /// The file changed and can no longer be read.
    Unreadable(String),
}

/// What [`MaterialDocument::sync_with_disk`] found, for the UI to report.
/// Each situation is reported once, when it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskEvent {
    /// Another program changed the file and the document had no unsaved
    /// changes: it now shows the new version.
    Reloaded,
    /// Another program changed the file while the document has unsaved
    /// changes. See [`MaterialDocument::conflict`] and
    /// [`MaterialDocument::resolve_conflict`].
    Conflict,
    /// The file was moved or deleted. Saving writes it again.
    Missing,
    /// The file changed and can no longer be read.
    Unreadable(String),
}

/// An open asset.
#[derive(Debug)]
pub struct AssetDocument<T: DocumentAsset = Material> {
    project: Project,
    path: ProjectPath,
    saved: T,
    /// The material being edited. UI code mutates it directly and calls
    /// [`MaterialDocument::commit`] when an interaction ends.
    pub current: T,
    history: History<T>,
    lock: Option<AssetLock>,
    application: String,
    conflict: Option<T>,
    file_missing: bool,
    unreadable: Option<String>,
}

impl<T: DocumentAsset> AssetDocument<T> {
    /// Opens the material with `id` for editing by `application`.
    pub fn open(project: &Project, id: AssetId, application: &str) -> Result<OpenResult<T>> {
        let (path, material) = T::find(project, id)?;
        match AssetLock::acquire(project.root(), id, application)? {
            LockOutcome::Acquired(lock) => Ok(OpenResult::Editable(Box::new(Self::build(
                project,
                path,
                material,
                Some(lock),
                application,
            )))),
            LockOutcome::HeldBy(info) => Ok(OpenResult::Locked(info)),
        }
    }

    /// Opens the material read-only (no lock is taken; saving is disabled,
    /// "save as" still works).
    pub fn open_read_only(project: &Project, id: AssetId, application: &str) -> Result<Self> {
        let (path, material) = T::find(project, id)?;
        Ok(Self::build(project, path, material, None, application))
    }

    fn build(
        project: &Project,
        path: ProjectPath,
        material: T,
        lock: Option<AssetLock>,
        application: &str,
    ) -> Self {
        AssetDocument {
            project: project.clone(),
            path,
            history: History::new(material.clone()),
            current: material.clone(),
            saved: material,
            lock,
            application: application.to_string(),
            conflict: None,
            file_missing: false,
            unreadable: None,
        }
    }

    /// The project the material belongs to.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Project-relative file path.
    pub fn path(&self) -> &ProjectPath {
        &self.path
    }

    /// Absolute file path.
    pub fn fs_path(&self) -> PathBuf {
        self.path.to_fs(self.project.root())
    }

    /// Asset id.
    pub fn id(&self) -> AssetId {
        self.saved.asset_id()
    }

    /// The last saved (or loaded) version.
    pub fn saved(&self) -> &T {
        &self.saved
    }

    /// Whether this document may be saved in place.
    pub fn is_read_only(&self) -> bool {
        self.lock.is_none()
    }

    /// Whether there are unsaved changes.
    pub fn is_dirty(&self) -> bool {
        self.current != self.saved
    }

    /// Ends an edit interaction (records one undo step if anything changed).
    pub fn commit(&mut self) -> bool {
        self.history.commit(&self.current)
    }

    /// Undo.
    pub fn undo(&mut self) -> bool {
        self.history.undo(&mut self.current)
    }

    /// Redo.
    pub fn redo(&mut self) -> bool {
        self.history.redo(&mut self.current)
    }

    /// Whether undo is possible.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo(&self.current)
    }

    /// Whether redo is possible.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo(&self.current)
    }

    /// Validation issues of the current version.
    pub fn issues(&self) -> Vec<Issue> {
        self.current.issues(self.project.root())
    }

    /// Saves atomically. Fails in read-only mode.
    pub fn save(&mut self) -> Result<()> {
        if self.is_read_only() {
            return Err(CoreError::InvalidName {
                name: self.current.asset_name().to_string(),
                reason: "this file is open read-only because another tool is editing it; \
                         use Save As to keep your changes in a new asset"
                    .to_string(),
            });
        }
        self.commit();
        self.current.save_file(&self.fs_path())?;
        self.saved = self.current.clone();
        self.clear_disk_state();
        self.discard_recovery();
        Ok(())
    }

    /// Saves the current version as a new material named `name` and switches
    /// this document to it (with a new id and its own lock).
    pub fn save_as(&mut self, name: &str) -> Result<()> {
        self.commit();
        // The unsaved edits now live in the new asset.
        self.discard_recovery();
        let folder = self
            .path
            .as_str()
            .rsplit_once('/')
            .map(|(dir, _)| ProjectPath::new(dir))
            .transpose()?;
        let (path, copy) = self
            .current
            .save_as_new(&self.project, folder.as_ref(), name)?;
        let lock =
            match AssetLock::acquire(self.project.root(), copy.asset_id(), &self.application)? {
                LockOutcome::Acquired(l) => Some(l),
                LockOutcome::HeldBy(_) => None,
            };
        // Release the old lock (if any) only after the new file exists.
        self.lock = lock;
        self.path = path;
        self.saved = copy.clone();
        self.current = copy.clone();
        self.history.reset(copy);
        self.clear_disk_state();
        Ok(())
    }

    fn clear_disk_state(&mut self) {
        self.conflict = None;
        self.file_missing = false;
        self.unreadable = None;
    }

    /// Compares the file on disk with the last loaded/saved version.
    pub fn disk_state(&self) -> DiskState<T> {
        let fs_path = self.fs_path();
        if !fs_path.is_file() {
            return DiskState::Missing;
        }
        match T::load_file(&fs_path) {
            Ok(m) if m == self.saved => DiskState::Unchanged,
            Ok(m) => DiskState::Changed(Box::new(m)),
            Err(e) => DiskState::Unreadable(e.to_string()),
        }
    }

    /// Replaces the document with the version on disk (discarding unsaved
    /// changes and history).
    pub fn reload(&mut self, from_disk: T) {
        self.saved = from_disk.clone();
        self.current = from_disk.clone();
        self.history.reset(from_disk);
        self.clear_disk_state();
        if !self.is_read_only() {
            self.discard_recovery();
        }
    }

    /// Where this document's unsaved edits are kept for crash recovery.
    pub fn recovery_path(&self) -> PathBuf {
        self.project
            .derived_dir()
            .join(RECOVERY_DIR)
            .join(format!("{}.toml", self.id()))
    }

    /// Writes unsaved edits to the recovery file, or removes it when there
    /// are none. Call periodically. Read-only documents never write (the
    /// tool holding the lock owns the recovery file).
    pub fn autosave(&self) -> Result<()> {
        if self.is_read_only() {
            return Ok(());
        }
        if !self.is_dirty() {
            self.discard_recovery();
            return Ok(());
        }
        let path = self.recovery_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| CoreError::io("create directory", dir, e))?;
        }
        crate::atomic::atomic_write(&path, self.current.to_text()?.as_bytes())
    }

    /// Unsaved edits left behind by an earlier session that ended without
    /// saving (e.g. a crash), with the time they were written. Only offered
    /// for editable documents, and only when they differ from the file.
    pub fn recovered(&self) -> Option<(T, std::time::SystemTime)> {
        if self.is_read_only() {
            return None;
        }
        let path = self.recovery_path();
        let text = std::fs::read_to_string(&path).ok()?;
        let when = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
        let asset = T::from_text(&path, &text).ok()?;
        (asset.asset_id() == self.id() && asset != self.saved).then_some((asset, when))
    }

    /// Replaces the current version with recovered edits (undoable).
    pub fn restore(&mut self, recovered: T) {
        self.commit();
        self.current = recovered;
        self.commit();
    }

    /// Deletes the recovery file, if any.
    pub fn discard_recovery(&self) {
        let path = self.recovery_path();
        if path.exists()
            && let Err(e) = std::fs::remove_file(&path)
        {
            tracing::warn!("could not remove recovery file {}: {e}", path.display());
        }
    }

    /// Keeps the in-memory version after an external change: the disk
    /// version becomes the new baseline, so the document stays dirty and the
    /// next save overwrites the external change deliberately.
    pub fn keep_mine(&mut self, from_disk: T) {
        self.saved = from_disk;
        self.conflict = None;
    }

    /// Reconciles the document with its file (call when the project watcher
    /// reports changes, and periodically). A clean document reloads
    /// silently; a dirty one records a conflict for the user to resolve.
    /// Returns an event only when a situation starts.
    pub fn sync_with_disk(&mut self) -> Option<DiskEvent> {
        match self.disk_state() {
            DiskState::Unchanged => {
                self.clear_disk_state();
                None
            }
            DiskState::Changed(disk) => {
                self.file_missing = false;
                self.unreadable = None;
                if !self.is_dirty() {
                    self.reload(*disk);
                    return Some(DiskEvent::Reloaded);
                }
                let new = self.conflict.as_ref() != Some(&*disk);
                self.conflict = Some(*disk);
                new.then_some(DiskEvent::Conflict)
            }
            DiskState::Missing => {
                self.unreadable = None;
                let new = !self.file_missing;
                self.file_missing = true;
                new.then_some(DiskEvent::Missing)
            }
            DiskState::Unreadable(e) => {
                self.file_missing = false;
                let new = self.unreadable.as_ref() != Some(&e);
                self.unreadable = Some(e.clone());
                new.then_some(DiskEvent::Unreadable(e))
            }
        }
    }

    /// The version on disk that conflicts with unsaved changes, if any.
    pub fn conflict(&self) -> Option<&T> {
        self.conflict.as_ref()
    }

    /// Resolves a conflict: keep the unsaved version (the next save
    /// overwrites the file) or load the version on disk.
    pub fn resolve_conflict(&mut self, keep_mine: bool) {
        if let Some(disk) = self.conflict.take() {
            if keep_mine {
                self.keep_mine(disk);
            } else {
                self.reload(disk);
            }
        }
    }

    /// Whether the file was moved or deleted (saving writes it again).
    pub fn is_file_missing(&self) -> bool {
        self.file_missing
    }

    /// Why the file cannot be read, if it changed into something invalid.
    pub fn unreadable(&self) -> Option<&str> {
        self.unreadable.as_deref()
    }

    /// Lock held by this document, if editable.
    pub fn lock_info(&self) -> Option<&LockInfo> {
        self.lock.as_ref().map(AssetLock::info)
    }

    /// Who holds the lock while this document is read-only (`None` if
    /// nobody does any more, or the document is editable).
    pub fn lock_holder(&self) -> Option<LockInfo> {
        if self.lock.is_some() {
            return None;
        }
        current_lock(self.project.root(), self.id()).ok().flatten()
    }

    /// Gives up the lock so another tool can edit the material; the
    /// document becomes read-only. Unsaved changes stay in memory.
    pub fn release_lock(&mut self) {
        if let Some(lock) = self.lock.take() {
            lock.release();
        }
    }

    /// Tries to make a read-only document editable again by taking the
    /// lock. Returns whether the document is now editable.
    pub fn try_acquire_lock(&mut self) -> Result<bool> {
        if self.lock.is_some() {
            return Ok(true);
        }
        match AssetLock::acquire(self.project.root(), self.id(), &self.application)? {
            LockOutcome::Acquired(lock) => {
                self.lock = Some(lock);
                Ok(true)
            }
            LockOutcome::HeldBy(_) => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Project, Material) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Doc").unwrap();
        let (_, m) = ops::create_material(&p, None, "Paint").unwrap();
        (dir, p, m)
    }

    fn editable(p: &Project, id: AssetId, app: &str) -> MaterialDocument {
        match MaterialDocument::open(p, id, app).unwrap() {
            OpenResult::Editable(d) => *d,
            OpenResult::Locked(i) => panic!("locked by {i:?}"),
        }
    }

    #[test]
    fn edit_undo_save() {
        let (_d, p, m) = setup();
        let mut doc = editable(&p, m.id, "Material Studio");
        assert!(!doc.is_dirty());
        doc.current.roughness_factor = 0.9;
        doc.commit();
        assert!(doc.is_dirty());
        assert!(doc.undo());
        assert!(!doc.is_dirty());
        assert!(doc.redo());
        doc.save().unwrap();
        assert!(!doc.is_dirty());
        assert_eq!(
            Material::load(&doc.fs_path()).unwrap().roughness_factor,
            0.9
        );
        assert_eq!(doc.disk_state(), DiskState::Unchanged);
    }

    #[test]
    fn second_opener_sees_lock_and_can_read_only() {
        let (_d, p, m) = setup();
        let _first = editable(&p, m.id, "Material Studio");
        match MaterialDocument::open(&p, m.id, "Vulpes Editor").unwrap() {
            OpenResult::Locked(info) => assert_eq!(info.application, "Material Studio"),
            OpenResult::Editable(_) => panic!("must be locked"),
        }
        let mut ro = MaterialDocument::open_read_only(&p, m.id, "Vulpes Editor").unwrap();
        assert!(ro.is_read_only());
        ro.current.metallic_factor = 1.0;
        assert!(ro.save().is_err());
        ro.save_as("Paint Copy").unwrap();
        assert!(!ro.is_read_only());
        assert_ne!(ro.id(), m.id);
        assert_eq!(ro.current.metallic_factor, 1.0);
        assert!(ro.path().as_str().ends_with("Paint Copy.material.toml"));
    }

    #[test]
    fn external_changes_are_detected() {
        let (_d, p, m) = setup();
        let mut doc = editable(&p, m.id, "Vulpes Editor");
        let mut external = m.clone();
        external.base_color_factor = [0.1, 0.2, 0.3, 1.0];
        external.save(&doc.fs_path()).unwrap();
        let DiskState::Changed(disk) = doc.disk_state() else {
            panic!("change not detected");
        };
        // Clean document: reload.
        doc.reload(*disk.clone());
        assert_eq!(doc.current.base_color_factor, [0.1, 0.2, 0.3, 1.0]);
        assert_eq!(doc.disk_state(), DiskState::Unchanged);

        // Dirty document + external change: keep mine stays dirty.
        doc.current.roughness_factor = 0.05;
        let mut external2 = (*disk).clone();
        external2.metallic_factor = 0.7;
        external2.save(&doc.fs_path()).unwrap();
        let DiskState::Changed(disk2) = doc.disk_state() else {
            panic!()
        };
        doc.keep_mine(*disk2);
        assert!(doc.is_dirty());
        assert_eq!(doc.disk_state(), DiskState::Unchanged);
        doc.save().unwrap();
        assert_eq!(
            Material::load(&doc.fs_path()).unwrap().roughness_factor,
            0.05
        );

        std::fs::remove_file(doc.fs_path()).unwrap();
        assert_eq!(doc.disk_state(), DiskState::Missing);
        std::fs::write(doc.fs_path(), "broken = [").unwrap();
        assert!(matches!(doc.disk_state(), DiskState::Unreadable(_)));
    }

    #[test]
    fn lock_released_on_drop() {
        let (_d, p, m) = setup();
        drop(editable(&p, m.id, "A"));
        drop(editable(&p, m.id, "B"));
    }

    #[test]
    fn sync_with_disk_reports_each_situation_once() {
        let (_d, p, m) = setup();
        let mut doc = editable(&p, m.id, "Vulpes Editor");
        assert_eq!(doc.sync_with_disk(), None);

        // Clean document: silent reload.
        let mut ext = m.clone();
        ext.metallic_factor = 0.4;
        ext.save(&doc.fs_path()).unwrap();
        assert_eq!(doc.sync_with_disk(), Some(DiskEvent::Reloaded));
        assert_eq!(doc.current.metallic_factor, 0.4);
        assert_eq!(doc.sync_with_disk(), None);

        // Dirty document: one conflict event, then resolution.
        doc.current.roughness_factor = 0.9;
        ext.metallic_factor = 0.5;
        ext.save(&doc.fs_path()).unwrap();
        assert_eq!(doc.sync_with_disk(), Some(DiskEvent::Conflict));
        assert_eq!(doc.sync_with_disk(), None, "reported once");
        assert_eq!(doc.conflict().unwrap().metallic_factor, 0.5);
        doc.resolve_conflict(false);
        assert!(doc.conflict().is_none());
        assert_eq!(doc.current.metallic_factor, 0.5);
        assert!(!doc.is_dirty());

        // Missing, then unreadable, then fixed by saving.
        std::fs::remove_file(doc.fs_path()).unwrap();
        assert_eq!(doc.sync_with_disk(), Some(DiskEvent::Missing));
        assert_eq!(doc.sync_with_disk(), None);
        assert!(doc.is_file_missing());
        std::fs::write(doc.fs_path(), "broken = [").unwrap();
        assert!(matches!(
            doc.sync_with_disk(),
            Some(DiskEvent::Unreadable(_))
        ));
        assert_eq!(doc.sync_with_disk(), None);
        assert!(doc.unreadable().is_some());
        doc.save().unwrap();
        assert!(doc.unreadable().is_none() && !doc.is_file_missing());
        assert_eq!(doc.sync_with_disk(), None);
    }

    #[test]
    fn lock_hand_off_between_tools() {
        let (_d, p, m) = setup();
        let mut editor = editable(&p, m.id, "Vulpes Editor");
        editor.release_lock();
        assert!(editor.is_read_only());
        assert!(editor.lock_holder().is_none());

        let studio = editable(&p, m.id, "Material Studio");
        assert_eq!(editor.lock_holder().unwrap().application, "Material Studio");
        assert!(!editor.try_acquire_lock().unwrap(), "studio holds it");
        drop(studio);
        assert!(editor.try_acquire_lock().unwrap());
        assert!(!editor.is_read_only());
        assert!(editor.try_acquire_lock().unwrap(), "idempotent");
    }

    #[test]
    fn scene_documents_share_the_same_machinery() {
        let (_d, p, _) = setup();
        let (_, scene) = ops::create_scene(&p, None, "Level").unwrap();
        let mut doc = match SceneDocument::open(&p, scene.id, "Vulpes Editor").unwrap() {
            OpenResult::Editable(d) => *d,
            OpenResult::Locked(i) => panic!("locked by {i:?}"),
        };
        assert!(matches!(
            SceneDocument::open(&p, scene.id, "Other").unwrap(),
            OpenResult::Locked(_)
        ));
        let id = doc.current.add_entity("Crate", None);
        doc.commit();
        doc.current.entity_mut(id).unwrap().translation = [0.0, 2.0, 0.0];
        doc.commit();
        assert!(doc.undo());
        assert_eq!(doc.current.entity(id).unwrap().translation, [0.0; 3]);
        doc.save().unwrap();
        assert_eq!(Scene::load(&doc.fs_path()).unwrap().entities.len(), 2);

        // Structural problems are reported without touching other files.
        doc.current.entity_mut(id).unwrap().scale = [0.0, 1.0, 1.0];
        assert!(doc.issues().iter().any(|i| i.code == "scene-zero-scale"));
        // Opening a material id as a scene is a clear error.
        let (_, m) = ops::create_material(&p, None, "Other").unwrap();
        assert!(SceneDocument::open(&p, m.id, "x").is_err());
    }

    #[test]
    fn unsaved_edits_survive_a_crash() {
        let (_d, p, m) = setup();
        let mut doc = editable(&p, m.id, "Vulpes Editor");
        doc.autosave().unwrap();
        assert!(!doc.recovery_path().exists(), "nothing to keep when clean");
        doc.current.roughness_factor = 0.123;
        doc.autosave().unwrap();
        assert!(doc.recovery_path().exists());
        drop(doc); // "crash": the edits were never saved

        // A read-only opener (another tool editing) is not offered them.
        let holder = editable(&p, m.id, "Material Studio");
        let ro = MaterialDocument::open_read_only(&p, m.id, "Vulpes Editor").unwrap();
        assert!(ro.recovered().is_none());
        ro.autosave().unwrap();
        drop(ro);
        drop(holder);

        let mut doc = editable(&p, m.id, "Vulpes Editor");
        let (recovered, _when) = doc.recovered().expect("offered");
        assert_eq!(recovered.roughness_factor, 0.123);
        doc.restore(recovered);
        assert!(doc.is_dirty());
        assert!(doc.undo(), "restoring is undoable");
        assert!(doc.redo());
        doc.save().unwrap();
        assert!(!doc.recovery_path().exists(), "saving clears recovery");
        assert!(doc.recovered().is_none());

        // Discarding (reload of the saved version) clears it too.
        doc.current.metallic_factor = 0.9;
        doc.autosave().unwrap();
        let saved = doc.saved().clone();
        doc.reload(saved);
        assert!(!doc.recovery_path().exists());
    }
}
