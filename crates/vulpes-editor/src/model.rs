//! Editor state and operations, without UI types.
//!
//! The Editor keeps the selected material open as a [`MaterialDocument`]
//! (editable when it gets the asset lock, read-only otherwise). Opening the
//! material in Material Studio hands the lock over: the Editor releases it,
//! starts the Studio, shows the material read-only while the Studio edits
//! it, and takes the lock back once the Studio has let go of it.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use vulpes_app::AppDirs;
use vulpes_app::hub::HubRegistry;
use vulpes_app::launch::{AppId, LaunchArgs, Launcher};
use vulpes_core::assetdb::list_image_files;
use vulpes_core::document::AssetDocument;
use vulpes_core::{
    AssetDatabase, AssetId, AssetKind, Collider, DiskEvent, DocumentAsset, EntityId, InputKey,
    InputMap, Issue, LockInfo, Material, MaterialDocument, MeshRenderer, OpenResult, Project,
    ProjectPath, ProjectWatcher, Scene, SceneDocument, TextureSlot, ops,
};
use vulpes_render::PreviewShape;

/// Name written into locks and recent-work entries.
pub const APP_NAME: &str = "Vulpes Editor";

/// How long the Editor waits for Material Studio to take a handed-over
/// lock before it takes the lock back itself.
pub const HANDOFF_TIMEOUT: Duration = Duration::from_secs(20);

/// Something the UI should tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Warning(String),
    Error(String),
}

/// What the Inspector shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    /// The asset selected in Assets.
    #[default]
    Asset,
    /// The entity selected in the open scene.
    Entity,
    /// The open scene's environment (sky and ambient light).
    Environment,
}

/// A material handed over to Material Studio.
#[derive(Debug, Clone, Copy)]
struct Handoff {
    started: Instant,
    /// Another process has held the lock since the hand-off.
    seen_holder: bool,
}

/// A change to the project's input map (see [`EditorModel::edit_input`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEdit {
    /// Bind a key to an action (created if needed).
    Bind(String, InputKey),
    /// Remove a key from an action.
    Unbind(String, InputKey),
    /// Add a project action without keys.
    Add(String),
    /// Remove a project action.
    Remove(String),
    /// Restore the default bindings of the built-in actions.
    ResetBuiltins,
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
    /// Selected asset in the asset browser.
    pub selected: Option<AssetId>,
    /// The selected material, opened for editing or read-only.
    pub doc: Option<MaterialDocument>,
    /// Result of the last "Validate project" run.
    pub report: Option<Vec<Issue>>,
    /// Who holds the lock while the open material is read-only (refreshed
    /// when changes are polled).
    pub lock_holder: Option<LockInfo>,
    /// The scene open in the Viewport and Hierarchy.
    pub scene: Option<SceneDocument>,
    /// Selected entity of the open scene.
    pub selected_entity: Option<EntityId>,
    /// What the Inspector shows.
    pub focus: Focus,
    /// Who holds the open scene's lock while it is read-only.
    pub scene_lock_holder: Option<LockInfo>,
    /// Unsaved material edits found from an earlier session, offered for
    /// restoring.
    pub material_recovery: Option<(Material, SystemTime)>,
    /// Unsaved scene edits found from an earlier session.
    pub scene_recovery: Option<(Scene, SystemTime)>,
    /// The project's input actions (`input.toml`), or why the file cannot
    /// be read. Reloaded when changes are polled.
    pub input: Result<InputMap, String>,
    handoff: Option<Handoff>,
    watcher: Option<ProjectWatcher>,
}

impl Session {
    /// Whether the open material is currently handed over to Material
    /// Studio.
    pub fn is_handed_off(&self) -> bool {
        self.handoff.is_some()
    }
}

/// Editor state.
#[derive(Debug)]
pub struct EditorModel {
    /// Vulpes data directories.
    pub dirs: AppDirs,
    /// The open project.
    pub session: Option<Session>,
    handoff_timeout: Duration,
}

impl EditorModel {
    /// Creates an editor with no project.
    pub fn new(dirs: AppDirs) -> Self {
        EditorModel {
            dirs,
            session: None,
            handoff_timeout: HANDOFF_TIMEOUT,
        }
    }

    /// Opens a project (the caller has already dealt with unsaved changes).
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
        tracing::info!(project = %project.root().display(), "opened project \"{}\"", project.name());
        let input = InputMap::load(&project).map_err(|e| e.to_string());
        self.session = Some(Session {
            project,
            db,
            images,
            selected: None,
            doc: None,
            report: None,
            lock_holder: None,
            scene: None,
            selected_entity: None,
            focus: Focus::Asset,
            scene_lock_holder: None,
            material_recovery: None,
            scene_recovery: None,
            input,
            handoff: None,
            watcher,
        });
        // Open the project's default scene, if it has one.
        let default_scene = self
            .session
            .as_ref()
            .and_then(|s| s.project.manifest().default_scene)
            .filter(|id| {
                self.session
                    .as_ref()
                    .is_some_and(|s| s.db.by_id(*id).is_some_and(|e| e.scene().is_some()))
            });
        if let Some(id) = default_scene
            && let Err(e) = self.open_scene(id)
        {
            tracing::warn!("could not open the default scene: {e}");
        }
        Ok(())
    }

    /// Renames the project (manifest and Hub list).
    pub fn rename_project(&mut self, name: &str) -> Result<(), String> {
        let dirs = self.dirs.clone();
        let s = self.session_mut()?;
        s.project.rename(name).map_err(|e| e.to_string())?;
        let _ = HubRegistry::update(&dirs, |r| {
            r.touch(&s.project);
            Ok(())
        });
        Ok(())
    }

    /// Sets (or clears) the scene opened with the project.
    pub fn set_default_scene(&mut self, scene: Option<AssetId>) -> Result<(), String> {
        let s = self.session_mut()?;
        s.project
            .set_default_scene(scene)
            .map_err(|e| e.to_string())
    }

    /// Changes the project's input map. The file is re-read first so that
    /// edits made by other tools are kept; nothing is written when it is
    /// invalid.
    pub fn edit_input(&mut self, edit: InputEdit) -> Result<(), String> {
        let s = self.session_mut()?;
        let mut map = InputMap::load(&s.project).map_err(|e| e.to_string());
        let result = map.as_mut().map_err(|e| e.clone()).and_then(|m| {
            match &edit {
                InputEdit::Bind(action, key) => m.bind(action, *key).map(drop),
                InputEdit::Unbind(action, key) => m.unbind(action, Some(*key)).map(drop),
                InputEdit::Add(action) => m.add_action(action),
                InputEdit::Remove(action) => m.remove_action(action),
                InputEdit::ResetBuiltins => {
                    m.reset_builtins();
                    Ok(())
                }
            }
            .and_then(|()| m.save(&s.project))
            .map_err(|e| e.to_string())
        });
        s.input = map;
        result
    }

    /// Writes unsaved edits of the open documents to their recovery files
    /// (call periodically).
    pub fn autosave(&self) {
        let Some(s) = &self.session else { return };
        if let Some(d) = &s.doc
            && let Err(e) = d.autosave()
        {
            tracing::warn!("autosave of {} failed: {e}", d.path());
        }
        if let Some(d) = &s.scene
            && let Err(e) = d.autosave()
        {
            tracing::warn!("autosave of {} failed: {e}", d.path());
        }
    }

    /// Restores the offered unsaved material edits (undoable).
    pub fn restore_material_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && let (Some(doc), Some((m, _))) = (&mut s.doc, s.material_recovery.take())
        {
            doc.restore(m);
        }
    }

    /// Restores the offered unsaved scene edits (undoable).
    pub fn restore_scene_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && let (Some(doc), Some((sc, _))) = (&mut s.scene, s.scene_recovery.take())
        {
            doc.restore(sc);
        }
    }

    /// Declines the offered material recovery and deletes it.
    pub fn discard_material_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && s.material_recovery.take().is_some()
            && let Some(doc) = &s.doc
        {
            doc.discard_recovery();
        }
    }

    /// Declines the offered scene recovery and deletes it.
    pub fn discard_scene_recovery(&mut self) {
        if let Some(s) = &mut self.session
            && s.scene_recovery.take().is_some()
            && let Some(doc) = &s.scene
        {
            doc.discard_recovery();
        }
    }

    /// Closes the project (releasing any lock).
    pub fn close_project(&mut self) {
        self.session = None;
    }

    fn session_mut(&mut self) -> Result<&mut Session, String> {
        self.session
            .as_mut()
            .ok_or_else(|| "Open a project first.".to_string())
    }

    /// Selects an asset and opens it in the inspector: editable if no other
    /// tool is editing it, read-only otherwise. The caller has already dealt
    /// with unsaved changes to the previous selection.
    pub fn select(&mut self, id: AssetId) -> Result<(), String> {
        let dirs = self.dirs.clone();
        let s = self.session_mut()?;
        s.doc = None; // release the previous lock first
        s.handoff = None;
        s.lock_holder = None;
        s.material_recovery = None;
        s.selected = Some(id);
        s.focus = Focus::Asset;
        if s.db.mesh(id).is_some() {
            // Meshes are shown, not edited, in this version.
            return Ok(());
        }
        if s.db.by_id(id).is_some_and(|e| e.kind == AssetKind::Scene) {
            s.selected = None;
            return Err(
                "Scenes are opened in the Viewport and Hierarchy, not selected.".to_string(),
            );
        }
        let doc =
            match MaterialDocument::open(&s.project, id, APP_NAME).map_err(|e| e.to_string())? {
                OpenResult::Editable(doc) => *doc,
                OpenResult::Locked(info) => {
                    tracing::info!(
                        "material is being edited in {} (pid {}); opened read-only",
                        info.application,
                        info.pid
                    );
                    s.lock_holder = Some(info);
                    MaterialDocument::open_read_only(&s.project, id, APP_NAME)
                        .map_err(|e| e.to_string())?
                }
            };
        record_work(&dirs, &s.project, &doc);
        s.material_recovery = doc.recovered();
        s.doc = Some(doc);
        Ok(())
    }

    /// Creates a material and selects it.
    pub fn create_material(&mut self, name: &str) -> Result<AssetId, String> {
        let s = self.session_mut()?;
        let (path, m) = ops::create_material(&s.project, None, name).map_err(|e| e.to_string())?;
        s.db.rescan().map_err(|e| e.to_string())?;
        tracing::info!("created material \"{}\" at {path}", m.name);
        self.select(m.id)?;
        Ok(m.id)
    }

    /// Imports an image and assigns it to `slot` of the open material.
    pub fn import_texture(
        &mut self,
        source: &Path,
        slot: TextureSlot,
    ) -> Result<ProjectPath, String> {
        let s = self.session_mut()?;
        let path = ops::import_texture(&s.project, source).map_err(|e| e.to_string())?;
        s.images = list_image_files(&s.project).unwrap_or_default();
        if let Some(doc) = &mut s.doc
            && !doc.is_read_only()
        {
            *doc.current.texture_mut(slot) = Some(path.clone());
            doc.commit();
        }
        tracing::info!("imported texture {path}");
        Ok(path)
    }

    /// Imports a glTF file as a mesh asset and selects it.
    pub fn import_mesh(&mut self, source: &Path) -> Result<AssetId, String> {
        let s = self.session_mut()?;
        let (path, mesh) = ops::import_mesh(&s.project, source, None).map_err(|e| e.to_string())?;
        s.db.rescan().map_err(|e| e.to_string())?;
        tracing::info!("imported mesh \"{}\" at {path}", mesh.name);
        self.select(mesh.id)?;
        Ok(mesh.id)
    }

    /// Saves the open material.
    pub fn save(&mut self) -> Result<(), String> {
        let s = self.session_mut()?;
        let doc = s.doc.as_mut().ok_or("No material is selected.")?;
        doc.save().map_err(|e| e.to_string())?;
        tracing::info!("saved {}", doc.path());
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Saves the open material as a new asset and selects it.
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        let dirs = self.dirs.clone();
        let s = self.session_mut()?;
        let doc = s.doc.as_mut().ok_or("No material is selected.")?;
        doc.save_as(name).map_err(|e| e.to_string())?;
        tracing::info!("saved as {}", doc.path());
        record_work(&dirs, &s.project, doc);
        s.selected = Some(doc.id());
        s.handoff = None;
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Opens the selected material in Material Studio. The material must
    /// have no unsaved changes (the UI offers to save first). The Editor
    /// releases its lock so the Studio can edit, and keeps showing the
    /// material read-only until the Studio is done.
    pub fn open_in_material_studio(&mut self, launcher: &dyn Launcher) -> Result<(), String> {
        let s = self.session_mut()?;
        let doc = s
            .doc
            .as_mut()
            .ok_or("Select a material to open in Material Studio.")?;
        if doc.is_dirty() {
            return Err("Save or discard the changes to this material first.".to_string());
        }
        if let Some(holder) = doc.lock_holder() {
            return Err(format!(
                "\"{}\" is already being edited in {} (process {}).",
                doc.current.name, holder.application, holder.pid
            ));
        }
        if s.handoff.is_some() {
            return Err(format!(
                "Material Studio is already opening \"{}\".",
                doc.current.name
            ));
        }
        let args = LaunchArgs::asset(s.project.root(), doc.id());
        let had_lock = !doc.is_read_only();
        doc.release_lock();
        match launcher.launch(AppId::MaterialStudio, &args) {
            Ok(pid) => {
                tracing::info!(pid, "opened {} in Material Studio", doc.path());
                if had_lock {
                    s.handoff = Some(Handoff {
                        started: Instant::now(),
                        seen_holder: false,
                    });
                }
                Ok(())
            }
            Err(e) => {
                if had_lock {
                    let _ = doc.try_acquire_lock();
                }
                Err(e.to_string())
            }
        }
    }

    /// Runs the open scene in Vulpes Player (ADR 0013). The scene must have
    /// no unsaved changes: the player reads the file.
    pub fn run_scene(&self, launcher: &dyn Launcher) -> Result<(), String> {
        let s = self
            .session
            .as_ref()
            .ok_or_else(|| "Open a project first.".to_string())?;
        let doc = s.scene.as_ref().ok_or("Open a scene to run it.")?;
        if doc.is_dirty() {
            return Err("Save the scene first; the player runs the saved file.".to_string());
        }
        let pid = launcher
            .launch(
                AppId::Player,
                &LaunchArgs::asset(s.project.root(), doc.id()),
            )
            .map_err(|e| e.to_string())?;
        tracing::info!(pid, "running scene {} in Vulpes Player", doc.path());
        Ok(())
    }

    /// Starts Material Studio on this project without a material.
    pub fn launch_material_studio(&self, launcher: &dyn Launcher) -> Result<(), String> {
        let s = self
            .session
            .as_ref()
            .ok_or_else(|| "Open a project first.".to_string())?;
        launcher
            .launch(
                AppId::MaterialStudio,
                &LaunchArgs::project(s.project.root()),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Tries to make a read-only material editable here ("Edit here").
    /// Returns whether it is editable now.
    pub fn take_back(&mut self) -> Result<bool, String> {
        let s = self.session_mut()?;
        let Some(doc) = &mut s.doc else {
            return Ok(false);
        };
        let ok = doc.try_acquire_lock().map_err(|e| e.to_string())?;
        if ok {
            s.handoff = None;
            s.lock_holder = None;
        } else {
            s.lock_holder = doc.lock_holder();
        }
        Ok(ok)
    }

    /// Opens a scene in the Viewport and Hierarchy: editable, or read-only
    /// if another tool is editing it. The caller has dealt with unsaved
    /// changes to the previous scene.
    pub fn open_scene(&mut self, id: AssetId) -> Result<(), String> {
        let s = self.session_mut()?;
        s.scene = None; // release the previous lock first
        s.selected_entity = None;
        s.scene_lock_holder = None;
        s.scene_recovery = None;
        let doc = match SceneDocument::open(&s.project, id, APP_NAME).map_err(|e| e.to_string())? {
            OpenResult::Editable(doc) => *doc,
            OpenResult::Locked(info) => {
                tracing::info!(
                    "scene is being edited in {} (pid {}); opened read-only",
                    info.application,
                    info.pid
                );
                s.scene_lock_holder = Some(info);
                SceneDocument::open_read_only(&s.project, id, APP_NAME)
                    .map_err(|e| e.to_string())?
            }
        };
        tracing::info!("opened scene {}", doc.path());
        s.scene_recovery = doc.recovered();
        s.scene = Some(doc);
        Ok(())
    }

    /// Closes the open scene (releasing its lock).
    pub fn close_scene(&mut self) {
        if let Some(s) = &mut self.session {
            s.scene = None;
            s.selected_entity = None;
            s.scene_lock_holder = None;
            s.focus = Focus::Asset;
        }
    }

    /// Creates a scene and opens it.
    pub fn create_scene(&mut self, name: &str) -> Result<AssetId, String> {
        let s = self.session_mut()?;
        let (path, scene) = ops::create_scene(&s.project, None, name).map_err(|e| e.to_string())?;
        s.db.rescan().map_err(|e| e.to_string())?;
        tracing::info!("created scene \"{}\" at {path}", scene.name);
        self.open_scene(scene.id)?;
        Ok(scene.id)
    }

    /// The open scene.
    pub fn scene(&self) -> Option<&SceneDocument> {
        self.session.as_ref().and_then(|s| s.scene.as_ref())
    }

    /// Mutable access to the open scene.
    pub fn scene_mut(&mut self) -> Option<&mut SceneDocument> {
        self.session.as_mut().and_then(|s| s.scene.as_mut())
    }

    /// Whether the open scene has unsaved changes.
    pub fn is_scene_dirty(&self) -> bool {
        self.scene().is_some_and(AssetDocument::is_dirty)
    }

    /// Saves the open scene.
    pub fn save_scene(&mut self) -> Result<(), String> {
        let s = self.session_mut()?;
        let doc = s.scene.as_mut().ok_or("No scene is open.")?;
        doc.save().map_err(|e| e.to_string())?;
        tracing::info!("saved {}", doc.path());
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Saves the open scene as a new scene asset and keeps editing the copy.
    pub fn save_scene_as(&mut self, name: &str) -> Result<(), String> {
        let s = self.session_mut()?;
        let doc = s.scene.as_mut().ok_or("No scene is open.")?;
        doc.save_as(name).map_err(|e| e.to_string())?;
        tracing::info!("saved scene as {}", doc.path());
        s.scene_lock_holder = None;
        s.db.rescan().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Selects an entity of the open scene (or none) and shows it in the
    /// Inspector.
    pub fn select_entity(&mut self, id: Option<EntityId>) {
        if let Some(s) = &mut self.session {
            s.selected_entity = id.filter(|id| {
                s.scene
                    .as_ref()
                    .is_some_and(|d| d.current.entity(*id).is_some())
            });
            if s.selected_entity.is_some() {
                s.focus = Focus::Entity;
            }
        }
    }

    /// Shows the open scene's environment in the Inspector.
    pub fn focus_environment(&mut self) {
        if let Some(s) = &mut self.session
            && s.scene.is_some()
        {
            s.focus = Focus::Environment;
            s.selected_entity = None;
        }
    }

    /// Shows the selected asset (not the entity) in the Inspector.
    pub fn focus_asset(&mut self) {
        if let Some(s) = &mut self.session {
            s.focus = Focus::Asset;
        }
    }

    fn editable_scene(&mut self) -> Result<&mut SceneDocument, String> {
        let doc = self
            .scene_mut()
            .ok_or_else(|| "Open a scene first.".to_string())?;
        if doc.is_read_only() {
            return Err("This scene is read-only because another tool is editing it.".to_string());
        }
        Ok(doc)
    }

    /// Adds an entity (optionally drawing `mesh`) under `parent`, selects
    /// it and records an undo step.
    pub fn add_entity(
        &mut self,
        name: &str,
        parent: Option<EntityId>,
        mesh: Option<AssetId>,
    ) -> Result<EntityId, String> {
        let doc = self.editable_scene()?;
        let id = doc.current.add_entity(name, parent);
        if let Some(mesh) = mesh {
            doc.current
                .entity_mut(id)
                .expect("just added")
                .mesh_renderer = Some(MeshRenderer {
                mesh,
                material: None,
            });
        }
        doc.commit();
        self.select_entity(Some(id));
        Ok(id)
    }

    /// Adds a built-in shape to the scene. The shape's mesh asset (e.g.
    /// "Cube") is created in the project the first time.
    pub fn add_primitive(&mut self, shape: PreviewShape) -> Result<EntityId, String> {
        self.editable_scene()?;
        let s = self.session_mut()?;
        let name = shape.label();
        let existing =
            s.db.entries()
                .find(|e| e.mesh().is_some_and(|m| m.name == name))
                .and_then(|e| e.id());
        let mesh = match existing {
            Some(id) => id,
            None => {
                let gltf = shape.mesh().to_gltf(name);
                let (_, mesh) = ops::create_mesh_from_gltf(&s.project, name, gltf.as_bytes())
                    .map_err(|e| e.to_string())?;
                s.db.rescan().map_err(|e| e.to_string())?;
                mesh.id
            }
        };
        self.add_entity(name, None, Some(mesh))
    }

    /// Removes an entity and its children.
    pub fn delete_entity(&mut self, id: EntityId) -> Result<usize, String> {
        let doc = self.editable_scene()?;
        let n = doc.current.remove_entity(id);
        doc.commit();
        if let Some(s) = &mut self.session
            && s.selected_entity.is_some_and(|sel| {
                s.scene
                    .as_ref()
                    .is_some_and(|d| d.current.entity(sel).is_none())
            })
        {
            s.selected_entity = None;
        }
        Ok(n)
    }

    /// Duplicates an entity and its children and selects the copy.
    pub fn duplicate_entity(&mut self, id: EntityId) -> Result<EntityId, String> {
        let doc = self.editable_scene()?;
        let copy = doc
            .current
            .duplicate(id)
            .ok_or_else(|| "The entity does not exist.".to_string())?;
        doc.commit();
        self.select_entity(Some(copy));
        Ok(copy)
    }

    /// Local bounds of the mesh drawn by entity `id` in the open scene.
    fn entity_mesh_bounds(&mut self, id: EntityId) -> Result<([f32; 3], [f32; 3]), String> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| "Open a project first.".to_string())?;
        let mesh = session
            .scene
            .as_ref()
            .and_then(|d| d.current.entity(id))
            .and_then(|e| e.mesh_renderer.as_ref())
            .map(|r| r.mesh)
            .ok_or_else(|| "The object has no mesh renderer.".to_string())?;
        ops::mesh_bounds(session.project.root(), &session.db, mesh)
    }

    /// Gives entity `id` a collider (ADR 0016): a box around its mesh when
    /// it has one, otherwise a 1 m box. Records an undo step.
    pub fn add_collider(&mut self, id: EntityId) -> Result<(), String> {
        let collider = match self.entity_mesh_bounds(id) {
            Ok((lo, hi)) => Collider::fitted(vulpes_core::ColliderShape::Box, lo, hi),
            Err(_) => Collider::default(),
        };
        let doc = self.editable_scene()?;
        let e = doc
            .current
            .entity_mut(id)
            .ok_or_else(|| "The entity does not exist.".to_string())?;
        if e.collider.is_some() {
            return Err("The object already has a collider.".to_string());
        }
        e.collider = Some(collider);
        doc.commit();
        Ok(())
    }

    /// Resizes entity `id`'s collider to enclose its mesh, keeping the
    /// shape, friction and bounciness. Records an undo step.
    pub fn fit_collider_to_mesh(&mut self, id: EntityId) -> Result<(), String> {
        let (lo, hi) = self.entity_mesh_bounds(id)?;
        let doc = self.editable_scene()?;
        let Some(c) = doc.current.entity_mut(id).and_then(|e| e.collider.as_mut()) else {
            return Err("The object has no collider.".to_string());
        };
        let mut fitted = Collider::fitted(c.shape, lo, hi);
        fitted.friction = c.friction;
        fitted.restitution = c.restitution;
        *c = fitted;
        doc.commit();
        Ok(())
    }

    /// Moves an entity under another one (or to the top level).
    pub fn reparent_entity(
        &mut self,
        id: EntityId,
        parent: Option<EntityId>,
    ) -> Result<(), String> {
        let doc = self.editable_scene()?;
        doc.current.reparent(id, parent)?;
        doc.commit();
        Ok(())
    }

    /// Scenes and entities that use the asset `id`.
    /// (The open scene counts with its unsaved changes.)
    pub fn references(&self, id: AssetId) -> Vec<ops::Reference> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        let open = s.scene.as_ref().map(|d| d.id());
        let mut refs: Vec<ops::Reference> =
            s.db.entries()
                .filter(|e| e.id() != open || open.is_none())
                .filter_map(|e| Some((e, e.scene()?)))
                .flat_map(|(e, scene)| ops::scene_references(scene, &e.path, id))
                .collect();
        if let Some(d) = &s.scene {
            refs.extend(ops::scene_references(&d.current, d.path(), id));
        }
        refs
    }

    /// Closes the documents showing asset `id` (they must have no unsaved
    /// changes) so its file can be renamed or deleted. Returns which ones
    /// were open: (material, scene).
    fn release_asset(&mut self, id: AssetId) -> Result<(bool, bool), String> {
        let s = self.session_mut()?;
        let material = s.doc.as_ref().is_some_and(|d| d.id() == id);
        let scene = s.scene.as_ref().is_some_and(|d| d.id() == id);
        if (material && s.doc.as_ref().is_some_and(AssetDocument::is_dirty))
            || (scene && s.scene.as_ref().is_some_and(AssetDocument::is_dirty))
        {
            return Err("Save or discard its unsaved changes first.".to_string());
        }
        if material {
            s.doc = None;
            s.material_recovery = None;
        }
        if scene {
            s.scene = None;
            s.selected_entity = None;
            s.scene_recovery = None;
        }
        Ok((material, scene))
    }

    /// Renames an asset (file and name; its id and references stay valid).
    pub fn rename_asset(&mut self, id: AssetId, new_name: &str) -> Result<(), String> {
        let path = self
            .session
            .as_ref()
            .and_then(|s| s.db.by_id(id))
            .map(|e| e.path.clone())
            .ok_or("The asset no longer exists.")?;
        let (material, scene) = self.release_asset(id)?;
        let s = self.session_mut()?;
        let result = ops::rename_asset(&s.project, &path, new_name).map_err(|e| e.to_string());
        s.db.rescan().map_err(|e| e.to_string())?;
        // Reopen what was open, renamed or not.
        if material {
            self.select(id)?;
        }
        if scene {
            self.open_scene(id)?;
        }
        result.map(|p| tracing::info!("renamed {path} to {p}"))
    }

    /// Deletes an asset (moved to the project's trash folder).
    pub fn delete_asset(&mut self, id: AssetId) -> Result<(), String> {
        let path = self
            .session
            .as_ref()
            .and_then(|s| s.db.by_id(id))
            .map(|e| e.path.clone())
            .ok_or("The asset no longer exists.")?;
        let (material, scene) = self.release_asset(id)?;
        let s = self.session_mut()?;
        match ops::delete_asset(&s.project, &path) {
            Ok(_) => {
                if s.selected == Some(id) {
                    s.selected = None;
                }
                s.db.rescan().map_err(|e| e.to_string())?;
                Ok(())
            }
            Err(e) => {
                if material {
                    self.select(id)?;
                }
                if scene {
                    self.open_scene(id)?;
                }
                Err(e.to_string())
            }
        }
    }

    /// Gives an entity's mesh renderer a material.
    pub fn assign_material(&mut self, entity: EntityId, material: AssetId) -> Result<(), String> {
        let doc = self.editable_scene()?;
        let e = doc
            .current
            .entity_mut(entity)
            .ok_or("The object no longer exists.")?;
        let name = e.name.clone();
        let r = e
            .mesh_renderer
            .as_mut()
            .ok_or_else(|| format!("'{name}' has no mesh renderer to give a material to."))?;
        r.material = Some(material);
        doc.commit();
        Ok(())
    }

    /// Meshes and materials available for pickers: (id, name), by name.
    pub fn assets_of(&self, kind: AssetKind) -> Vec<(AssetId, String)> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        let mut out: Vec<(AssetId, String)> =
            s.db.entries()
                .filter(|e| e.kind == kind)
                .filter_map(|e| Some((e.id()?, e.display_name())))
                .collect();
        out.sort_by_key(|(_, n)| n.to_lowercase());
        out
    }

    /// Validates the whole project and keeps the report.
    pub fn validate(&mut self) -> Result<(usize, usize), String> {
        let s = self.session_mut()?;
        let report = ops::validate_project(&s.project).map_err(|e| e.to_string())?;
        let errors = report
            .issues
            .iter()
            .filter(|i| i.severity == vulpes_core::Severity::Error)
            .count();
        let warnings = report.issues.len() - errors;
        for issue in &report.issues {
            match issue.severity {
                vulpes_core::Severity::Error => tracing::error!("{}", issue.message),
                vulpes_core::Severity::Warning => tracing::warn!("{}", issue.message),
            }
        }
        tracing::info!(
            "validation: {} asset(s), {errors} error(s), {warnings} warning(s)",
            report.asset_count
        );
        s.report = Some(report.issues);
        Ok((errors, warnings))
    }

    /// Processes file-system changes (`force` also rechecks without a
    /// watcher event, e.g. every few seconds): refreshes assets and images,
    /// reconciles the open material with its file, and takes its lock back
    /// when no other tool holds it any more.
    pub fn poll_changes(&mut self, force: bool) -> Vec<Notice> {
        let timeout = self.handoff_timeout;
        let mut notices = Vec::new();
        let Some(s) = &mut self.session else {
            return notices;
        };
        let changed = s.watcher.as_ref().is_some_and(|w| !w.poll().is_empty());
        if !changed && !force {
            return notices;
        }
        match s.db.rescan() {
            Ok(changes) if !changes.is_empty() => {
                tracing::info!("{} asset file(s) changed on disk", changes.len());
            }
            Ok(_) => {}
            Err(e) => notices.push(Notice::Error(format!("Could not rescan the project: {e}"))),
        }
        s.images = list_image_files(&s.project).unwrap_or_default();
        s.input = InputMap::load(&s.project).map_err(|e| e.to_string());
        if let Some(scene) = &mut s.scene {
            sync_notice(scene, "scene", &mut notices);
            s.scene_lock_holder = None;
            if scene.is_read_only() && !scene.is_file_missing() {
                let holder = scene.lock_holder();
                if holder.is_none() {
                    if let Ok(true) = scene.try_acquire_lock() {
                        notices.push(Notice::Info(format!(
                            "Scene \"{}\" is no longer being edited elsewhere; you can edit it here.",
                            scene.current.name
                        )));
                    }
                } else {
                    s.scene_lock_holder = holder;
                }
            }
        }
        let Some(doc) = &mut s.doc else {
            return notices;
        };
        let name = doc.current.name.clone();
        match doc.sync_with_disk() {
            None => {}
            Some(DiskEvent::Reloaded) => {
                tracing::info!("reloaded {} (changed on disk)", doc.path());
                notices.push(Notice::Info(format!(
                    "\"{}\" was updated on disk and reloaded.",
                    doc.current.name
                )));
            }
            Some(DiskEvent::Conflict) => notices.push(Notice::Warning(format!(
                "\"{name}\" was changed by another program while you have unsaved changes."
            ))),
            Some(DiskEvent::Missing) => notices.push(Notice::Warning(format!(
                "The file of \"{name}\" was moved or deleted."
            ))),
            Some(DiskEvent::Unreadable(e)) => notices.push(Notice::Error(format!(
                "The file of \"{name}\" can no longer be read: {e}"
            ))),
        }

        // Lock management for a read-only material.
        s.lock_holder = None;
        if doc.is_read_only() && !doc.is_file_missing() {
            let holder = doc.lock_holder();
            s.lock_holder = holder.clone();
            let may_take = match &mut s.handoff {
                Some(h) => {
                    // The Editor released its own lock, so any holder is another tool.
                    if holder.is_some() {
                        h.seen_holder = true;
                    }
                    holder.is_none() && (h.seen_holder || h.started.elapsed() >= timeout)
                }
                None => holder.is_none(),
            };
            if may_take {
                match doc.try_acquire_lock() {
                    Ok(true) => {
                        s.handoff = None;
                        s.lock_holder = None;
                        tracing::info!("{} can be edited in the Editor again", doc.path());
                        notices.push(Notice::Info(format!(
                            "\"{}\" is no longer being edited elsewhere; you can edit it here.",
                            doc.current.name
                        )));
                    }
                    Ok(false) => {}
                    Err(e) => tracing::warn!("could not take the lock: {e}"),
                }
            }
        }
        notices
    }

    /// Resolves an external-change conflict of the open material.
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

/// Reports a document's disk events as notices.
fn sync_notice<T: DocumentAsset>(
    doc: &mut AssetDocument<T>,
    what: &str,
    notices: &mut Vec<Notice>,
) {
    let name = doc.current.asset_name().to_string();
    match doc.sync_with_disk() {
        None => {}
        Some(DiskEvent::Reloaded) => {
            tracing::info!("reloaded {} (changed on disk)", doc.path());
            notices.push(Notice::Info(format!(
                "The {what} \"{name}\" was updated on disk and reloaded."
            )));
        }
        Some(DiskEvent::Conflict) => notices.push(Notice::Warning(format!(
            "The {what} \"{name}\" was changed by another program while you have unsaved changes."
        ))),
        Some(DiskEvent::Missing) => notices.push(Notice::Warning(format!(
            "The file of the {what} \"{name}\" was moved or deleted."
        ))),
        Some(DiskEvent::Unreadable(e)) => notices.push(Notice::Error(format!(
            "The file of the {what} \"{name}\" can no longer be read: {e}"
        ))),
    }
}

fn record_work(dirs: &AppDirs, project: &Project, doc: &MaterialDocument) {
    let result = HubRegistry::update(dirs, |r| {
        r.record_work(
            project,
            doc.id(),
            &doc.current.name,
            AppId::Editor.executable_stem(),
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
    use std::cell::RefCell;
    use std::path::PathBuf;
    use vulpes_app::launch::LaunchError;
    use vulpes_core::{AssetLock, LockOutcome, Material};

    #[derive(Default)]
    struct FakeLauncher {
        launched: RefCell<Vec<(AppId, LaunchArgs)>>,
        fail: bool,
    }

    impl Launcher for FakeLauncher {
        fn launch(&self, app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError> {
            if self.fail {
                return Err(LaunchError::NotFound {
                    app: app.display_name(),
                    exe: app.executable_name(),
                    path: PathBuf::from("/nowhere"),
                });
            }
            self.launched.borrow_mut().push((app, args.clone()));
            Ok(4242)
        }
        fn locate(&self, app: AppId) -> Result<PathBuf, LaunchError> {
            Ok(PathBuf::from(app.executable_name()))
        }
    }

    fn editor() -> (tempfile::TempDir, EditorModel, Project) {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(&dir.path().join("P"), "P").unwrap();
        let mut e = EditorModel::new(AppDirs::under(&dir.path().join("home")));
        e.open_project(project.root()).unwrap();
        (dir, e, project)
    }

    fn studio_lock(p: &Project, id: AssetId) -> AssetLock {
        match AssetLock::acquire(p.root(), id, "Material Studio").unwrap() {
            LockOutcome::Acquired(l) => l,
            LockOutcome::HeldBy(i) => panic!("held by {i:?}"),
        }
    }

    #[test]
    fn input_map_is_edited_and_external_changes_are_kept() {
        use vulpes_core::input::actions;
        let (_d, mut e, p) = editor();
        let input = |e: &EditorModel| e.session.as_ref().unwrap().input.clone().unwrap();
        assert_eq!(input(&e), InputMap::default());

        e.edit_input(InputEdit::Add("jump".into())).unwrap();
        e.edit_input(InputEdit::Bind("jump".into(), InputKey::Space))
            .unwrap();
        // Another tool (the CLI) changes the file meanwhile.
        let mut other = InputMap::load(&p).unwrap();
        other.bind("crouch", InputKey::C).unwrap();
        other.save(&p).unwrap();
        e.edit_input(InputEdit::Unbind(actions::MOVE_UP.into(), InputKey::E))
            .unwrap();
        let map = InputMap::load(&p).unwrap();
        assert_eq!(map.keys("crouch"), [InputKey::C], "external edit kept");
        assert_eq!(map.keys("jump"), [InputKey::Space]);
        assert!(map.keys(actions::MOVE_UP).is_empty());
        assert_eq!(input(&e), map);

        assert!(
            e.edit_input(InputEdit::Remove(actions::SPRINT.into()))
                .is_err()
        );
        assert!(e.edit_input(InputEdit::Add("Bad Name".into())).is_err());
        e.edit_input(InputEdit::Remove("jump".into())).unwrap();
        e.edit_input(InputEdit::ResetBuiltins).unwrap();
        assert_eq!(input(&e).keys(actions::MOVE_UP), [InputKey::E]);

        // An invalid file is reported and never overwritten.
        std::fs::write(InputMap::path(&p), "broken = [").unwrap();
        e.poll_changes(true);
        assert!(e.session.as_ref().unwrap().input.is_err());
        assert!(e.edit_input(InputEdit::ResetBuiltins).is_err());
        assert_eq!(
            std::fs::read_to_string(InputMap::path(&p)).unwrap(),
            "broken = ["
        );
    }

    #[test]
    fn create_select_edit_save() {
        let (_d, mut e, p) = editor();
        let id = e.create_material("Rust").unwrap();
        assert_eq!(e.session.as_ref().unwrap().selected, Some(id));
        assert!(!e.doc().unwrap().is_read_only());
        e.doc_mut().unwrap().current.roughness_factor = 0.3;
        assert!(e.is_dirty());
        e.save().unwrap();
        assert!(!e.is_dirty());
        assert_eq!(ops::find_material(&p, id).unwrap().1.roughness_factor, 0.3);
        let reg = HubRegistry::load(&e.dirs).unwrap();
        assert_eq!(reg.recent_work[0].asset, id);
        assert_eq!(reg.recent_work[0].application, "vulpes-editor");
    }

    #[test]
    fn material_locked_elsewhere_opens_read_only_then_becomes_editable() {
        let (_d, mut e, p) = editor();
        let (_, m) = ops::create_material(&p, None, "Shared").unwrap();
        let lock = studio_lock(&p, m.id);
        e.poll_changes(true);
        e.select(m.id).unwrap();
        let doc = e.doc().unwrap();
        assert!(doc.is_read_only());
        assert_eq!(doc.lock_holder().unwrap().application, "Material Studio");
        assert!(e.save().is_err());
        assert!(e.poll_changes(true).is_empty(), "still locked");
        drop(lock);
        let notices = e.poll_changes(true);
        assert!(
            matches!(notices.as_slice(), [Notice::Info(_)]),
            "{notices:?}"
        );
        assert!(!e.doc().unwrap().is_read_only());
    }

    #[test]
    fn hand_off_to_material_studio_and_back() {
        let (_d, mut e, p) = editor();
        let id = e.create_material("Paint").unwrap();
        let launcher = FakeLauncher::default();

        // Unsaved changes must be dealt with first.
        e.doc_mut().unwrap().current.metallic_factor = 1.0;
        assert!(e.open_in_material_studio(&launcher).is_err());
        e.save().unwrap();

        e.open_in_material_studio(&launcher).unwrap();
        let launched = launcher.launched.borrow().clone();
        assert_eq!(launched.len(), 1);
        assert_eq!(launched[0].0, AppId::MaterialStudio);
        assert_eq!(launched[0].1, LaunchArgs::asset(p.root(), id));
        assert!(e.doc().unwrap().is_read_only());
        assert!(e.session.as_ref().unwrap().is_handed_off());
        assert!(
            e.open_in_material_studio(&launcher).is_err(),
            "no second Studio for the same material"
        );

        // Before the Studio has started, the Editor must not take the lock
        // back (the Studio would then open read-only).
        e.poll_changes(true);
        assert!(e.doc().unwrap().is_read_only());

        // The Studio takes the lock, edits and saves.
        let lock = studio_lock(&p, id);
        e.poll_changes(true);
        let mut studio_version = ops::find_material(&p, id).unwrap();
        studio_version.1.base_color_factor = [0.9, 0.1, 0.1, 1.0];
        studio_version
            .1
            .save(&studio_version.0.to_fs(p.root()))
            .unwrap();
        let notices = e.poll_changes(true);
        assert!(
            notices
                .iter()
                .any(|n| matches!(n, Notice::Info(m) if m.contains("reloaded"))),
            "{notices:?}"
        );
        assert_eq!(
            e.doc().unwrap().current.base_color_factor,
            [0.9, 0.1, 0.1, 1.0]
        );
        assert!(e.doc().unwrap().is_read_only());

        // The Studio closes: the Editor can edit again.
        drop(lock);
        e.poll_changes(true);
        assert!(!e.doc().unwrap().is_read_only());
        assert!(!e.session.as_ref().unwrap().is_handed_off());
    }

    #[test]
    fn hand_off_times_out_if_the_studio_never_takes_the_lock() {
        let (_d, mut e, _p) = editor();
        e.create_material("Paint").unwrap();
        e.handoff_timeout = Duration::ZERO;
        e.open_in_material_studio(&FakeLauncher::default()).unwrap();
        e.poll_changes(true);
        assert!(!e.doc().unwrap().is_read_only());
    }

    #[test]
    fn failed_launch_keeps_the_material_editable() {
        let (_d, mut e, _p) = editor();
        e.create_material("Paint").unwrap();
        let launcher = FakeLauncher {
            fail: true,
            ..Default::default()
        };
        let err = e.open_in_material_studio(&launcher).unwrap_err();
        assert!(err.contains("vulpes-material-studio"), "{err}");
        assert!(!e.doc().unwrap().is_read_only());
        assert!(!e.session.as_ref().unwrap().is_handed_off());
    }

    #[test]
    fn external_change_with_unsaved_edits_is_a_conflict() {
        let (_d, mut e, p) = editor();
        let id = e.create_material("Glass").unwrap();
        e.doc_mut().unwrap().current.roughness_factor = 0.05;
        let (path, mut m): (ProjectPath, Material) = ops::find_material(&p, id).unwrap();
        m.metallic_factor = 0.8;
        m.save(&path.to_fs(p.root())).unwrap();
        let notices = e.poll_changes(true);
        assert!(
            matches!(notices.as_slice(), [Notice::Warning(_)]),
            "{notices:?}"
        );
        assert!(e.doc().unwrap().conflict().is_some());
        e.resolve_conflict(true);
        assert!(e.is_dirty());
        e.save().unwrap();
        let saved = ops::find_material(&p, id).unwrap().1;
        assert_eq!(saved.roughness_factor, 0.05);
        assert_eq!(saved.metallic_factor, 0.0, "kept mine deliberately");
    }

    #[test]
    fn validate_reports_missing_textures() {
        let (_d, mut e, p) = editor();
        let (path, mut m) = ops::create_material(&p, None, "Broken").unwrap();
        m.normal_texture = Some(ProjectPath::new("assets/textures/gone.png").unwrap());
        m.save(&path.to_fs(p.root())).unwrap();
        let (errors, _) = e.validate().unwrap();
        assert!(errors >= 1);
        let report = e.session.as_ref().unwrap().report.as_ref().unwrap();
        let issue = report
            .iter()
            .find(|i| i.message.contains("gone.png"))
            .unwrap();
        assert_eq!(issue.asset, Some(m.id), "lets the UI select the material");
    }

    #[test]
    fn corrupt_and_missing_files_give_actionable_errors() {
        let (d, mut e, p) = editor();
        // A material file that cannot be parsed is listed, not fatal.
        std::fs::create_dir_all(p.assets_dir().join("materials")).unwrap();
        std::fs::write(
            p.assets_dir().join("materials/Bad.material.toml"),
            "this is = not [valid",
        )
        .unwrap();
        e.poll_changes(true);
        let db = &e.session.as_ref().unwrap().db;
        assert_eq!(db.len(), 1);
        assert!(db.entries().next().unwrap().content.is_err());
        let (errors, _) = e.validate().unwrap();
        assert_eq!(errors, 1);

        // A corrupt manifest: opening fails with a message naming the file.
        std::fs::write(p.root().join("vulpes-project.toml"), "garbage = [").unwrap();
        let err = e.open_project(p.root()).unwrap_err();
        assert!(err.contains("vulpes-project.toml"), "{err}");

        // A folder that is not a project.
        let err = e.open_project(d.path()).unwrap_err();
        assert!(err.contains("vulpes-project.toml"), "{err}");
    }

    #[test]
    fn import_and_select_a_mesh() {
        let (d, mut e, p) = editor();
        let file = d.path().join("Box.gltf");
        std::fs::write(&file, crate::test_support::cube_gltf(1.0)).unwrap();
        let id = e.import_mesh(&file).unwrap();
        let s = e.session.as_ref().unwrap();
        assert_eq!(s.selected, Some(id));
        assert!(s.doc.is_none(), "meshes open no material document");
        assert!(s.db.mesh(id).is_some());
        assert!(p.root().join("assets/meshes/Box/Box.gltf").is_file());

        // Selecting a material afterwards opens it normally.
        let mat = e.create_material("Paint").unwrap();
        e.select(id).unwrap();
        assert!(e.doc().is_none());
        e.select(mat).unwrap();
        assert!(e.doc().is_some());

        let bad = d.path().join("bad.glb");
        std::fs::write(&bad, b"nope").unwrap();
        assert!(
            e.import_mesh(&bad)
                .unwrap_err()
                .contains("cannot be imported as a mesh")
        );
    }

    #[test]
    fn colliders_fit_the_mesh_and_undo() {
        let (_d, mut e, _p) = editor();
        e.create_scene("Level").unwrap();
        let cube = e.add_primitive(PreviewShape::Cube).unwrap();
        let empty = e.add_entity("Empty", None, None).unwrap();

        e.add_collider(empty).unwrap();
        let collider = |e: &EditorModel, id| {
            e.session
                .as_ref()
                .unwrap()
                .scene
                .as_ref()
                .unwrap()
                .current
                .entity(id)
                .unwrap()
                .collider
                .clone()
        };
        assert_eq!(
            collider(&e, empty),
            Some(Collider::default()),
            "no mesh: 1 m box"
        );
        assert!(e.add_collider(empty).is_err(), "only one");
        assert!(e.fit_collider_to_mesh(empty).is_err(), "no mesh to fit");

        e.add_collider(cube).unwrap();
        let c = collider(&e, cube).unwrap();
        let (lo, hi) = c.local_bounds();
        assert!(hi[1] > lo[1] && hi[0] > lo[0], "fitted to the cube: {c:?}");

        // Shrink it, then fit again: the shape and material stay.
        let doc = e.scene_mut().unwrap();
        let c = doc
            .current
            .entity_mut(cube)
            .unwrap()
            .collider
            .as_mut()
            .unwrap();
        c.set_shape(vulpes_core::ColliderShape::Sphere);
        c.radius = Some(0.1);
        c.friction = 0.9;
        doc.commit();
        e.fit_collider_to_mesh(cube).unwrap();
        let c = collider(&e, cube).unwrap();
        assert_eq!(c.shape, vulpes_core::ColliderShape::Sphere);
        assert!(c.radius() > 0.1);
        assert_eq!(c.friction, 0.9);

        e.scene_mut().unwrap().undo();
        assert_eq!(
            collider(&e, cube).unwrap().radius,
            Some(0.1),
            "fitting is one undo step"
        );
    }

    #[test]
    fn scene_editing_lifecycle() {
        let (_d, mut e, p) = editor();
        assert!(e.add_entity("X", None, None).is_err(), "needs a scene");
        let scene_id = e.create_scene("Level").unwrap();
        assert!(!e.is_scene_dirty());

        let cube = e.add_primitive(PreviewShape::Cube).unwrap();
        let cube2 = e.add_primitive(PreviewShape::Cube).unwrap();
        let meshes = e.assets_of(AssetKind::Mesh);
        assert_eq!(meshes.len(), 1, "the Cube mesh asset is created once");
        let s = e.session.as_ref().unwrap();
        assert_eq!(s.selected_entity, Some(cube2));
        assert_eq!(s.focus, Focus::Entity);

        let child = e.add_entity("Child", Some(cube), None).unwrap();
        let copy = e.duplicate_entity(cube).unwrap();
        let doc = e.scene().unwrap();
        assert_eq!(doc.current.children(Some(copy)).len(), 1);
        e.reparent_entity(cube2, Some(cube)).unwrap();
        assert!(
            e.reparent_entity(cube, Some(child)).is_err(),
            "cycle refused"
        );
        e.select_entity(Some(cube2));
        assert_eq!(e.delete_entity(cube).unwrap(), 3); // cube, child, cube2
        assert!(e.session.as_ref().unwrap().selected_entity.is_none());
        assert!(e.scene_mut().unwrap().undo());
        assert!(e.scene().unwrap().current.entity(child).is_some());

        assert!(e.is_scene_dirty());
        e.save_scene().unwrap();
        assert!(!e.is_scene_dirty());
        let saved = ops::find_scene(&p, scene_id).unwrap().1;
        assert_eq!(
            saved.entities.len(),
            e.scene().unwrap().current.entities.len()
        );
        assert!(ops::validate_project(&p).unwrap().issues.is_empty());

        // Selecting an asset moves the Inspector focus back to assets.
        let m = e.create_material("Paint").unwrap();
        assert_eq!(e.session.as_ref().unwrap().focus, Focus::Asset);
        assert_eq!(e.session.as_ref().unwrap().selected, Some(m));
        e.close_scene();
        assert!(e.scene().is_none());
    }

    #[test]
    fn scene_locked_elsewhere_is_read_only_until_released() {
        let (_d, mut e, p) = editor();
        let (_, scene) = ops::create_scene(&p, None, "Shared").unwrap();
        let lock = studio_lock(&p, scene.id);
        e.poll_changes(true);
        e.open_scene(scene.id).unwrap();
        assert!(e.scene().unwrap().is_read_only());
        assert!(e.session.as_ref().unwrap().scene_lock_holder.is_some());
        assert!(e.add_entity("X", None, None).is_err());
        drop(lock);
        let notices = e.poll_changes(true);
        assert!(
            notices
                .iter()
                .any(|n| matches!(n, Notice::Info(m) if m.contains("Shared"))),
            "{notices:?}"
        );
        assert!(!e.scene().unwrap().is_read_only());
        assert!(e.add_entity("X", None, None).is_ok());
    }

    #[test]
    fn scene_changed_on_disk_reloads_when_clean() {
        let (_d, mut e, p) = editor();
        let id = e.create_scene("Disk").unwrap();
        let (path, mut on_disk) = ops::find_scene(&p, id).unwrap();
        on_disk.add_entity("From CLI", None);
        on_disk.save(&path.to_fs(p.root())).unwrap();
        let notices = e.poll_changes(true);
        assert!(
            notices
                .iter()
                .any(|n| matches!(n, Notice::Info(m) if m.contains("reloaded"))),
            "{notices:?}"
        );
        assert_eq!(e.scene().unwrap().current.entities.len(), 2);
    }

    #[test]
    fn run_scene_launches_the_player_with_the_saved_scene() {
        let (_d, mut e, p) = editor();
        let launcher = FakeLauncher::default();
        assert!(e.run_scene(&launcher).is_err(), "no scene");
        let id = e.create_scene("Level").unwrap();
        e.add_entity("Unsaved", None, None).unwrap();
        assert!(e.run_scene(&launcher).unwrap_err().contains("Save"));
        e.save_scene().unwrap();
        e.run_scene(&launcher).unwrap();
        let launched = launcher.launched.borrow();
        assert_eq!(launched[0].0, AppId::Player);
        assert_eq!(launched[0].1, LaunchArgs::asset(p.root(), id));
    }

    #[test]
    fn launch_material_studio_for_the_project() {
        let (_d, e, p) = editor();
        let launcher = FakeLauncher::default();
        e.launch_material_studio(&launcher).unwrap();
        assert_eq!(
            launcher.launched.borrow()[0].1,
            LaunchArgs::project(p.root())
        );
    }

    #[test]
    fn default_scene_opens_and_recovery_is_offered() {
        let (_d, mut e, p) = editor();
        let scene = e.create_scene("Main").unwrap();
        e.set_default_scene(Some(scene)).unwrap();
        e.add_entity("Unsaved", None, None).unwrap();
        e.autosave();
        // Simulate a crash: drop the editor without saving.
        let dirs = e.dirs.clone();
        drop(e);

        let mut e = EditorModel::new(dirs);
        e.open_project(p.root()).unwrap();
        assert_eq!(e.scene().unwrap().id(), scene, "default scene opened");
        let s = e.session.as_ref().unwrap();
        let (recovered, _) = s.scene_recovery.as_ref().expect("recovery offered");
        assert!(recovered.entities.iter().any(|x| x.name == "Unsaved"));
        e.restore_scene_recovery();
        assert!(e.is_scene_dirty());
        e.save_scene().unwrap();
        assert!(
            ops::find_scene(&p, scene)
                .unwrap()
                .1
                .entities
                .iter()
                .any(|x| x.name == "Unsaved")
        );

        // Declining deletes the recovery data.
        let m = e.create_material("Paint").unwrap();
        e.doc_mut().unwrap().current.metallic_factor = 1.0;
        e.autosave();
        e.select(m).unwrap(); // re-open: offered again
        assert!(e.session.as_ref().unwrap().material_recovery.is_some());
        e.discard_material_recovery();
        e.select(m).unwrap();
        assert!(e.session.as_ref().unwrap().material_recovery.is_none());

        e.rename_project("Renamed").unwrap();
        assert_eq!(Project::open(p.root()).unwrap().name(), "Renamed");
    }

    #[test]
    fn rename_and_delete_assets_that_are_open() {
        let (_d, mut e, p) = editor();
        let scene = e.create_scene("Main").unwrap();
        let cube = e.add_primitive(PreviewShape::Cube).unwrap();
        let mat = e.create_material("Paint").unwrap();
        e.assign_material(cube, mat).unwrap();
        assert_eq!(e.references(mat).len(), 1);
        let sun = e.scene().unwrap().current.entities[0].id;
        assert!(
            e.assign_material(sun, mat)
                .unwrap_err()
                .contains("no mesh renderer")
        );

        // Unsaved changes block renaming the open scene.
        assert!(
            e.rename_asset(scene, "Level")
                .unwrap_err()
                .contains("unsaved")
        );
        e.save_scene().unwrap();
        e.rename_asset(scene, "Level").unwrap();
        assert_eq!(
            e.scene().unwrap().current.name,
            "Level",
            "reopened after rename"
        );
        assert!(p.root().join("assets/scenes/Level.scene.toml").is_file());

        e.rename_asset(mat, "Gloss").unwrap();
        assert_eq!(e.doc().unwrap().current.name, "Gloss");
        assert!(!e.doc().unwrap().is_read_only(), "lock taken again");

        e.delete_asset(mat).unwrap();
        assert!(e.doc().is_none());
        assert!(e.session.as_ref().unwrap().selected.is_none());
        let issues = ops::validate_project(&p).unwrap().issues;
        assert!(issues.iter().any(|i| i.code == "scene-missing-material"));
    }
}
