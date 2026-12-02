//! Vulpes Editor user interface: a dockable workspace (egui_dock) with the
//! asset browser, scene hierarchy, inspector, 3D viewport, problems list
//! and log.

mod scene_ui;

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui_wgpu;
use egui::{Align, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui, WidgetText};
use egui_dock::{DockArea, DockState, NodeIndex, Style, TabViewer};
use tracing::Level;
use vulpes_app::hub::{HubRegistry, ProjectAvailability, availability};
use vulpes_app::launch::{LaunchArgs, Launcher};
use vulpes_app::logging::LogBuffer;
use vulpes_core::{AssetId, AssetKind, EntityId, Material, Severity, TextureSlot};
use vulpes_render::PreviewShape;
use vulpes_ui::material_editor::{self, PropertyContext};
use vulpes_ui::project_picker::{KnownProject, project_picker};
use vulpes_ui::scene_view::{AssetPayload, SceneViewport};
use vulpes_ui::viewport::{MaterialViewport, MeshPreview, MeshStats};
use vulpes_ui::widgets::{self, Tone};
use vulpes_ui::{Notifications, palette, spacing};

use crate::model::{EditorModel, Focus, InputEdit, Notice};

/// The workspace panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    Assets,
    Hierarchy,
    Viewport,
    Inspector,
    Problems,
    Log,
    Project,
}

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Assets => "Assets",
            Tab::Hierarchy => "Hierarchy",
            Tab::Viewport => "Viewport",
            Tab::Inspector => "Inspector",
            Tab::Problems => "Problems",
            Tab::Log => "Log",
            Tab::Project => "Project",
        }
    }
}

fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let tree = dock.main_surface_mut();
    let [center, assets] = tree.split_left(NodeIndex::root(), 0.2, vec![Tab::Assets]);
    tree.split_below(assets, 0.5, vec![Tab::Hierarchy]);
    let [center, _inspector] = tree.split_right(center, 0.66, vec![Tab::Inspector]);
    tree.split_below(center, 0.7, vec![Tab::Log, Tab::Problems, Tab::Project]);
    dock
}

/// An action that may discard unsaved changes and therefore needs the
/// user's decision first.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Select(AssetId),
    OpenInStudio,
    OpenScene(AssetId),
    CloseScene,
    RunScene,
    OpenProject(PathBuf),
    CloseProject,
    Quit,
}

impl Pending {
    fn verb(&self) -> &'static str {
        match self {
            Pending::OpenInStudio => "opening it in Material Studio",
            Pending::Select(_) => "selecting another asset",
            Pending::OpenScene(_) => "opening another scene",
            Pending::CloseScene => "closing the scene",
            Pending::RunScene => "running it (the player runs the saved file)",
            Pending::OpenProject(_) | Pending::CloseProject => "closing the project",
            Pending::Quit => "quitting",
        }
    }

    /// Which open documents this action would close: (material, scene).
    fn closes(&self) -> (bool, bool) {
        match self {
            Pending::Select(_) | Pending::OpenInStudio => (true, false),
            Pending::OpenScene(_) | Pending::CloseScene | Pending::RunScene => (false, true),
            Pending::OpenProject(_) | Pending::CloseProject | Pending::Quit => (true, true),
        }
    }
}

/// The document that Save, Undo and Redo act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocTarget {
    Material,
    Scene,
}

impl DocTarget {
    fn label(self) -> &'static str {
        match self {
            DocTarget::Material => "material",
            DocTarget::Scene => "scene",
        }
    }
}

#[derive(Debug)]
enum Modal {
    None,
    Unsaved(Pending),
    NewMaterial {
        name: String,
        error: Option<String>,
    },
    NewScene {
        name: String,
        error: Option<String>,
    },
    RenameAsset {
        id: AssetId,
        name: String,
        error: Option<String>,
    },
    DeleteAsset {
        id: AssetId,
        name: String,
        refs: Vec<vulpes_core::ops::Reference>,
    },
    SaveAs {
        target: DocTarget,
        name: String,
        error: Option<String>,
    },
}

/// Something a panel asked for; applied after the workspace is drawn.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    Request(Pending),
    NewMaterial,
    Validate,
    LaunchStudio,
    ImportTexture(TextureSlot),
    ImportMesh,
    TakeBack,
    ResolveConflict { keep_mine: bool },
    NewScene,
    AddPrimitive(PreviewShape),
    AddEmpty(Option<EntityId>),
    AddLight(vulpes_core::LightKind),
    AddCamera,
    AddMeshEntity(AssetId),
    DeleteEntity(EntityId),
    DuplicateEntity(EntityId),
    AddCollider(EntityId),
    FitCollider(EntityId),
    Reparent(EntityId, Option<EntityId>),
    SelectEntity(Option<EntityId>),
    SetLocalTransform(EntityId, glam::Mat4),
    FocusEnvironment,
    StartRename(AssetId, String),
    StartDelete(AssetId, String),
    AssignMaterial(EntityId, AssetId),
    ResolveSceneConflict { keep_mine: bool },
    Frame,
    RestoreRecovery(DocTarget),
    DiscardRecovery(DocTarget),
    SetDefaultScene(Option<AssetId>),
    RenameProject(String),
    RevealProject,
    EditInput(InputEdit),
}

/// The "Input" part of Project settings: the project's input actions
/// (ADR 0015) with their keys. Keys are added by pressing them.
fn input_section(
    ui: &mut Ui,
    input: &Result<vulpes_core::InputMap, String>,
    capture: &mut Option<String>,
    new_action: &mut String,
    actions: &mut Vec<Action>,
) {
    use vulpes_core::input::{INPUT_FILE_NAME, builtin};

    widgets::section_header(ui, "Input");
    ui.label(
        RichText::new(format!(
            "Actions used by Vulpes Player, saved in {INPUT_FILE_NAME}. Any bound key triggers its action."
        ))
        .small()
        .color(palette::TEXT_MUTED),
    );
    ui.add_space(spacing::SM);
    let map = match input {
        Ok(map) => map,
        Err(e) => {
            *capture = None;
            widgets::callout(
                ui,
                Tone::Error,
                &format!("{INPUT_FILE_NAME} cannot be used"),
                &format!(
                    "{e}\nFix the file, or delete it to use the default controls. Vulpes Player uses the defaults until then."
                ),
            );
            return;
        }
    };
    if capture.as_deref().is_some_and(|c| map.action(c).is_none()) {
        *capture = None;
    }
    egui::Grid::new("input-actions")
        .num_columns(2)
        .spacing([spacing::MD, spacing::SM])
        .min_col_width(110.0)
        .show(ui, |ui| {
            for action in &map.actions {
                let b = builtin(&action.name);
                let label = widgets::property_label(ui, &action.name);
                if let Some(b) = b {
                    label.on_hover_text(b.description);
                }
                ui.horizontal_wrapped(|ui| {
                    for &key in &action.keys {
                        let chip = ui
                            .add(egui::Button::new(
                                RichText::new(format!("{key}  ×")).monospace().small(),
                            ))
                            .on_hover_text("Remove this key");
                        if chip.clicked() {
                            actions.push(Action::EditInput(InputEdit::Unbind(
                                action.name.clone(),
                                key,
                            )));
                        }
                    }
                    if action.keys.is_empty() {
                        ui.label(RichText::new("unbound").small().color(palette::TEXT_FAINT));
                    }
                    if capture.as_deref() == Some(action.name.as_str()) {
                        let field = ui.add(
                            egui::Button::new(
                                RichText::new("Press a key or click here…")
                                    .small()
                                    .color(palette::ACCENT),
                            )
                            .sense(egui::Sense::hover()),
                        );
                        let pressed =
                            ui.input(|i| vulpes_ui::input::captured_key(i, field.hovered()));
                        if let Some(key) = pressed {
                            *capture = None;
                            actions
                                .push(Action::EditInput(InputEdit::Bind(action.name.clone(), key)));
                        } else if ui.small_button("Cancel").clicked() {
                            *capture = None;
                        }
                    } else if ui
                        .small_button("+ Key")
                        .on_hover_text("Bind another key or mouse button")
                        .clicked()
                    {
                        *capture = Some(action.name.clone());
                    }
                    if b.is_none()
                        && ui
                            .small_button("Remove")
                            .on_hover_text("Remove this project action")
                            .clicked()
                    {
                        actions.push(Action::EditInput(InputEdit::Remove(action.name.clone())));
                    }
                });
                ui.end_row();
            }
        });
    for (key, names) in map.conflicts() {
        widgets::status_dot(
            ui,
            format!("{key} triggers several actions: {}", names.join(", ")),
            Tone::Warning,
        );
    }
    ui.add_space(spacing::SM);
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(new_action)
                .hint_text("new_action_name")
                .desired_width(180.0),
        );
        let valid = vulpes_core::input::validate_action_name(new_action).is_ok();
        let add = ui
            .add_enabled(valid, egui::Button::new("Add action"))
            .on_disabled_hover_text("Lowercase letters, digits and '_', starting with a letter");
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if valid && (add.clicked() || enter) {
            actions.push(Action::EditInput(InputEdit::Add(
                new_action.trim().to_string(),
            )));
        }
        if ui
            .button("Reset built-in keys")
            .on_hover_text(
                "Restore the default keys of the built-in actions; project actions are kept",
            )
            .clicked()
        {
            actions.push(Action::EditInput(InputEdit::ResetBuiltins));
        }
    });
}

/// Minimum level shown in the log panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    All,
    Warnings,
    Errors,
}

impl LogFilter {
    fn label(self) -> &'static str {
        match self {
            LogFilter::All => "All messages",
            LogFilter::Warnings => "Warnings and errors",
            LogFilter::Errors => "Errors only",
        }
    }

    fn shows(self, level: Level) -> bool {
        match self {
            LogFilter::All => level <= Level::INFO,
            LogFilter::Warnings => level <= Level::WARN,
            LogFilter::Errors => level == Level::ERROR,
        }
    }
}

const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_Y: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

struct State {
    model: EditorModel,
    launcher: Box<dyn Launcher>,
    logs: LogBuffer,
    viewport: Option<MaterialViewport>,
    modal: Modal,
    notifications: Notifications,
    error: Option<(String, String)>,
    search: String,
    project_path_input: String,
    log_filter: LogFilter,
    allow_close: bool,
    last_poll: Instant,
    title: String,
    actions: Vec<Action>,
    /// Material used to preview meshes when no material is selected.
    preview_material: Material,
    /// The mesh selection already shown in the viewport.
    shown_mesh_selection: Option<AssetId>,
    /// The 3D view of the open scene.
    scene_view: Option<SceneViewport>,
    /// The Viewport shows the open scene (otherwise the selected asset).
    show_scene: bool,
    last_autosave: Instant,
    project_name_input: Option<String>,
    /// The input action waiting for a key press in Project settings.
    input_capture: Option<String>,
    /// Name typed for a new input action.
    new_action_input: String,
}

/// The Vulpes Editor application.
pub struct EditorApp {
    dock: DockState<Tab>,
    state: State,
}

impl EditorApp {
    /// Creates the app and applies the launch arguments.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        model: EditorModel,
        launcher: Box<dyn Launcher>,
        logs: LogBuffer,
        args: LaunchArgs,
        ui_scale: f32,
    ) -> Self {
        vulpes_ui::install(&cc.egui_ctx, ui_scale);
        let viewport = cc.wgpu_render_state.as_ref().map(MaterialViewport::new);
        let scene_view = cc.wgpu_render_state.as_ref().map(SceneViewport::new);
        let mut state = State {
            model,
            launcher,
            logs,
            viewport,
            modal: Modal::None,
            notifications: Notifications::default(),
            error: None,
            search: String::new(),
            project_path_input: String::new(),
            log_filter: LogFilter::All,
            allow_close: false,
            last_poll: Instant::now(),
            title: String::new(),
            actions: Vec::new(),
            preview_material: Material::new("Preview"),
            shown_mesh_selection: None,
            scene_view,
            show_scene: true,
            last_autosave: Instant::now(),
            project_name_input: None,
            input_capture: None,
            new_action_input: String::new(),
        };
        if state.viewport.is_none() {
            tracing::warn!("no wgpu render state: the 3D viewport is unavailable");
        }
        if let Some(project) = &args.project {
            match state.model.open_project(project) {
                Ok(()) => {
                    if let Some(id) = args.asset {
                        state.select(id);
                    }
                }
                Err(e) => state.fail("Could not open the project", e),
            }
        }
        EditorApp {
            dock: default_layout(),
            state,
        }
    }
}

impl State {
    fn fail(&mut self, title: &str, message: impl Into<String>) {
        let message = message.into();
        tracing::warn!("{title}: {message}");
        self.error = Some((title.to_string(), message));
    }

    fn select(&mut self, id: AssetId) {
        match self.model.select(id) {
            Ok(()) => {
                if let Some(v) = &mut self.viewport {
                    v.reload_textures();
                }
            }
            Err(e) => self.fail("Could not open the asset", e),
        }
    }

    /// Runs `pending` now if nothing it would close is unsaved, otherwise
    /// asks first.
    fn request(&mut self, pending: Pending, ctx: &egui::Context) {
        let (material, scene) = pending.closes();
        if (material && self.model.is_dirty()) || (scene && self.model.is_scene_dirty()) {
            self.modal = Modal::Unsaved(pending);
        } else {
            self.run(pending, ctx);
        }
    }

    fn run(&mut self, pending: Pending, ctx: &egui::Context) {
        match pending {
            Pending::Select(id) => self.select(id),
            Pending::OpenInStudio => match self.model.open_in_material_studio(&*self.launcher) {
                Ok(()) => self
                    .notifications
                    .push(Tone::Accent, "Opened in Material Studio"),
                Err(e) => self.fail("Could not open Material Studio", e),
            },
            Pending::OpenScene(id) => match self.model.open_scene(id) {
                Ok(()) => self.show_scene = true,
                Err(e) => self.fail("Could not open the scene", e),
            },
            Pending::CloseScene => self.model.close_scene(),
            Pending::RunScene => match self.model.run_scene(&*self.launcher) {
                Ok(()) => self
                    .notifications
                    .push(Tone::Accent, "Running in Vulpes Player"),
                Err(e) => self.fail("Could not run the scene", e),
            },
            Pending::OpenProject(path) => {
                self.project_name_input = None;
                self.model.close_project();
                if let Err(e) = self.model.open_project(&path) {
                    self.fail("Could not open the project", e);
                }
            }
            Pending::CloseProject => {
                self.project_name_input = None;
                self.model.close_project();
            }
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Discards unsaved changes to the open material.
    fn discard(&mut self) {
        if let Some(doc) = self.model.doc_mut() {
            let saved = doc.saved().clone();
            doc.reload(saved);
        }
    }

    /// Discards unsaved changes to the open scene.
    fn discard_scene(&mut self) {
        if let Some(doc) = self.model.scene_mut() {
            let saved = doc.saved().clone();
            doc.reload(saved);
        }
    }

    /// The document Save/Undo/Redo act on: the scene when an entity is
    /// shown in the Inspector, otherwise the selected material, otherwise
    /// the open scene.
    fn target(&self) -> Option<DocTarget> {
        let s = self.model.session.as_ref()?;
        match (s.focus, s.doc.is_some(), s.scene.is_some()) {
            (Focus::Entity | Focus::Environment, _, true) => Some(DocTarget::Scene),
            (_, true, _) => Some(DocTarget::Material),
            (_, false, true) => Some(DocTarget::Scene),
            _ => None,
        }
    }

    /// (name, dirty, read-only, can undo, can redo) of a document.
    fn doc_state(&self, t: DocTarget) -> Option<(String, bool, bool, bool, bool)> {
        match t {
            DocTarget::Material => self.model.doc().map(|d| {
                (
                    d.current.name.clone(),
                    d.is_dirty(),
                    d.is_read_only(),
                    d.can_undo(),
                    d.can_redo(),
                )
            }),
            DocTarget::Scene => self.model.scene().map(|d| {
                (
                    d.current.name.clone(),
                    d.is_dirty(),
                    d.is_read_only(),
                    d.can_undo(),
                    d.can_redo(),
                )
            }),
        }
    }

    fn undo(&mut self, t: DocTarget) {
        match t {
            DocTarget::Material => {
                if let Some(d) = self.model.doc_mut() {
                    d.undo();
                }
            }
            DocTarget::Scene => {
                if let Some(d) = self.model.scene_mut() {
                    d.undo();
                }
            }
        }
    }

    fn redo(&mut self, t: DocTarget) {
        match t {
            DocTarget::Material => {
                if let Some(d) = self.model.doc_mut() {
                    d.redo();
                }
            }
            DocTarget::Scene => {
                if let Some(d) = self.model.scene_mut() {
                    d.redo();
                }
            }
        }
    }

    fn save(&mut self, t: DocTarget) -> bool {
        let result = match t {
            DocTarget::Material => self.model.save(),
            DocTarget::Scene => self.model.save_scene(),
        };
        match result {
            Ok(()) => {
                self.notifications.push(Tone::Success, "Saved");
                true
            }
            Err(e) => {
                self.fail("Could not save", e);
                false
            }
        }
    }

    fn save_or_explain(&mut self, t: DocTarget) {
        let Some((_, dirty, read_only, _, _)) = self.doc_state(t) else {
            return;
        };
        if read_only {
            self.start_save_as(t);
        } else if dirty {
            self.save(t);
        }
    }

    fn start_save_as(&mut self, target: DocTarget) {
        let name = self
            .doc_state(target)
            .map(|(n, ..)| format!("{n} copy"))
            .unwrap_or_default();
        self.modal = Modal::SaveAs {
            target,
            name,
            error: None,
        };
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Request(p) => self.request(p, ctx),
            Action::NewMaterial => {
                self.modal = Modal::NewMaterial {
                    name: String::new(),
                    error: None,
                }
            }
            Action::Validate => match self.model.validate() {
                Ok((0, 0)) => self.notifications.push(Tone::Success, "No problems found"),
                Ok((errors, warnings)) => self.notifications.push(
                    if errors > 0 {
                        Tone::Error
                    } else {
                        Tone::Warning
                    },
                    format!("{errors} error(s), {warnings} warning(s) — see Problems"),
                ),
                Err(e) => self.fail("Could not validate the project", e),
            },
            Action::LaunchStudio => match self.model.launch_material_studio(&*self.launcher) {
                Ok(()) => self
                    .notifications
                    .push(Tone::Accent, "Material Studio started"),
                Err(e) => self.fail("Could not start Material Studio", e),
            },
            Action::ImportTexture(slot) => {
                let Some(file) = rfd::FileDialog::new()
                    .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
                    .pick_file()
                else {
                    return;
                };
                match self.model.import_texture(&file, slot) {
                    Ok(path) => self
                        .notifications
                        .push(Tone::Success, format!("Imported {path}")),
                    Err(e) => self.fail("Could not import the image", e),
                }
            }
            Action::ImportMesh => {
                let Some(file) = rfd::FileDialog::new()
                    .add_filter("glTF 2.0 (.glb, .gltf)", &["glb", "gltf"])
                    .pick_file()
                else {
                    return;
                };
                if self.model.is_dirty() {
                    self.fail(
                        "Save or discard your changes first",
                        "Importing a mesh selects it, which closes the material you are editing.",
                    );
                    return;
                }
                match self.model.import_mesh(&file) {
                    Ok(_) => self.notifications.push(Tone::Success, "Mesh imported"),
                    Err(e) => self.fail("Could not import the mesh", e),
                }
            }
            Action::TakeBack => match self.model.take_back() {
                Ok(true) => self.notifications.push(Tone::Success, "Editing here"),
                Ok(false) => self.notifications.push(
                    Tone::Warning,
                    "Another tool is still editing this material.",
                ),
                Err(e) => self.fail("Could not take the material back", e),
            },
            Action::ResolveConflict { keep_mine } => self.model.resolve_conflict(keep_mine),
            Action::ResolveSceneConflict { keep_mine } => {
                if let Some(d) = self.model.scene_mut() {
                    d.resolve_conflict(keep_mine);
                }
            }
            Action::NewScene => {
                self.modal = Modal::NewScene {
                    name: String::new(),
                    error: None,
                }
            }
            Action::AddPrimitive(shape) => {
                let r = self.model.add_primitive(shape);
                self.report(r.map(|_| ()), "Could not add the object");
            }
            Action::AddEmpty(parent) => {
                let r = self.model.add_entity("Empty", parent, None);
                self.report(r.map(|_| ()), "Could not add the object");
            }
            Action::AddLight(kind) => {
                let name = format!("{} light", kind.label());
                let r = self.model.add_entity(&name, None, None).map(|id| {
                    if let Some(d) = self.model.scene_mut()
                        && let Some(e) = d.current.entity_mut(id)
                    {
                        let mut light = vulpes_core::Light::default();
                        light.set_kind(kind);
                        if kind != vulpes_core::LightKind::Directional {
                            light = match kind {
                                vulpes_core::LightKind::Spot => vulpes_core::Light::spot(),
                                _ => vulpes_core::Light::point(),
                            };
                        }
                        e.light = Some(light);
                        // Directional and spot lights point down at an angle.
                        e.rotation = match kind {
                            vulpes_core::LightKind::Point => glam::Quat::IDENTITY,
                            _ => glam::Quat::from_euler(glam::EulerRot::YXZ, 0.4, -0.9, 0.0),
                        }
                        .to_array();
                        e.translation = [0.0, 3.0, 0.0];
                        d.commit();
                    }
                });
                self.report(r, "Could not add the light");
            }
            Action::AddCamera => {
                let r = self.model.add_entity("Camera", None, None).map(|id| {
                    if let Some(d) = self.model.scene_mut()
                        && let Some(e) = d.current.entity_mut(id)
                    {
                        e.camera = Some(vulpes_core::Camera::default());
                        e.translation = [0.0, 1.6, 6.0];
                        d.commit();
                    }
                });
                self.report(r, "Could not add the camera");
            }
            Action::AddMeshEntity(mesh) => {
                let name = self
                    .model
                    .session
                    .as_ref()
                    .and_then(|s| s.db.by_id(mesh))
                    .map(|e| e.display_name())
                    .unwrap_or_else(|| "Mesh".to_string());
                let r = self.model.add_entity(&name, None, Some(mesh));
                self.report(r.map(|_| ()), "Could not add the mesh to the scene");
            }
            Action::DeleteEntity(id) => {
                let r = self.model.delete_entity(id);
                self.report(r.map(|_| ()), "Could not delete");
            }
            Action::DuplicateEntity(id) => {
                let r = self.model.duplicate_entity(id);
                self.report(r.map(|_| ()), "Could not duplicate");
            }
            Action::AddCollider(id) => {
                let r = self.model.add_collider(id);
                self.report(r, "Could not add the collider");
            }
            Action::FitCollider(id) => {
                let r = self.model.fit_collider_to_mesh(id);
                self.report(r, "Could not fit the collider");
            }
            Action::Reparent(id, parent) => {
                let r = self.model.reparent_entity(id, parent);
                self.report(r, "Could not move the object");
            }
            Action::SelectEntity(id) => {
                self.model.select_entity(id);
                if id.is_none() {
                    self.model.focus_asset();
                }
            }
            Action::RestoreRecovery(t) => match t {
                DocTarget::Material => self.model.restore_material_recovery(),
                DocTarget::Scene => self.model.restore_scene_recovery(),
            },
            Action::DiscardRecovery(t) => match t {
                DocTarget::Material => self.model.discard_material_recovery(),
                DocTarget::Scene => self.model.discard_scene_recovery(),
            },
            Action::EditInput(edit) => {
                let added = matches!(edit, InputEdit::Add(_));
                let r = self.model.edit_input(edit);
                if added && r.is_ok() {
                    self.new_action_input.clear();
                }
                self.report(r, "Could not change the input actions");
            }
            Action::SetDefaultScene(id) => {
                let r = self.model.set_default_scene(id);
                self.report(r, "Could not change the default scene");
            }
            Action::RenameProject(name) => match self.model.rename_project(&name) {
                Ok(()) => {
                    self.project_name_input = None;
                    self.notifications.push(Tone::Success, "Project renamed");
                }
                Err(e) => self.fail("Could not rename the project", e),
            },
            Action::RevealProject => {
                if let Some(s) = &self.model.session
                    && let Err(e) = vulpes_app::os::reveal_folder(s.project.root())
                {
                    self.fail("Could not open the file manager", e.to_string());
                }
            }
            Action::StartRename(id, name) => {
                self.modal = Modal::RenameAsset {
                    id,
                    name,
                    error: None,
                }
            }
            Action::StartDelete(id, name) => {
                let refs = self.model.references(id);
                self.modal = Modal::DeleteAsset { id, name, refs };
            }
            Action::AssignMaterial(entity, material) => {
                let r = self.model.assign_material(entity, material);
                self.report(r, "Could not assign the material");
            }
            Action::FocusEnvironment => self.model.focus_environment(),
            Action::SetLocalTransform(id, local) => {
                if let Some(d) = self.model.scene_mut()
                    && !d.is_read_only()
                    && let Some(e) = d.current.entity_mut(id)
                {
                    e.set_local_matrix(local);
                }
            }
            Action::Frame => {
                let sel = self.model.session.as_ref().and_then(|s| s.selected_entity);
                if let Some(v) = &mut self.scene_view {
                    v.frame(sel);
                }
            }
        }
    }

    fn report(&mut self, result: Result<(), String>, title: &str) {
        if let Err(e) = result {
            self.fail(title, e);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // A key pressed while binding an input action is not a shortcut.
        if !matches!(self.modal, Modal::None) || self.input_capture.is_some() {
            return;
        }
        let text_focused = ctx.memory(|m| m.focused().is_some());
        if !text_focused && self.show_scene && self.model.scene().is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F)) {
                self.actions.push(Action::Frame);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                self.actions.push(Action::Request(Pending::RunScene));
            }
            if let Some(v) = &mut self.scene_view {
                for (mode, key) in [
                    (vulpes_ui::gizmo::GizmoMode::Move, Key::W),
                    (vulpes_ui::gizmo::GizmoMode::Rotate, Key::E),
                    (vulpes_ui::gizmo::GizmoMode::Scale, Key::R),
                ] {
                    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                        v.gizmo_mode = mode;
                    }
                }
            }
        }
        let Some(t) = self.target() else {
            return;
        };
        // Shift variants first: egui matches Ctrl+S "logically", which would
        // also accept Ctrl+Shift+S.
        let (save_as, save, redo, undo) = ctx.input_mut(|i| {
            let save_as = i.consume_shortcut(&SAVE_AS);
            let save = i.consume_shortcut(&SAVE);
            let redo = !text_focused && (i.consume_shortcut(&REDO) || i.consume_shortcut(&REDO_Y));
            let undo = !text_focused && i.consume_shortcut(&UNDO);
            (save_as, save, redo, undo)
        });
        if save_as {
            self.start_save_as(t);
        } else if save {
            self.save_or_explain(t);
        }
        if undo {
            self.undo(t);
        }
        if redo {
            self.redo(t);
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let dirty = self.model.is_dirty() || self.model.is_scene_dirty();
        let title = match &self.model.session {
            Some(s) => {
                let mut parts = Vec::new();
                if let Some(sc) = &s.scene {
                    parts.push(sc.current.name.clone());
                }
                if let Some(d) = &s.doc {
                    parts.push(d.current.name.clone());
                }
                parts.push(s.project.name().to_string());
                format!(
                    "{}{} — Vulpes Editor",
                    if dirty { "* " } else { "" },
                    parts.join(" — ")
                )
            }
            None => "Vulpes Editor".to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn poll(&mut self) {
        if self.last_autosave.elapsed() > Duration::from_secs(30) {
            self.last_autosave = Instant::now();
            self.model.autosave();
        }
        let force = self.last_poll.elapsed() > Duration::from_secs(2);
        for notice in self.model.poll_changes(force) {
            match notice {
                Notice::Info(m) => {
                    if let Some(v) = &mut self.viewport {
                        v.reload_textures();
                    }
                    if let Some(v) = &mut self.scene_view {
                        v.reload_files();
                    }
                    self.notifications.push(Tone::Accent, m);
                }
                Notice::Warning(m) => self.notifications.push(Tone::Warning, m),
                Notice::Error(m) => self.fail("File problem", m),
            }
        }
        if force {
            self.last_poll = Instant::now();
            if let Some(v) = &mut self.viewport {
                // Images may have been edited externally; only changed files
                // are decoded again.
                v.reload_textures();
            }
            if let Some(v) = &mut self.scene_view {
                v.reload_files();
            }
        }
    }

    fn start_screen(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if let Some((title, message)) = self.error.clone()
            && widgets::banner(ui, Tone::Error, &title, &message)
        {
            self.error = None;
        }
        ui.add_space(spacing::LG);
        widgets::title(ui, "Vulpes Editor");
        ui.label(
            RichText::new("Open a project to browse and edit its assets.")
                .color(palette::TEXT_MUTED),
        );
        ui.add_space(spacing::LG);
        let projects = HubRegistry::load(&self.model.dirs)
            .map(|r| {
                r.projects_by_recent()
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let known: Vec<KnownProject<'_>> = projects
            .iter()
            .map(|p| KnownProject {
                name: &p.name,
                path: &p.path,
                available: matches!(availability(p), ProjectAvailability::Available(_)),
            })
            .collect();
        if let Some(path) = project_picker(ui, &mut self.project_path_input, &known) {
            self.run(Pending::OpenProject(path), ctx);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let Some(session) = &self.model.session else {
            return;
        };
        let project = session.project.name().to_string();
        let target = self.target();
        let state = target.and_then(|t| self.doc_state(t).map(|st| (t, st)));
        let material_read_only = self.model.doc().is_some_and(|d| d.is_read_only());
        ui.horizontal(|ui| {
            ui.label(RichText::new(project).strong().size(15.0));
            let Some((t, (name, dirty, read_only, can_undo, can_redo))) = state else {
                return;
            };
            ui.label(RichText::new("/").color(palette::TEXT_FAINT));
            ui.label(RichText::new(t.label()).small().color(palette::TEXT_MUTED));
            ui.label(RichText::new(&name).size(15.0));
            if dirty {
                widgets::badge(ui, "unsaved changes", Tone::Warning);
            }
            if read_only {
                widgets::badge(ui, "read-only", Tone::Error);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if t == DocTarget::Material {
                    let open = ui
                        .add_enabled_ui(!material_read_only, |ui| {
                            widgets::primary_button(ui, "Open in Material Studio")
                        })
                        .inner
                        .on_hover_text("Edit this material in Material Studio")
                        .on_disabled_hover_text("Another tool is already editing this material.");
                    if open.clicked() {
                        self.actions.push(Action::Request(Pending::OpenInStudio));
                    }
                    ui.separator();
                }
                if ui
                    .button("Save As…")
                    .on_hover_text(format!("Ctrl+Shift+S — save as a new {}", t.label()))
                    .clicked()
                {
                    self.start_save_as(t);
                }
                if ui
                    .add_enabled(dirty && !read_only, egui::Button::new("Save"))
                    .on_hover_text(format!("Ctrl+S — save the {} \"{name}\"", t.label()))
                    .on_disabled_hover_text(if read_only {
                        "Read-only: another tool is editing this file."
                    } else {
                        "No unsaved changes"
                    })
                    .clicked()
                {
                    self.save(t);
                }
                ui.separator();
                if ui
                    .add_enabled(can_redo, egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Shift+Z")
                    .clicked()
                {
                    self.redo(t);
                }
                if ui
                    .add_enabled(can_undo, egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.undo(t);
                }
            });
        });
    }

    fn assets_tab(&mut self, ui: &mut Ui) {
        let Some(session) = &self.model.session else {
            return;
        };
        ui.label(
            RichText::new(session.project.root().display().to_string())
                .monospace()
                .small()
                .color(palette::TEXT_FAINT),
        );
        ui.add_space(spacing::XS);
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, "New scene…").clicked() {
                self.actions.push(Action::NewScene);
            }
            if ui.button("New material…").clicked() {
                self.actions.push(Action::NewMaterial);
            }
            if ui
                .button("Import mesh…")
                .on_hover_text("Import a glTF 2.0 file (.glb or .gltf)")
                .clicked()
            {
                self.actions.push(Action::ImportMesh);
            }
            if ui
                .button("Validate")
                .on_hover_text("Check every asset and texture reference")
                .clicked()
            {
                self.actions.push(Action::Validate);
            }
            if ui
                .button("Material Studio")
                .on_hover_text("Start Material Studio on this project")
                .clicked()
            {
                self.actions.push(Action::LaunchStudio);
            }
            if ui.button("Close project").clicked() {
                self.actions.push(Action::Request(Pending::CloseProject));
            }
        });
        ui.add_space(spacing::SM);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Filter assets")
                .desired_width(f32::INFINITY),
        );
        let Some(session) = &self.model.session else {
            return;
        };
        let selected = session.selected;
        let open_scene = session.scene.as_ref().map(|d| d.id());
        let scene_editable = session.scene.as_ref().is_some_and(|d| !d.is_read_only());
        let needle = self.search.to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (kind, title, empty) in [
                (
                    AssetKind::Scene,
                    "Scenes",
                    "No scenes yet. Create one with \"New scene…\".",
                ),
                (
                    AssetKind::Material,
                    "Materials",
                    "No materials yet. Create one with \"New material…\".",
                ),
                (
                    AssetKind::Mesh,
                    "Meshes",
                    "No meshes yet. Import a .glb or .gltf file with \"Import mesh…\".",
                ),
            ] {
                widgets::section_header(ui, title);
                let mut total = 0;
                let mut shown = 0;
                for entry in session.db.entries().filter(|e| e.kind == kind) {
                    total += 1;
                    let name = entry.display_name();
                    if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    shown += 1;
                    let Some(id) = entry.id() else {
                        widgets::status_dot(
                            ui,
                            RichText::new(format!("{name} (cannot be read)")).color(palette::ERROR),
                            Tone::Error,
                        )
                        .on_hover_text(entry.content.as_ref().err().cloned().unwrap_or_default());
                        continue;
                    };
                    let is_material = kind == AssetKind::Material;
                    let is_scene = kind == AssetKind::Scene;
                    let highlighted = if is_scene {
                        open_scene == Some(id)
                    } else {
                        selected == Some(id)
                    };
                    let hover = match kind {
                        AssetKind::Scene => format!("{}\nClick to open in the Viewport", entry.path),
                        AssetKind::Material => format!(
                            "{}\nDouble-click to open in Material Studio · drag onto an object to assign",
                            entry.path
                        ),
                        AssetKind::Mesh => format!("{}\nDrag into the scene to add it", entry.path),
                    };
                    let r = ui
                        .add(
                            egui::Button::selectable(highlighted, "")
                                .left_text(name.clone())
                                .min_size(egui::vec2(ui.available_width(), 26.0))
                                .sense(if is_scene {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::click_and_drag()
                                }),
                        )
                        .on_hover_text(hover);
                    if !is_scene {
                        r.dnd_set_drag_payload(AssetPayload { id, kind });
                    }
                    if is_scene {
                        if r.clicked() && !highlighted {
                            self.actions.push(Action::Request(Pending::OpenScene(id)));
                        }
                    } else if is_material && r.double_clicked() {
                        if selected != Some(id) {
                            self.actions.push(Action::Request(Pending::Select(id)));
                        }
                        self.actions.push(Action::Request(Pending::OpenInStudio));
                    } else if r.clicked() && selected != Some(id) {
                        self.actions.push(Action::Request(Pending::Select(id)));
                    }
                    r.context_menu(|ui| {
                        if is_material && ui.button("Open in Material Studio").clicked() {
                            if selected != Some(id) {
                                self.actions.push(Action::Request(Pending::Select(id)));
                            }
                            self.actions.push(Action::Request(Pending::OpenInStudio));
                            ui.close();
                        }
                        if kind == AssetKind::Mesh
                            && scene_editable
                            && ui.button("Add to scene").clicked()
                        {
                            self.actions.push(Action::AddMeshEntity(id));
                            ui.close();
                        }
                        if ui.button("Rename…").clicked() {
                            self.actions.push(Action::StartRename(id, name.clone()));
                            ui.close();
                        }
                        if ui.button("Delete…").clicked() {
                            self.actions.push(Action::StartDelete(id, name.clone()));
                            ui.close();
                        }
                    });
                }
                if shown == 0 {
                    ui.label(
                        RichText::new(if total == 0 {
                            empty
                        } else {
                            "Nothing matches the filter."
                        })
                        .color(palette::TEXT_MUTED),
                    );
                }
                ui.add_space(spacing::SM);
            }
        });
    }

    fn viewport_tab(&mut self, ui: &mut Ui, render_state: Option<&egui_wgpu::RenderState>) {
        if let Some(scene) = self.model.scene() {
            let name = scene.current.name.clone();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.show_scene, true, format!("Scene: {name}"));
                ui.selectable_value(&mut self.show_scene, false, "Asset preview");
            });
            if self.show_scene {
                self.scene_view_tab(ui, render_state);
                return;
            }
        }
        self.asset_preview_tab(ui, render_state);
    }

    fn asset_preview_tab(&mut self, ui: &mut Ui, render_state: Option<&egui_wgpu::RenderState>) {
        let Some(session) = &self.model.session else {
            return;
        };
        let selected_mesh = session
            .selected
            .and_then(|id| session.db.mesh(id))
            .and_then(|e| MeshPreview::from_entry(session.project.root(), e));
        let material = match (&session.doc, &selected_mesh) {
            (Some(doc), _) => &doc.current,
            (None, Some(_)) => &self.preview_material,
            (None, None) => {
                widgets::empty_state(
                    ui,
                    "Nothing to preview",
                    "Select a material or a mesh in Assets.",
                    None,
                );
                return;
            }
        };
        let (Some(viewport), Some(rs)) = (&mut self.viewport, render_state) else {
            widgets::empty_state(
                ui,
                "3D preview unavailable",
                "The GPU renderer could not be started; see the Log panel.",
                None,
            );
            return;
        };
        // Selecting a mesh shows it (once per selection, so the user can
        // still switch to a built-in shape).
        if let Some(mesh) = selected_mesh
            && self.shown_mesh_selection != Some(mesh.id)
        {
            self.shown_mesh_selection = Some(mesh.id);
            viewport.mesh = Some(mesh);
        }
        if session.doc.is_some() {
            self.shown_mesh_selection = None;
        }
        let meshes = MeshPreview::list(&session.db);
        ui.horizontal(|ui| {
            viewport.subject_picker(ui, &meshes);
            ui.separator();
            if ui.button("Reset view").clicked() {
                viewport.camera = Default::default();
            }
            ui.label(
                RichText::new("Drag to orbit · scroll to zoom")
                    .small()
                    .color(palette::TEXT_FAINT),
            );
        });
        ui.add_space(spacing::XS);
        viewport.show(ui, rs, session.project.root(), material);
    }

    fn inspector_tab(&mut self, ui: &mut Ui) {
        let texture_errors = self
            .viewport
            .as_ref()
            .map(|v| v.texture_errors().to_vec())
            .unwrap_or_default();
        if self
            .model
            .session
            .as_ref()
            .is_some_and(|s| s.focus == Focus::Environment && s.scene.is_some())
        {
            self.environment_inspector(ui);
            return;
        }
        if self.model.session.as_ref().is_some_and(|s| {
            s.focus == Focus::Entity
                && s.selected_entity.is_some()
                && s.scene.as_ref().is_some_and(|d| {
                    s.selected_entity
                        .is_some_and(|id| d.current.entity(id).is_some())
                })
        }) {
            self.entity_inspector(ui);
            return;
        }
        let Some(session) = &mut self.model.session else {
            return;
        };
        if let Some(entry) = session.selected.and_then(|id| session.db.mesh(id)) {
            let stats = self
                .viewport
                .as_ref()
                .filter(|v| v.mesh.as_ref().map(|m| m.id) == entry.id())
                .and_then(|v| v.mesh_stats())
                .map(|r| r.cloned().map_err(str::to_string));
            mesh_inspector(ui, entry, stats);
            return;
        }
        let handed_off = session.is_handed_off();
        let holder = session.lock_holder.clone();
        let images = session.images.clone();
        let recovery = session.material_recovery.as_ref().map(|(_, t)| *t);
        if let Some(when) = recovery {
            if recovery_offer(ui, "material", when) {
                self.actions
                    .push(Action::RestoreRecovery(DocTarget::Material));
            } else if ui.small_button("Discard them").clicked() {
                self.actions
                    .push(Action::DiscardRecovery(DocTarget::Material));
            }
        }
        let Some(doc) = &mut session.doc else {
            widgets::empty_state(
                ui,
                "Nothing selected",
                "Select a material in Assets to edit its properties.",
                None,
            );
            return;
        };
        let read_only = doc.is_read_only();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if read_only {
                if handed_off || holder.is_some() {
                    let message = match &holder {
                        Some(info) => format!(
                            "Being edited in {} (process {}). Changes saved there appear here \
                             automatically; editing returns here when it closes the material.",
                            info.application, info.pid
                        ),
                        None => "Opened in Material Studio. Changes saved there appear here \
                                 automatically; editing returns here when it closes the material."
                            .to_string(),
                    };
                    widgets::callout(ui, Tone::Accent, "Read-only", &message);
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Read-only: nobody else is editing it now.")
                                .color(palette::TEXT_MUTED),
                        );
                        if ui.button("Edit here").clicked() {
                            self.actions.push(Action::TakeBack);
                        }
                    });
                }
            }
            if doc.is_file_missing() {
                widgets::callout(
                    ui,
                    Tone::Warning,
                    "The material file is missing",
                    "It was moved or deleted outside the Editor. Save writes it again at its previous location.",
                );
            }
            if let Some(e) = doc.unreadable() {
                widgets::callout(ui, Tone::Error, "The material file cannot be read", e);
            }
            if doc.conflict().is_some() {
                egui::Frame::new()
                    .fill(palette::ORANGE.gamma_multiply(0.12))
                    .stroke(egui::Stroke::new(1.0, palette::ORANGE))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .corner_radius(4)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("Changed on disk by another program")
                                .color(palette::ORANGE)
                                .strong(),
                        );
                        ui.label("You also have unsaved changes. Choose which version to keep.");
                        ui.horizontal(|ui| {
                            if ui.button("Keep my changes").clicked() {
                                self.actions
                                    .push(Action::ResolveConflict { keep_mine: true });
                            }
                            if ui.button("Load the version on disk").clicked() {
                                self.actions
                                    .push(Action::ResolveConflict { keep_mine: false });
                            }
                        });
                    });
            }
            ui.add_space(spacing::XS);
            let cx = PropertyContext {
                images: &images,
                read_only,
                texture_errors: &texture_errors,
            };
            if let Some(slot) =
                material_editor::material_properties(ui, &mut doc.current, &cx).import_into
            {
                self.actions.push(Action::ImportTexture(slot));
            }
            let issues: Vec<_> = doc
                .issues()
                .into_iter()
                .filter(|i| i.code != "texture-invalid")
                .collect();
            if !issues.is_empty() {
                widgets::section_header(ui, "Problems");
                for issue in issues {
                    ui.add(
                        egui::Label::new(RichText::new(&issue.message).color(palette::ORANGE))
                            .wrap(),
                    );
                }
            }
        });
        if material_editor::interaction_finished(ui.ctx()) {
            doc.commit();
        }
    }

    fn problems_tab(&mut self, ui: &mut Ui) {
        let Some(session) = &self.model.session else {
            return;
        };
        ui.horizontal(|ui| {
            if ui.button("Validate project").clicked() {
                self.actions.push(Action::Validate);
            }
        });
        let Some(report) = &session.report else {
            ui.label(
                RichText::new("Run \"Validate project\" to check every asset and texture.")
                    .color(palette::TEXT_MUTED),
            );
            return;
        };
        if report.is_empty() {
            widgets::status_dot(ui, "No problems found.", Tone::Success);
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for issue in report {
                let tone = match issue.severity {
                    Severity::Error => Tone::Error,
                    Severity::Warning => Tone::Warning,
                };
                ui.horizontal(|ui| {
                    let r = widgets::status_dot(ui, issue.message.as_str(), tone);
                    if let Some(file) = &issue.file {
                        ui.label(
                            RichText::new(file)
                                .monospace()
                                .small()
                                .color(palette::TEXT_FAINT),
                        );
                    }
                    if let Some(id) = issue.asset
                        && let Some(entry) = session.db.by_id(id)
                    {
                        if entry.kind == AssetKind::Scene {
                            let open = session.scene.as_ref().is_some_and(|d| d.id() == id);
                            if !open && ui.small_button("Open").clicked() {
                                self.actions.push(Action::Request(Pending::OpenScene(id)));
                            }
                        } else if session.selected != Some(id)
                            && ui.small_button("Select").clicked()
                        {
                            self.actions.push(Action::Request(Pending::Select(id)));
                        }
                    }
                    r
                });
            }
        });
    }

    fn project_tab(&mut self, ui: &mut Ui) {
        let scenes = self.model.assets_of(AssetKind::Scene);
        let Some(session) = &self.model.session else {
            return;
        };
        let project = &session.project;
        let name_input = self
            .project_name_input
            .get_or_insert_with(|| project.name().to_string());
        let mut actions = Vec::new();
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("project-settings")
                .num_columns(2)
                .spacing([spacing::MD, spacing::SM])
                .min_col_width(110.0)
                .show(ui, |ui| {
                    widgets::property_label(ui, "Name");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(name_input).desired_width(220.0));
                        let changed = name_input.trim() != project.name();
                        if ui
                            .add_enabled(changed, egui::Button::new("Rename"))
                            .clicked()
                        {
                            actions.push(Action::RenameProject(name_input.clone()));
                        }
                    });
                    ui.end_row();
                    widgets::property_label(ui, "Default scene");
                    let current = project.manifest().default_scene;
                    let shown = match current {
                        Some(id) => scenes
                            .iter()
                            .find(|(s, _)| *s == id)
                            .map(|(_, n)| n.clone())
                            .unwrap_or_else(|| "(missing)".to_string()),
                        None => "None".to_string(),
                    };
                    egui::ComboBox::from_id_salt("default-scene")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current.is_none(), "None").clicked() {
                                actions.push(Action::SetDefaultScene(None));
                            }
                            for (id, n) in &scenes {
                                if ui.selectable_label(current == Some(*id), n).clicked() {
                                    actions.push(Action::SetDefaultScene(Some(*id)));
                                }
                            }
                        })
                        .response
                        .on_hover_text("Opened automatically when the project opens in the Editor");
                    ui.end_row();
                    widgets::property_label(ui, "Folder");
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(project.root().display().to_string())
                                .monospace()
                                .small(),
                        );
                        if ui.small_button("Show").clicked() {
                            actions.push(Action::RevealProject);
                        }
                    });
                    ui.end_row();
                    widgets::property_label(ui, "Id");
                    ui.label(RichText::new(project.id().to_string()).monospace().small());
                    ui.end_row();
                    widgets::property_label(ui, "Format");
                    ui.label(format!("v{} (unstable)", project.manifest().format_version));
                    ui.end_row();
                    widgets::property_label(ui, "Assets");
                    ui.label(session.db.len().to_string());
                    ui.end_row();
                });
            ui.add_space(spacing::LG);
            input_section(
                ui,
                &session.input,
                &mut self.input_capture,
                &mut self.new_action_input,
                &mut actions,
            );
        });
        self.actions.extend(actions);
    }

    fn log_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("log-filter")
                .selected_text(self.log_filter.label())
                .show_ui(ui, |ui| {
                    for f in [LogFilter::All, LogFilter::Warnings, LogFilter::Errors] {
                        ui.selectable_value(&mut self.log_filter, f, f.label());
                    }
                });
            if ui.button("Clear").clicked() {
                self.logs.clear();
            }
            ui.label(
                RichText::new("Times are UTC")
                    .small()
                    .color(palette::TEXT_FAINT),
            );
        });
        let records: Vec<_> = self
            .logs
            .snapshot()
            .into_iter()
            .filter(|r| self.log_filter.shows(r.level))
            .collect();
        if records.is_empty() {
            ui.label(RichText::new("No messages.").color(palette::TEXT_MUTED));
            return;
        }
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for r in records {
                    let color = match r.level {
                        Level::ERROR => palette::ERROR,
                        Level::WARN => palette::ORANGE,
                        _ => palette::TEXT_MUTED,
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(clock(r.time))
                                .monospace()
                                .small()
                                .color(palette::TEXT_FAINT),
                        );
                        ui.label(
                            RichText::new(format!("{:<5}", r.level))
                                .monospace()
                                .small()
                                .color(color),
                        );
                        ui.add(
                            egui::Label::new(RichText::new(r.message).monospace().small()).wrap(),
                        );
                    });
                }
            });
    }

    fn modals(&mut self, ctx: &egui::Context) {
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        self.modal = match modal {
            Modal::None => Modal::None,
            Modal::Unsaved(pending) => self.unsaved_modal(ctx, pending),
            Modal::NewMaterial { mut name, error } => {
                let (submit, cancel, closed) = name_modal(
                    ctx,
                    "new-material",
                    "New material",
                    &mut name,
                    error.as_deref(),
                    "Saved in assets/materials/",
                    "Create",
                );
                if submit {
                    if self.model.is_dirty() {
                        Modal::NewMaterial {
                            name,
                            error: Some(
                                "Save or discard the changes to the selected material first."
                                    .into(),
                            ),
                        }
                    } else {
                        match self.model.create_material(&name) {
                            Ok(_) => {
                                self.notifications.push(Tone::Success, "Material created");
                                Modal::None
                            }
                            Err(e) => Modal::NewMaterial {
                                name,
                                error: Some(e),
                            },
                        }
                    }
                } else if cancel || closed {
                    Modal::None
                } else {
                    Modal::NewMaterial { name, error }
                }
            }
            Modal::NewScene { mut name, error } => {
                let (submit, cancel, closed) = name_modal(
                    ctx,
                    "new-scene",
                    "New scene",
                    &mut name,
                    error.as_deref(),
                    "Saved in assets/scenes/ with a sun light.",
                    "Create",
                );
                if submit {
                    if self.model.is_scene_dirty() {
                        Modal::NewScene {
                            name,
                            error: Some(
                                "Save or discard the changes to the open scene first.".into(),
                            ),
                        }
                    } else {
                        match self.model.create_scene(&name) {
                            Ok(_) => {
                                self.show_scene = true;
                                self.notifications.push(Tone::Success, "Scene created");
                                Modal::None
                            }
                            Err(e) => Modal::NewScene {
                                name,
                                error: Some(e),
                            },
                        }
                    }
                } else if cancel || closed {
                    Modal::None
                } else {
                    Modal::NewScene { name, error }
                }
            }
            Modal::RenameAsset {
                id,
                mut name,
                error,
            } => {
                let (submit, cancel, closed) = name_modal(
                    ctx,
                    "rename-asset",
                    "Rename asset",
                    &mut name,
                    error.as_deref(),
                    "The file is renamed too. Its id stays the same, so scenes keep using it.",
                    "Rename",
                );
                if submit {
                    match self.model.rename_asset(id, &name) {
                        Ok(()) => {
                            self.notifications.push(Tone::Success, "Renamed");
                            Modal::None
                        }
                        Err(e) => Modal::RenameAsset {
                            id,
                            name,
                            error: Some(e),
                        },
                    }
                } else if cancel || closed {
                    Modal::None
                } else {
                    Modal::RenameAsset { id, name, error }
                }
            }
            Modal::DeleteAsset { id, name, refs } => {
                let mut choice = None;
                let r = egui::Modal::new(egui::Id::new("delete-asset")).show(ctx, |ui| {
                    ui.set_max_width(460.0);
                    widgets::title(ui, &format!("Delete \"{name}\"?"));
                    ui.add(
                        egui::Label::new(
                            "It is moved to the project's .vulpes/trash/ folder, from where it can be restored by hand.",
                        )
                        .wrap(),
                    );
                    if !refs.is_empty() {
                        ui.add_space(spacing::SM);
                        ui.label(
                            RichText::new(format!(
                                "{} object(s) use it and will show it as missing:",
                                refs.len()
                            ))
                            .color(palette::ORANGE),
                        );
                        for r in refs.iter().take(8) {
                            ui.label(
                                RichText::new(format!("• {} — {} ({})", r.scene_name, r.entity, r.role))
                                    .small(),
                            );
                        }
                        if refs.len() > 8 {
                            ui.label(RichText::new(format!("… and {} more", refs.len() - 8)).small());
                        }
                    }
                    ui.add_space(spacing::MD);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::danger_button(ui, "Delete").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(false);
                        }
                    });
                });
                match choice {
                    Some(true) => {
                        match self.model.delete_asset(id) {
                            Ok(()) => self
                                .notifications
                                .push(Tone::Success, "Moved to the project trash"),
                            Err(e) => self.fail("Could not delete", e),
                        }
                        Modal::None
                    }
                    Some(false) => Modal::None,
                    None if r.should_close() => Modal::None,
                    None => Modal::DeleteAsset { id, name, refs },
                }
            }
            Modal::SaveAs {
                target,
                mut name,
                error,
            } => {
                let (submit, cancel, closed) = name_modal(
                    ctx,
                    "save-as",
                    &format!("Save as new {}", target.label()),
                    &mut name,
                    error.as_deref(),
                    "Creates a new asset with its own id.",
                    "Save",
                );
                if submit {
                    let result = match target {
                        DocTarget::Material => self.model.save_as(&name),
                        DocTarget::Scene => self.model.save_scene_as(&name),
                    };
                    match result {
                        Ok(()) => {
                            self.notifications
                                .push(Tone::Success, format!("Saved as a new {}", target.label()));
                            Modal::None
                        }
                        Err(e) => Modal::SaveAs {
                            target,
                            name,
                            error: Some(e),
                        },
                    }
                } else if cancel || closed {
                    Modal::None
                } else {
                    Modal::SaveAs {
                        target,
                        name,
                        error,
                    }
                }
            }
        };
    }

    fn unsaved_modal(&mut self, ctx: &egui::Context, pending: Pending) -> Modal {
        let (closes_material, closes_scene) = pending.closes();
        let mut targets = Vec::new();
        if closes_scene && self.model.is_scene_dirty() {
            targets.push(DocTarget::Scene);
        }
        if closes_material && self.model.is_dirty() {
            targets.push(DocTarget::Material);
        }
        let names: Vec<String> = targets
            .iter()
            .filter_map(|t| {
                self.doc_state(*t)
                    .map(|(n, ..)| format!("the {} \"{n}\"", t.label()))
            })
            .collect();
        let read_only = targets
            .iter()
            .any(|t| self.doc_state(*t).is_some_and(|st| st.2));
        let mut choice = None;
        let verb = pending.verb();
        let r = egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            widgets::title(ui, "Save changes?");
            ui.add(
                egui::Label::new(format!(
                    "{} {} unsaved changes. Save before {verb}?",
                    capitalize(&names.join(" and ")),
                    if names.len() > 1 { "have" } else { "has" }
                ))
                .wrap(),
            );
            ui.add_space(spacing::MD);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !read_only && widgets::primary_button(ui, "Save").clicked() {
                    choice = Some("save");
                }
                if widgets::danger_button(ui, "Discard changes").clicked() {
                    choice = Some("discard");
                }
                if ui.button("Cancel").clicked() {
                    choice = Some("cancel");
                }
            });
        });
        match choice {
            Some("save") => {
                if targets.iter().all(|t| self.save(*t)) {
                    self.run(pending, ctx);
                }
                Modal::None
            }
            Some("discard") => {
                for t in targets {
                    match t {
                        DocTarget::Material => self.discard(),
                        DocTarget::Scene => self.discard_scene(),
                    }
                }
                self.run(pending, ctx);
                Modal::None
            }
            Some(_) => Modal::None,
            None if r.should_close() => Modal::None,
            None => Modal::Unsaved(pending),
        }
    }
}

/// "Restore unsaved changes?" offer. Returns `true` when Restore was
/// clicked; the caller draws the Discard button next.
fn recovery_offer(ui: &mut Ui, what: &str, when: SystemTime) -> bool {
    widgets::callout(
        ui,
        Tone::Warning,
        "Unsaved changes were recovered",
        &format!(
            "Changes to this {what} from {} were never saved (a Vulpes tool closed unexpectedly).",
            ago(when)
        ),
    );
    ui.horizontal(|ui| widgets::primary_button(ui, "Restore them").clicked())
        .inner
}

/// "3 minutes ago"-style text.
fn ago(when: SystemTime) -> String {
    let secs = SystemTime::now()
        .duration_since(when)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    match secs {
        0..60 => "less than a minute ago".to_string(),
        60..3600 => format!("{} minute(s) ago", secs / 60),
        3600..86_400 => format!("{} hour(s) ago", secs / 3600),
        _ => format!("{} day(s) ago", secs / 86_400),
    }
}

/// Read-only information about a mesh asset.
fn mesh_inspector(
    ui: &mut Ui,
    entry: &vulpes_core::AssetEntry,
    stats: Option<Result<MeshStats, String>>,
) {
    let Some(mesh) = entry.mesh() else {
        return;
    };
    widgets::section_header(ui, "Mesh");
    egui::Grid::new("mesh-info")
        .num_columns(2)
        .spacing([spacing::MD, spacing::SM])
        .show(ui, |ui| {
            widgets::property_label(ui, "Name");
            ui.label(&mesh.name);
            ui.end_row();
            widgets::property_label(ui, "Asset file");
            ui.label(RichText::new(entry.path.as_str()).monospace().small());
            ui.end_row();
            widgets::property_label(ui, "Source");
            ui.label(RichText::new(&mesh.source).monospace().small());
            ui.end_row();
            widgets::property_label(ui, "Id");
            ui.label(RichText::new(mesh.id.to_string()).monospace().small())
                .on_hover_text("Scenes refer to this mesh by its id");
            ui.end_row();
            if let Some(Ok(st)) = &stats {
                widgets::property_label(ui, "Vertices");
                ui.label(st.vertices.to_string());
                ui.end_row();
                widgets::property_label(ui, "Triangles");
                ui.label(st.triangles.to_string());
                ui.end_row();
                let (min, max) = st.bounds;
                widgets::property_label(ui, "Size");
                ui.label(format!(
                    "{:.3} × {:.3} × {:.3}",
                    max[0] - min[0],
                    max[1] - min[1],
                    max[2] - min[2]
                ))
                .on_hover_text("Bounding box in the file's units (glTF: metres)");
                ui.end_row();
            }
        });
    match &stats {
        Some(Ok(st)) => {
            for note in &st.notes {
                ui.add(egui::Label::new(RichText::new(note).color(palette::ORANGE)).wrap());
            }
        }
        Some(Err(e)) => {
            widgets::callout(ui, Tone::Error, "The mesh cannot be loaded", e);
        }
        None => {}
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A dialog asking for an asset name. Returns (submit, cancel, closed).
fn name_modal(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    name: &mut String,
    error: Option<&str>,
    hint: &str,
    confirm: &str,
) -> (bool, bool, bool) {
    let mut submit = false;
    let mut cancel = false;
    let r = egui::Modal::new(egui::Id::new(id)).show(ctx, |ui| {
        ui.set_width(380.0);
        widgets::title(ui, title);
        let resp = ui.add(
            egui::TextEdit::singleline(name)
                .hint_text("Material name")
                .desired_width(f32::INFINITY),
        );
        if name.is_empty() && !resp.has_focus() {
            resp.request_focus();
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submit = true;
        }
        if let Some(e) = error {
            ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
        }
        ui.label(RichText::new(hint).small().color(palette::TEXT_FAINT));
        ui.add_space(spacing::MD);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::primary_button(ui, confirm).clicked() {
                submit = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    (submit, cancel, r.should_close())
}

/// `HH:MM:SS` (UTC) of a log record.
fn clock(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        % 86_400;
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

struct Viewer<'a> {
    state: &'a mut State,
    render_state: Option<&'a egui_wgpu::RenderState>,
}

impl TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(("vulpes-editor-tab", *tab))
    }

    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Tab) {
        match tab {
            Tab::Assets => self.state.assets_tab(ui),
            Tab::Hierarchy => self.state.hierarchy_tab(ui),
            Tab::Project => self.state.project_tab(ui),
            Tab::Viewport => self.state.viewport_tab(ui, self.render_state),
            Tab::Inspector => self.state.inspector_tab(ui),
            Tab::Problems => self.state.problems_tab(ui),
            Tab::Log => self.state.log_tab(ui),
        }
    }

    fn is_closeable(&self, _tab: &Tab) -> bool {
        // There is no menu to reopen panels yet, so they cannot be closed.
        false
    }

    fn allowed_in_windows(&self, _tab: &mut Tab) -> bool {
        false
    }

    fn scroll_bars(&self, tab: &Tab) -> [bool; 2] {
        // Panels with their own scroll areas (or a viewport) manage scrolling.
        match tab {
            Tab::Viewport
            | Tab::Log
            | Tab::Assets
            | Tab::Hierarchy
            | Tab::Inspector
            | Tab::Project
            | Tab::Problems => [false, false],
        }
    }
}

impl eframe::App for EditorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        vulpes_ui::shell::clear_color()
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let s = &mut self.state;

        // Unsaved changes must never be lost silently on close.
        if ctx.input(|i| i.viewport().close_requested())
            && !s.allow_close
            && (s.model.is_dirty() || s.model.is_scene_dirty())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            s.modal = Modal::Unsaved(Pending::Quit);
        }

        s.poll();
        ctx.request_repaint_after(Duration::from_secs(1));
        s.handle_shortcuts(&ctx);
        s.update_title(&ctx);

        if s.model.session.is_none() {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_PANEL)
                        .inner_margin(egui::Margin::same(spacing::XL as i8)),
                )
                .show(ui, |ui| s.start_screen(ui, &ctx));
        } else {
            egui::Panel::top("editor-toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_APP)
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ui, |ui| s.toolbar(ui));
            if let Some((title, message)) = s.error.clone() {
                egui::Panel::top("editor-error")
                    .frame(
                        egui::Frame::new()
                            .fill(palette::BG_APP)
                            .inner_margin(egui::Margin::symmetric(12, 4)),
                    )
                    .show(ui, |ui| {
                        if widgets::banner(ui, Tone::Error, &title, &message) {
                            s.error = None;
                        }
                    });
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(palette::BG_APP))
                .show(ui, |ui| {
                    let mut style = Style::from_egui(ui.style().as_ref());
                    style.main_surface_border_stroke = egui::Stroke::NONE;
                    DockArea::new(&mut self.dock)
                        .style(style)
                        .show_close_buttons(false)
                        .show_leaf_close_all_buttons(false)
                        .show_leaf_collapse_buttons(false)
                        .show_inside(
                            ui,
                            &mut Viewer {
                                state: s,
                                render_state: frame.wgpu_render_state(),
                            },
                        );
                });
        }

        for action in std::mem::take(&mut s.actions) {
            s.apply(action, &ctx);
        }
        // Scene edits made by dragging (gizmo) become one undo step when the
        // pointer is released.
        if material_editor::interaction_finished(&ctx)
            && let Some(d) = s.model.scene_mut()
        {
            d.commit();
        }
        s.modals(&ctx);
        s.notifications.show(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use vulpes_app::AppDirs;
    use vulpes_app::launch::{AppId, LaunchError};
    use vulpes_core::{Project, ProjectPath, ops};

    struct NoLaunch;

    impl Launcher for NoLaunch {
        fn launch(&self, _: AppId, _: &LaunchArgs) -> Result<u32, LaunchError> {
            Ok(1)
        }
        fn locate(&self, app: AppId) -> Result<PathBuf, LaunchError> {
            Ok(PathBuf::from(app.executable_name()))
        }
    }

    #[test]
    fn input_keys_are_bound_by_pressing_them() {
        use egui_kittest::kittest::Queryable;
        use vulpes_core::{InputKey, InputMap};
        let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip("editor input settings") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(&dir.path().join("home"));
        let (project, _) = sample_project(dir.path());
        let mut h = harness(&dirs, LaunchArgs::project(project.root()));
        h.set_size(egui::vec2(1440.0, 2600.0));
        h.run_steps(3);
        h.state_mut()
            .state
            .model
            .edit_input(InputEdit::Add("jump".into()))
            .unwrap();
        let path = h.state().dock.find_tab(&Tab::Project).unwrap();
        h.state_mut().dock.set_active_tab(path).unwrap();
        h.run_steps(3);

        h.get_all_by_label("+ Key").last().unwrap().click();
        h.run_steps(2);
        assert_eq!(h.state().state.input_capture.as_deref(), Some("jump"));
        h.key_press(egui::Key::Space);
        h.run_steps(3);
        assert!(h.state().state.input_capture.is_none());
        assert_eq!(
            InputMap::load(&project).unwrap().keys("jump"),
            [InputKey::Space]
        );
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-input"))
            .unwrap();

        h.get_by_label("Space  ×").click();
        h.run_steps(3);
        assert!(InputMap::load(&project).unwrap().keys("jump").is_empty());
        h.get_by_label("Remove").click();
        h.run_steps(3);
        assert!(InputMap::load(&project).unwrap().action("jump").is_none());
    }

    fn harness(dirs: &AppDirs, args: LaunchArgs) -> egui_kittest::Harness<'static, EditorApp> {
        let dirs = dirs.clone();
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .wgpu()
            .build_eframe(move |cc| {
                EditorApp::new(
                    cc,
                    EditorModel::new(dirs.clone()),
                    Box::new(NoLaunch),
                    LogBuffer::default(),
                    args.clone(),
                    1.0,
                )
            })
    }

    fn sample_project(root: &Path) -> (Project, AssetId) {
        let project = Project::create(&root.join("Orbital Station"), "Orbital Station").unwrap();
        let tex = project.assets_dir().join("textures/panel.png");
        std::fs::create_dir_all(tex.parent().unwrap()).unwrap();
        image::RgbaImage::from_fn(128, 128, |x, y| {
            if x % 32 < 2 || y % 32 < 2 {
                image::Rgba([40, 44, 52, 255])
            } else {
                image::Rgba([90, 140, 200, 255])
            }
        })
        .save(&tex)
        .unwrap();
        let (path, mut m) = ops::create_material(&project, None, "Hull Paint").unwrap();
        m.base_color_texture = Some(ProjectPath::new("assets/textures/panel.png").unwrap());
        m.metallic_factor = 0.7;
        m.roughness_factor = 0.3;
        m.save(&path.to_fs(project.root())).unwrap();
        ops::create_material(&project, None, "Glass").unwrap();
        let (path, mut broken) = ops::create_material(&project, None, "Broken Decal").unwrap();
        broken.emissive_texture = Some(ProjectPath::new("assets/textures/missing.png").unwrap());
        broken.save(&path.to_fs(project.root())).unwrap();
        (project, m.id)
    }

    /// Renders the Editor headlessly (start screen, and a project with a
    /// selected material and a validation report) to
    /// `target/screenshots/editor-*.png`.
    #[test]
    fn screenshots() {
        let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip("editor screenshots") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(&dir.path().join("home"));
        let (project, id) = sample_project(dir.path());

        let mut h = harness(&dirs, LaunchArgs::default());
        h.run_steps(3);
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-start"))
            .unwrap();

        let mut h = harness(&dirs, LaunchArgs::asset(project.root(), id));
        h.run_steps(3);
        assert!(h.state().state.model.doc().is_some(), "opened from --asset");
        h.state_mut().state.model.validate().unwrap();
        h.state_mut()
            .state
            .model
            .doc_mut()
            .unwrap()
            .current
            .roughness_factor = 0.15;
        h.run_steps(4);
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-workspace"))
            .unwrap();

        // A mesh: preview and inspector information.
        let mesh_file = dir.path().join("Crate.gltf");
        std::fs::write(&mesh_file, crate::test_support::cube_gltf(30.0)).unwrap();
        h.state_mut().state.discard();
        let mesh_id = h.state_mut().state.model.import_mesh(&mesh_file).unwrap();
        h.run_steps(4);
        assert_eq!(
            h.state()
                .state
                .viewport
                .as_ref()
                .unwrap()
                .mesh
                .as_ref()
                .map(|m| m.id),
            Some(mesh_id),
            "selecting a mesh shows it"
        );
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-mesh"))
            .unwrap();
        h.state_mut().state.select(id);
        h.run_steps(2);

        // A scene: objects in the Hierarchy and Viewport, the selected one in
        // the Inspector with its outline.
        {
            let st = &mut h.state_mut().state;
            st.model.create_scene("Hangar").unwrap();
            let cube = st.model.add_primitive(PreviewShape::Cube).unwrap();
            let sphere = st.model.add_primitive(PreviewShape::Sphere).unwrap();
            let plane = st.model.add_primitive(PreviewShape::Plane).unwrap();
            let doc = st.model.scene_mut().unwrap();
            let e = doc.current.entity_mut(cube).unwrap();
            e.translation = [-1.2, 0.8, 0.0];
            e.mesh_renderer.as_mut().unwrap().material = Some(id);
            doc.current.entity_mut(sphere).unwrap().translation = [1.3, 1.0, 0.3];
            let p = doc.current.entity_mut(plane).unwrap();
            p.scale = [3.0, 1.0, 2.0];
            doc.commit();
            st.model.reparent_entity(sphere, Some(cube)).unwrap();
            st.model.select_entity(Some(cube));
        }
        h.run_steps(6);
        assert!(
            h.state().state.scene_view.as_ref().unwrap().info().drawn == 3,
            "three objects drawn"
        );
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-scene"))
            .unwrap();

        // Physics: a dynamic cube with a collider fitted to its mesh (outlined
        // in the view) over a static floor collider.
        {
            let st = &mut h.state_mut().state;
            let doc = st.model.scene_mut().unwrap();
            let named = |n: &str| {
                doc.current
                    .entities
                    .iter()
                    .find(|e| e.name == n)
                    .unwrap()
                    .id
            };
            let (cube, plane) = (named("Cube"), named("Plane"));
            doc.current.entity_mut(cube).unwrap().rigid_body =
                Some(vulpes_core::RigidBody::default());
            doc.commit();
            st.model.add_collider(cube).unwrap();
            st.model.add_collider(plane).unwrap();
            st.model.select_entity(Some(cube));
        }
        // Tall enough for the whole Inspector.
        h.set_size(egui::vec2(1440.0, 1300.0));
        h.run_steps(4);
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-physics"))
            .unwrap();
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Remove rigid body");
        h.get_by_label("Fit to mesh");

        // Environment with exposure: the Inspector shows it, and the view
        // is rendered one stop darker.
        h.state_mut().state.model.focus_environment();
        {
            let doc = h.state_mut().state.model.scene_mut().unwrap();
            doc.current.environment.as_mut().unwrap().exposure = -1.0;
            doc.commit();
        }
        h.run_steps(4);
        h.get_by_label("Exposure");
        assert!(h.state().state.model.is_scene_dirty());
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-environment"))
            .unwrap();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.state_mut().state.discard_scene();
        h.state_mut().state.model.close_scene();
        h.state_mut().state.select(id);
        h.run_steps(2);

        // Hand the material to Material Studio: the inspector becomes
        // read-only with an explanation.
        h.state_mut().state.discard();
        h.state_mut()
            .state
            .model
            .open_in_material_studio(&NoLaunch)
            .unwrap();
        h.run_steps(3);
        assert!(h.state().state.model.doc().unwrap().is_read_only());
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("editor-handed-off"))
            .unwrap();
    }

    #[test]
    fn log_filter_levels() {
        assert!(LogFilter::All.shows(Level::INFO));
        assert!(!LogFilter::All.shows(Level::DEBUG));
        assert!(LogFilter::Warnings.shows(Level::ERROR));
        assert!(!LogFilter::Warnings.shows(Level::INFO));
        assert!(LogFilter::Errors.shows(Level::ERROR));
        assert!(!LogFilter::Errors.shows(Level::WARN));
        assert_eq!(clock(UNIX_EPOCH + Duration::from_secs(3_723)), "01:02:03");
    }
}
