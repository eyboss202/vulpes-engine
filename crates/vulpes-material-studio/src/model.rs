//! Material Studio state and operations, without UI types.

use std::path::Path;
use std::time::SystemTime;

use vulpes_app::AppDirs;
use vulpes_app::hub::HubRegistry;
use vulpes_app::launch::AppId;
use vulpes_core::assetdb::list_image_files;
use vulpes_core::{
    AssetDatabase, AssetId, DiskEvent, LockInfo, Material, MaterialDocument, OpenResult, Project,
    ProjectPath, ProjectWatcher, TextureSlot, ops,
};

/// Name written into locks and recent-work entries.
pub const APP_NAME: &str = "Material Studio";

/// Something the UI should tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Warning(String),
    Error(String),
}

/// Result of trying to open a material.
#[derive(Debug)]
pub enum OpenAttempt {
    Opened,
    Locked(LockInfo),
}

/// An open project.
#[derive(Debug)]
pub struct Session {
    /// The project.
    pub project: Project,
    /// Its assets.
    pub db: AssetDatabase,
    /// Images available as textures.
    pub images: Vec<ProjectPath>,
    /// The open material, if any.
    pub doc: Option<MaterialDocument>,
    /// Unsaved edits of the open material from an earlier session.
    pub recovery: Option<(Material, SystemTime)>,
    watcher: Option<ProjectWatcher>,
}

/// Material Studio state.
#[derive(Debug)]
pub struct Studio {
    /// Vulpes data directories (for recent work and the project list).
    pub dirs: AppDirs,
    /// The open project.
    pub session: Option<Session>,
}

impl Studio {
    /// Creates an empty studio.
    pub fn new(dirs: AppDirs) -> Self {
        Studio {
            dirs,
            session: None,
        }
    }

    /// Opens a project (closing the current one; the caller has already
    /// dealt with unsaved changes).
    pub fn open_project(&mut self, path: &Path) -> Result<(), String> {
        let project = Project::open(path).map_err(|e| e.to_string())?;
        let db = AssetDatabase::scan(&project).map_err(|e| e.to_string())?;
        let images = list_image_files(&project).unwrap_or_default();
        let watcher = match ProjectWatcher::new(&project) {
            Ok(w) => Some(w),
            Err(e) => {
                tracing::warn!("file watching unavailable: {e}");
                None
            }
        };
        let _ = HubRegistry::update(&self.dirs, |r| {
            r.touch(&project);
            Ok(())
        });
        self.session = Some(Session {
            project,
            db,
            images,
            doc: None,
            recovery: None,
            watcher,
        });
        Ok(())
    }

    /// Closes the project (and the material, releasing its lock).
    pub fn close_project(&mut self) {
        self.session = None;
    }

    fn session(&mut self) -> Result<&mut Session, String> {
        self.session
            .as_mut()
            .ok_or_else(|| "Open a project first.".to_string())
    }

    /// Opens a material for editing.
    pub fn open_material(&mut self, id: AssetId) -> Result<OpenAttempt, String> {
        let dirs = self.dirs.clone();
        let s = self.session()?;
        s.doc = None; // release the previous lock first
        s.recovery = None;
        match MaterialDocument::open(&s.project, id, APP_NAME).map_err(|e| e.to_string())? {
            OpenResult::Editable(doc) => {
                record_work(&dirs, &s.project, &doc);
                s.recovery = doc.recovered();
                s.doc = Some(*doc);
                Ok(OpenAttempt::Opened)
            }
            OpenResult::Locked(info) => Ok(OpenAttempt::Locked(info)),
        }
    }

    /// Opens a material read-only (after a lock warning).
    pub fn open_material_read_only(&mut self, id: AssetId) -> Result<(), String> {
        let dirs = self.dirs.clone();
        let s = self.session()?;
        let doc = MaterialDocument::open_read_only(&s.project, id, APP_NAME)
            .map_err(|e| e.to_string())?;
        record_work(&dirs, &s.project, &doc);
        s.doc = Some(doc);
        Ok(())
    }

    /// Closes the open material.
    pub fn close_material(&mut self) {
        if let Some(s) = &mut self.session {
            s.doc = None;
            s.recovery = None;
        }
    }

    /// Writes unsaved edits to the recovery file (call periodically).
    pub fn autosave(&self) {
        if let Some(doc) = self.doc()
            && let Err(e) = doc.autosave()
        {
            tracing::warn!("autosave of {} failed: {e}", doc.path());
        }
    }

    /// Restores the offered unsaved edits (undoable).
    pub fn restore_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && let (Some(doc), Some((m, _))) = (&mut s.doc, s.recovery.take())
        {
            doc.restore(m);
        }
    }

    /// Declines the offered unsaved edits and deletes them.
    pub fn discard_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && s.recovery.take().is_some()
            && let Some(doc) = &s.doc
        {
            doc.discard_recovery();
        }
    }

    /// Creates a material and opens it.
    pub fn create_material(&mut self, name: &str) -> Result<AssetId, String> {
        let s = self.session()?;
        let (_, m) = ops::create_material(&s.project, None, name).map_err(|e| e.to_string())?;
        s.db.rescan().map_err(|e| e.to_string())?;
        match self.open_material(m.id)? {
            OpenAttempt::Opened => Ok(m.id),
            OpenAttempt::Locked(_) => Err("the new material is locked unexpectedly".to_string()),
        }
    }

    /// Imports an image file and assigns it to `slot` of the open material.
    pub fn import_texture(
        &mut self,
        source: &Path,
        slot: TextureSlot,
    ) -> Result<ProjectPath, String> {
        let s = self.session()?;
        let path = ops::import_texture(&s.project, source).map_err(|e| e.to_string())?;
        s.images = list_image_files(&s.project).unwrap_or_default();
        if let Some(doc) = &mut s.doc {
            *doc.current.texture_mut(slot) = Some(path.clone());
            doc.commit();
        }
        Ok(path)
    }

    /// Saves the open material.
    pub fn save(&mut self) -> Result<(), String> {
        let s = self.session()?;
        let doc = s.doc.as_mut().ok_or("No material is open.")?;
        doc.save().map_err(|e| e.to_string())?;
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Saves the open material under a new name (new asset).
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        let dirs = self.dirs.clone();
        let s = self.session()?;
        let doc = s.doc.as_mut().ok_or("No material is open.")?;
        doc.save_as(name).map_err(|e| e.to_string())?;
        record_work(&dirs, &s.project, doc);
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Processes file-system changes: refreshes the material list and
    /// images, and reconciles the open material with its file.
    pub fn poll_changes(&mut self, force: bool) -> Vec<Notice> {
        let mut notices = Vec::new();
        let Some(s) = &mut self.session else {
            return notices;
        };
        let changed = s.watcher.as_ref().is_some_and(|w| !w.poll().is_empty());
        if !changed && !force {
            return notices;
        }
        if let Err(e) = s.db.rescan() {
            notices.push(Notice::Error(format!("Could not rescan the project: {e}")));
        }
        s.images = list_image_files(&s.project).unwrap_or_default();
        let Some(doc) = &mut s.doc else {
            return notices;
        };
        match doc.sync_with_disk() {
            None => {}
            Some(DiskEvent::Reloaded) => notices.push(Notice::Info(
                "Material reloaded: it was changed by another program.".to_string(),
            )),
            Some(DiskEvent::Conflict) => notices.push(Notice::Warning(
                "This material was changed by another program while you have unsaved changes."
                    .to_string(),
            )),
            Some(DiskEvent::Missing) => notices.push(Notice::Warning(
                "The material file was moved or deleted. Save to write it again, or Save As to create a new one."
                    .to_string(),
            )),
            Some(DiskEvent::Unreadable(e)) => notices.push(Notice::Error(format!(
                "The material file was changed by another program and can no longer be read: {e}"
            ))),
        }
        notices
    }

    /// Resolves an external-change conflict.
    pub fn resolve_conflict(&mut self, keep_mine: bool) {
        if let Some(doc) = self.doc_mut() {
            doc.resolve_conflict(keep_mine);
        }
    }

    /// The open document, if any.
    pub fn doc(&self) -> Option<&MaterialDocument> {
        self.session.as_ref().and_then(|s| s.doc.as_ref())
    }

    /// Mutable access to the open document.
    pub fn doc_mut(&mut self) -> Option<&mut MaterialDocument> {
        self.session.as_mut().and_then(|s| s.doc.as_mut())
    }

    /// Whether there are unsaved changes.
    pub fn is_dirty(&self) -> bool {
        self.doc().is_some_and(MaterialDocument::is_dirty)
    }
}

fn record_work(dirs: &AppDirs, project: &Project, doc: &MaterialDocument) {
    let result = HubRegistry::update(dirs, |r| {
        r.record_work(
            project,
            doc.id(),
            &doc.current.name,
            AppId::MaterialStudio.executable_stem(),
        );
        Ok(())
    });
    if let Err(e) = result {
        tracing::warn!("could not record recent work: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use vulpes_core::AssetLock;

    fn studio() -> (tempfile::TempDir, Studio, Project) {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(&dir.path().join("P"), "P").unwrap();
        let s = Studio::new(AppDirs::under(&dir.path().join("home")));
        (dir, s, project)
    }

    #[test]
    fn create_edit_save_and_recent_work() {
        let (_d, mut s, p) = studio();
        assert!(s.create_material("X").is_err(), "needs a project");
        s.open_project(p.root()).unwrap();
        let id = s.create_material("Brushed Steel").unwrap();
        let doc = s.doc_mut().unwrap();
        doc.current.metallic_factor = 1.0;
        doc.commit();
        assert!(s.is_dirty());
        s.save().unwrap();
        assert!(!s.is_dirty());
        let saved = ops::find_material(&p, id).unwrap().1;
        assert_eq!(saved.metallic_factor, 1.0);
        let reg = HubRegistry::load(&s.dirs).unwrap();
        assert_eq!(reg.recent_work[0].asset, id);
        assert_eq!(reg.projects.len(), 1);
    }

    #[test]
    fn locked_material_offers_read_only() {
        let (_d, mut s, p) = studio();
        let (_, m) = ops::create_material(&p, None, "Shared").unwrap();
        let _editor_lock = match AssetLock::acquire(p.root(), m.id, "Vulpes Editor").unwrap() {
            vulpes_core::LockOutcome::Acquired(l) => l,
            _ => panic!(),
        };
        s.open_project(p.root()).unwrap();
        match s.open_material(m.id).unwrap() {
            OpenAttempt::Locked(info) => assert_eq!(info.application, "Vulpes Editor"),
            OpenAttempt::Opened => panic!("must report the lock"),
        }
        s.open_material_read_only(m.id).unwrap();
        assert!(s.doc().unwrap().is_read_only());
        assert!(s.save().is_err());
        s.save_as("Shared Copy").unwrap();
        assert!(!s.doc().unwrap().is_read_only());
        assert_eq!(s.session.as_ref().unwrap().db.len(), 2);
    }

    #[test]
    fn import_texture_assigns_slot() {
        let (d, mut s, p) = studio();
        s.open_project(p.root()).unwrap();
        s.create_material("T").unwrap();
        let src = d.path().join("albedo.png");
        image::RgbImage::from_pixel(2, 2, image::Rgb([9, 9, 9]))
            .save(&src)
            .unwrap();
        let path = s.import_texture(&src, TextureSlot::BaseColor).unwrap();
        assert_eq!(path.as_str(), "assets/textures/albedo.png");
        assert_eq!(
            s.doc().unwrap().current.base_color_texture.as_ref(),
            Some(&path)
        );
        assert_eq!(s.session.as_ref().unwrap().images, vec![path]);
    }

    #[test]
    fn external_changes_reload_or_conflict() {
        let (_d, mut s, p) = studio();
        s.open_project(p.root()).unwrap();
        s.create_material("E").unwrap();
        let file = s.doc().unwrap().fs_path();

        // Clean: reload silently.
        let mut ext = s.doc().unwrap().saved().clone();
        ext.roughness_factor = 0.11;
        ext.save(&file).unwrap();
        let notices = s.poll_changes(true);
        assert!(
            matches!(notices.last(), Some(Notice::Info(_))),
            "{notices:?}"
        );
        assert_eq!(s.doc().unwrap().current.roughness_factor, 0.11);

        // Dirty: conflict, then keep mine.
        s.doc_mut().unwrap().current.metallic_factor = 0.9;
        ext.roughness_factor = 0.22;
        ext.save(&file).unwrap();
        s.poll_changes(true);
        assert!(s.doc().unwrap().conflict().is_some());
        s.resolve_conflict(true);
        assert!(s.is_dirty());
        assert_eq!(s.doc().unwrap().current.metallic_factor, 0.9);

        // Deleted.
        std::fs::remove_file(&file).unwrap();
        s.poll_changes(true);
        assert!(s.doc().unwrap().is_file_missing());
        s.save().unwrap();
        assert!(file.is_file());
    }

    #[test]
    fn watcher_drives_poll() {
        let (_d, mut s, p) = studio();
        s.open_project(p.root()).unwrap();
        assert!(s.poll_changes(false).is_empty());
        ops::create_material(&p, None, "From CLI").unwrap();
        let mut seen = false;
        for _ in 0..50 {
            s.poll_changes(false);
            if s.session.as_ref().unwrap().db.len() == 1 {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(seen, "material created elsewhere appears in the list");
    }

    #[test]
    fn unsaved_edits_are_recovered_after_a_crash() {
        let (_d, mut s, p) = studio();
        s.open_project(p.root()).unwrap();
        let id = s.create_material("Crashy").unwrap();
        s.doc_mut().unwrap().current.roughness_factor = 0.77;
        s.autosave();
        let dirs = s.dirs.clone();
        drop(s); // crash

        let mut s = Studio::new(dirs);
        s.open_project(p.root()).unwrap();
        s.open_material(id).unwrap();
        assert!(s.session.as_ref().unwrap().recovery.is_some());
        s.restore_recovery();
        assert_eq!(s.doc().unwrap().current.roughness_factor, 0.77);
        assert!(s.is_dirty());
        s.save().unwrap();
        s.close_material();
        s.open_material(id).unwrap();
        assert!(s.session.as_ref().unwrap().recovery.is_none());
    }
}
