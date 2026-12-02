//! Material Studio user interface.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Align, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui};
use vulpes_app::hub::{HubRegistry, ProjectAvailability, availability};
use vulpes_app::launch::LaunchArgs;
use vulpes_core::{AssetId, AssetKind, LockInfo, TextureSlot};
use vulpes_ui::material_editor::{self, PropertyContext};
use vulpes_ui::project_picker::{KnownProject, project_picker};
use vulpes_ui::viewport::{MaterialViewport, MeshPreview};
use vulpes_ui::widgets::{self, Tone};
use vulpes_ui::{Notifications, palette, spacing};

use crate::model::{Notice, OpenAttempt, Studio};

/// An action that discards unsaved changes and therefore needs the user's
/// decision first.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    OpenMaterial(AssetId),
    OpenProject(PathBuf),
    CloseProject,
    Quit,
}

#[derive(Debug)]
enum Modal {
    None,
    Unsaved(Pending),
    Locked { id: AssetId, info: LockInfo },
    NewMaterial { name: String, error: Option<String> },
    SaveAs { name: String, error: Option<String> },
}

const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_Y: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

/// The Material Studio application.
pub struct StudioApp {
    studio: Studio,
    viewport: Option<MaterialViewport>,
    modal: Modal,
    notifications: Notifications,
    error: Option<(String, String)>,
    search: String,
    project_path_input: String,
    allow_close: bool,
    last_poll: Instant,
    last_autosave: Instant,
    title: String,
}

impl StudioApp {
    /// Creates the app and applies the launch arguments.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        studio: Studio,
        args: LaunchArgs,
        ui_scale: f32,
    ) -> Self {
        vulpes_ui::install(&cc.egui_ctx, ui_scale);
        let viewport = cc.wgpu_render_state.as_ref().map(MaterialViewport::new);
        let mut app = StudioApp {
            studio,
            viewport,
            modal: Modal::None,
            notifications: Notifications::default(),
            error: None,
            search: String::new(),
            project_path_input: String::new(),
            allow_close: false,
            last_poll: Instant::now(),
            last_autosave: Instant::now(),
            title: String::new(),
        };
        if app.viewport.is_none() {
            app.fail(
                "3D preview unavailable",
                "Material Studio could not access the GPU renderer; materials can still be edited and saved.",
            );
        }
        if let Some(project) = &args.project {
            match app.studio.open_project(project) {
                Ok(()) => {
                    if let Some(id) = args.asset {
                        app.open_material(id);
                    }
                }
                Err(e) => app.fail("Could not open the project", e),
            }
        }
        app
    }

    fn fail(&mut self, title: &str, message: impl Into<String>) {
        let message = message.into();
        tracing::warn!("{title}: {message}");
        self.error = Some((title.to_string(), message));
    }

    fn open_material(&mut self, id: AssetId) {
        match self.studio.open_material(id) {
            Ok(OpenAttempt::Opened) => {
                self.error = None;
                if let Some(v) = &mut self.viewport {
                    v.reload_textures();
                }
            }
            Ok(OpenAttempt::Locked(info)) => self.modal = Modal::Locked { id, info },
            Err(e) => self.fail("Could not open the material", e),
        }
    }

    /// Runs `pending` now if nothing is unsaved, otherwise asks first.
    fn request(&mut self, pending: Pending, ctx: &egui::Context) {
        if self.studio.is_dirty() {
            self.modal = Modal::Unsaved(pending);
        } else {
            self.run(pending, ctx);
        }
    }

    fn run(&mut self, pending: Pending, ctx: &egui::Context) {
        match pending {
            Pending::OpenMaterial(id) => self.open_material(id),
            Pending::OpenProject(path) => {
                self.studio.close_project();
                if let Err(e) = self.studio.open_project(&path) {
                    self.fail("Could not open the project", e);
                }
            }
            Pending::CloseProject => self.studio.close_project(),
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn save(&mut self) -> bool {
        match self.studio.save() {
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

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.modal, Modal::None) || self.studio.doc().is_none() {
            return;
        }
        let text_focused = ctx.memory(|m| m.focused().is_some());
        // Shortcuts with Shift are consumed first: egui matches Ctrl+S
        // "logically", which would also accept Ctrl+Shift+S.
        let (save_as, save, redo, undo) = ctx.input_mut(|i| {
            let save_as = i.consume_shortcut(&SAVE_AS);
            let save = i.consume_shortcut(&SAVE);
            let redo = !text_focused && (i.consume_shortcut(&REDO) || i.consume_shortcut(&REDO_Y));
            let undo = !text_focused && i.consume_shortcut(&UNDO);
            (save_as, save, redo, undo)
        });
        if save_as {
            self.start_save_as();
        } else if save {
            self.save_or_explain();
        }
        if undo && let Some(d) = self.studio.doc_mut() {
            d.undo();
        }
        if redo && let Some(d) = self.studio.doc_mut() {
            d.redo();
        }
    }

    fn save_or_explain(&mut self) {
        if self.studio.doc().is_some_and(|d| d.is_read_only()) {
            self.start_save_as();
        } else {
            self.save();
        }
    }

    fn start_save_as(&mut self) {
        let name = self
            .studio
            .doc()
            .map(|d| format!("{} copy", d.current.name))
            .unwrap_or_default();
        self.modal = Modal::SaveAs { name, error: None };
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match (&self.studio.session, self.studio.doc()) {
            (Some(s), Some(d)) => format!(
                "{}{} — {} — Material Studio",
                if d.is_dirty() { "* " } else { "" },
                d.current.name,
                s.project.name()
            ),
            (Some(s), None) => format!("{} — Material Studio", s.project.name()),
            _ => "Material Studio".to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn project_picker(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.add_space(spacing::LG);
        widgets::title(ui, "Material Studio");
        ui.label(
            RichText::new(
                "Create and edit PBR materials in a project, without opening the full editor.",
            )
            .color(palette::TEXT_MUTED),
        );
        ui.add_space(spacing::LG);
        let projects = HubRegistry::load(&self.studio.dirs)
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

    fn materials_panel(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(session) = &self.studio.session else {
            return;
        };
        ui.add_space(spacing::SM);
        ui.horizontal(|ui| {
            ui.label(RichText::new(session.project.name()).strong().size(15.0));
        });
        ui.label(
            RichText::new(session.project.root().display().to_string())
                .monospace()
                .small()
                .color(palette::TEXT_FAINT),
        );
        ui.add_space(spacing::SM);
        ui.horizontal(|ui| {
            if widgets::primary_button(ui, "New material…").clicked() {
                self.modal = Modal::NewMaterial {
                    name: String::new(),
                    error: None,
                };
            }
            if ui.button("Close project").clicked() {
                self.request(Pending::CloseProject, ctx);
            }
        });
        ui.add_space(spacing::SM);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Filter materials")
                .desired_width(f32::INFINITY),
        );
        widgets::section_header(ui, "Materials");
        let Some(session) = &self.studio.session else {
            return;
        };
        let open_id = session.doc.as_ref().map(|d| d.id());
        let needle = self.search.to_lowercase();
        let mut clicked = None;
        let mut any = false;
        let mut materials = 0;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in session
                .db
                .entries()
                .filter(|e| e.kind == AssetKind::Material)
            {
                materials += 1;
                let name = entry.display_name();
                if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                    continue;
                }
                any = true;
                match entry.id() {
                    Some(id) => {
                        let r = ui
                            .add(
                                egui::Button::selectable(open_id == Some(id), "")
                                    .left_text(name)
                                    .min_size(egui::vec2(ui.available_width(), 26.0)),
                            )
                            .on_hover_text(entry.path.as_str());
                        if r.clicked() && open_id != Some(id) {
                            clicked = Some(id);
                        }
                    }
                    None => {
                        widgets::status_dot(
                            ui,
                            RichText::new(format!("{name} (cannot be read)")).color(palette::ERROR),
                            Tone::Error,
                        )
                        .on_hover_text(entry.content.as_ref().err().cloned().unwrap_or_default());
                    }
                }
            }
            if !any {
                ui.label(
                    RichText::new(if materials == 0 {
                        "No materials yet. Create one with \"New material…\"."
                    } else {
                        "No material matches the filter."
                    })
                    .color(palette::TEXT_MUTED),
                );
            }
        });
        if let Some(id) = clicked {
            self.request(Pending::OpenMaterial(id), ctx);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let Some(doc) = self.studio.doc() else {
            ui.label(RichText::new("Material Studio").strong());
            return;
        };
        let (dirty, read_only, can_undo, can_redo) = (
            doc.is_dirty(),
            doc.is_read_only(),
            doc.can_undo(),
            doc.can_redo(),
        );
        let name = doc.current.name.clone();
        let path = doc.path().to_string();
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).strong().size(15.0));
            ui.label(
                RichText::new(path)
                    .monospace()
                    .small()
                    .color(palette::TEXT_FAINT),
            );
            if dirty {
                widgets::badge(ui, "unsaved changes", Tone::Warning);
            }
            if read_only {
                widgets::badge(ui, "read-only", Tone::Error);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("Save As…")
                    .on_hover_text("Ctrl+Shift+S — save as a new material")
                    .clicked()
                {
                    self.start_save_as();
                }
                let save = ui
                    .add_enabled(dirty && !read_only, egui::Button::new("Save"))
                    .on_hover_text("Ctrl+S")
                    .on_disabled_hover_text(if read_only {
                        "Read-only: another tool is editing this material. Use Save As."
                    } else {
                        "No unsaved changes"
                    });
                if save.clicked() {
                    self.save();
                }
                ui.separator();
                if ui
                    .add_enabled(can_redo, egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Shift+Z")
                    .clicked()
                    && let Some(d) = self.studio.doc_mut()
                {
                    d.redo();
                }
                if ui
                    .add_enabled(can_undo, egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                    && let Some(d) = self.studio.doc_mut()
                {
                    d.undo();
                }
            });
        });
    }

    fn properties_panel(&mut self, ui: &mut Ui) {
        let texture_errors = self
            .viewport
            .as_ref()
            .map(|v| v.texture_errors().to_vec())
            .unwrap_or_default();
        let Some(session) = &mut self.studio.session else {
            return;
        };
        let images = session.images.clone();
        let Some(doc) = &mut session.doc else {
            return;
        };
        let read_only = doc.is_read_only();
        let mut import = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(spacing::SM);
            let cx = PropertyContext {
                images: &images,
                read_only,
                texture_errors: &texture_errors,
            };
            import = material_editor::material_properties(ui, &mut doc.current, &cx).import_into;
            let issues = doc.issues();
            let other: Vec<_> = issues
                .iter()
                .filter(|i| i.code != "texture-invalid")
                .collect();
            if !other.is_empty() {
                widgets::section_header(ui, "Problems");
                for issue in other {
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
        if let Some(slot) = import {
            self.import_texture(slot);
        }
    }

    fn import_texture(&mut self, slot: TextureSlot) {
        let Some(file) = rfd::FileDialog::new()
            .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        match self.studio.import_texture(&file, slot) {
            Ok(path) => self
                .notifications
                .push(Tone::Success, format!("Imported {path}")),
            Err(e) => self.fail("Could not import the image", e),
        }
    }

    fn preview(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let (Some(viewport), Some(session)) = (&mut self.viewport, &self.studio.session) else {
            return;
        };
        let Some(doc) = &session.doc else {
            return;
        };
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
        if let Some(rs) = frame.wgpu_render_state() {
            viewport.show(ui, rs, session.project.root(), &doc.current);
        }
    }

    fn banners(&mut self, ui: &mut Ui) {
        if let Some((title, message)) = self.error.clone()
            && widgets::banner(ui, Tone::Error, &title, &message)
        {
            self.error = None;
        }
        if let Some(when) = self
            .studio
            .session
            .as_ref()
            .and_then(|s| s.recovery.as_ref().map(|(_, t)| *t))
        {
            let secs = std::time::SystemTime::now()
                .duration_since(when)
                .map(|d| d.as_secs() / 60)
                .unwrap_or(0);
            widgets::callout(
                ui,
                Tone::Warning,
                "Unsaved changes were recovered",
                &format!(
                    "Changes to this material from {} were never saved (a Vulpes tool closed unexpectedly).",
                    if secs == 0 {
                        "less than a minute ago".to_string()
                    } else {
                        format!("{secs} minute(s) ago")
                    }
                ),
            );
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, "Restore them").clicked() {
                    self.studio.restore_recovery();
                }
                if ui.button("Discard them").clicked() {
                    self.studio.discard_recovery();
                }
            });
        }
        let Some(session) = &self.studio.session else {
            return;
        };
        if let Some(doc) = &session.doc
            && doc.is_read_only()
        {
            widgets::callout(
                ui,
                Tone::Warning,
                "Read-only",
                "Another Vulpes tool is editing this material. Use Save As to create an editable copy.",
            );
        }
        if session.doc.as_ref().is_some_and(|d| d.is_file_missing()) {
            widgets::callout(
                ui,
                Tone::Warning,
                "The material file is missing",
                "It was moved or deleted outside Material Studio. Save writes it again at its previous location.",
            );
        }
        if session.doc.as_ref().is_some_and(|d| d.conflict().is_some()) {
            let mut choice = None;
            egui::Frame::new()
                .fill(palette::ORANGE.gamma_multiply(0.12))
                .stroke(egui::Stroke::new(1.0, palette::ORANGE))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .corner_radius(4)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("This material was changed on disk by another program")
                            .color(palette::ORANGE)
                            .strong(),
                    );
                    ui.label("You also have unsaved changes. Choose which version to keep.");
                    ui.horizontal(|ui| {
                        if ui.button("Keep my changes").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Load the version on disk").clicked() {
                            choice = Some(false);
                        }
                    });
                });
            if let Some(keep) = choice {
                self.studio.resolve_conflict(keep);
            }
        }
    }

    fn modals(&mut self, ctx: &egui::Context) {
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        self.modal = match modal {
            Modal::None => Modal::None,
            Modal::Unsaved(pending) => {
                let mut choice = None;
                let name = self
                    .studio
                    .doc()
                    .map(|d| d.current.name.clone())
                    .unwrap_or_default();
                let read_only = self.studio.doc().is_some_and(|d| d.is_read_only());
                let r = egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    widgets::title(ui, "Save changes?");
                    ui.label(format!("\"{name}\" has unsaved changes."));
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
                        if self.save() {
                            self.run(pending, ctx);
                        }
                        Modal::None
                    }
                    Some("discard") => {
                        self.studio.close_material();
                        self.run(pending, ctx);
                        Modal::None
                    }
                    Some(_) => Modal::None,
                    None if r.should_close() => Modal::None,
                    None => Modal::Unsaved(pending),
                }
            }
            Modal::Locked { id, info } => {
                let mut choice = None;
                let r = egui::Modal::new(egui::Id::new("locked")).show(ctx, |ui| {
                    ui.set_max_width(440.0);
                    widgets::title(ui, "Material in use");
                    ui.add(
                        egui::Label::new(format!(
                            "This material is being edited in {} (process {}). You can open it read-only and use Save As to create an editable copy.",
                            info.application, info.pid
                        ))
                        .wrap(),
                    );
                    ui.add_space(spacing::MD);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(ui, "Open read-only").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(false);
                        }
                    });
                });
                match choice {
                    Some(true) => {
                        if let Err(e) = self.studio.open_material_read_only(id) {
                            self.fail("Could not open the material", e);
                        } else if let Some(v) = &mut self.viewport {
                            v.reload_textures();
                        }
                        Modal::None
                    }
                    Some(false) => Modal::None,
                    None if r.should_close() => Modal::None,
                    None => Modal::Locked { id, info },
                }
            }
            Modal::NewMaterial {
                mut name,
                mut error,
            } => {
                let mut submit = false;
                let mut cancel = false;
                let r = egui::Modal::new(egui::Id::new("new-material")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    widgets::title(ui, "New material");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .hint_text("Material name")
                            .desired_width(f32::INFINITY),
                    );
                    if name.is_empty() && !resp.has_focus() {
                        resp.request_focus();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                    if let Some(e) = &error {
                        ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
                    }
                    ui.label(
                        RichText::new("Saved in assets/materials/")
                            .small()
                            .color(palette::TEXT_FAINT),
                    );
                    ui.add_space(spacing::MD);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(ui, "Create").clicked() {
                            submit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
                if submit {
                    if self.studio.is_dirty() {
                        error =
                            Some("Save or discard the changes to the open material first.".into());
                        Modal::NewMaterial { name, error }
                    } else {
                        match self.studio.create_material(&name) {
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
                } else if cancel || r.should_close() {
                    Modal::None
                } else {
                    Modal::NewMaterial { name, error }
                }
            }
            Modal::SaveAs { mut name, error } => {
                let mut submit = false;
                let mut cancel = false;
                let r = egui::Modal::new(egui::Id::new("save-as")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    widgets::title(ui, "Save as new material");
                    let resp =
                        ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                    if let Some(e) = &error {
                        ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
                    }
                    ui.label(
                        RichText::new(
                            "Creates a new asset with its own id next to the current file.",
                        )
                        .small()
                        .color(palette::TEXT_FAINT),
                    );
                    ui.add_space(spacing::MD);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(ui, "Save").clicked() {
                            submit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
                if submit {
                    match self.studio.save_as(&name) {
                        Ok(()) => {
                            self.notifications
                                .push(Tone::Success, "Saved as a new material");
                            Modal::None
                        }
                        Err(e) => Modal::SaveAs {
                            name,
                            error: Some(e),
                        },
                    }
                } else if cancel || r.should_close() {
                    Modal::None
                } else {
                    Modal::SaveAs { name, error }
                }
            }
        };
    }
}

impl eframe::App for StudioApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        vulpes_ui::shell::clear_color()
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Unsaved changes must never be lost silently on close.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.studio.is_dirty()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.modal = Modal::Unsaved(Pending::Quit);
        }

        if self.last_autosave.elapsed() > Duration::from_secs(30) {
            self.last_autosave = Instant::now();
            self.studio.autosave();
        }
        // React to files changed by other tools.
        let force = self.last_poll.elapsed() > Duration::from_secs(2);
        for notice in self.studio.poll_changes(force) {
            match notice {
                Notice::Info(m) => {
                    if let Some(v) = &mut self.viewport {
                        v.reload_textures();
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
                // Texture images may have been edited externally; the cache
                // only reloads files whose size/mtime changed.
                v.reload_textures();
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));

        self.handle_shortcuts(&ctx);
        self.update_title(&ctx);

        if self.studio.session.is_none() {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_PANEL)
                        .inner_margin(egui::Margin::same(spacing::XL as i8)),
                )
                .show(ui, |ui| {
                    if let Some((title, message)) = self.error.clone()
                        && widgets::banner(ui, Tone::Error, &title, &message)
                    {
                        self.error = None;
                    }
                    self.project_picker(ui, &ctx);
                });
        } else {
            egui::Panel::top("ms-toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_APP)
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ui, |ui| self.toolbar(ui));
            egui::Panel::left("ms-materials")
                .default_size(240.0)
                .size_range(180.0..=420.0)
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_PANEL)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui, |ui| self.materials_panel(ui, &ctx));
            if self.studio.doc().is_some() {
                egui::Panel::right("ms-properties")
                    .default_size(380.0)
                    .size_range(300.0..=560.0)
                    .frame(
                        egui::Frame::new()
                            .fill(palette::BG_PANEL)
                            .inner_margin(egui::Margin::same(10)),
                    )
                    .show(ui, |ui| self.properties_panel(ui));
            }
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(palette::BG_APP)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui, |ui| {
                    self.banners(ui);
                    if self.studio.doc().is_some() {
                        self.preview(ui, frame);
                    } else if widgets::empty_state(
                        ui,
                        "No material open",
                        "Select a material on the left, or create a new one.",
                        Some("New material…"),
                    ) {
                        self.modal = Modal::NewMaterial {
                            name: String::new(),
                            error: None,
                        };
                    }
                });
        }

        self.modals(&ctx);
        self.notifications.show(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_app::AppDirs;
    use vulpes_core::{Project, ProjectPath, ops};

    /// Renders Material Studio headlessly (picker, and an open textured
    /// material) to `target/screenshots/material-studio-*.png`.
    #[test]
    fn screenshots() {
        let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip("material studio screenshots") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let project =
            Project::create(&dir.path().join("Orbital Station"), "Orbital Station").unwrap();
        let tex = project.assets_dir().join("textures/panel.png");
        std::fs::create_dir_all(tex.parent().unwrap()).unwrap();
        image::RgbaImage::from_fn(128, 128, |x, y| {
            let line = x % 32 < 2 || y % 32 < 2;
            if line {
                image::Rgba([40, 44, 52, 255])
            } else {
                image::Rgba([200, 120, 60, 255])
            }
        })
        .save(&tex)
        .unwrap();
        let (path, mut m) = ops::create_material(&project, None, "Hull Paint").unwrap();
        m.base_color_texture = Some(ProjectPath::new("assets/textures/panel.png").unwrap());
        m.metallic_factor = 0.6;
        m.roughness_factor = 0.35;
        m.save(&path.to_fs(project.root())).unwrap();
        ops::create_material(&project, None, "Glass").unwrap();
        let dirs = AppDirs::under(&dir.path().join("home"));

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1320.0, 820.0))
            .wgpu()
            .build_eframe(|cc| {
                StudioApp::new(cc, Studio::new(dirs.clone()), LaunchArgs::default(), 1.0)
            });
        harness.run_steps(3);
        harness
            .render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path(
                "material-studio-picker",
            ))
            .unwrap();

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1320.0, 820.0))
            .wgpu()
            .build_eframe(|cc| {
                StudioApp::new(
                    cc,
                    Studio::new(dirs.clone()),
                    LaunchArgs::asset(project.root(), m.id),
                    1.0,
                )
            });
        harness.run_steps(4);
        assert!(
            harness.state().studio.doc().is_some(),
            "material opened from --asset"
        );
        harness
            .state_mut()
            .studio
            .doc_mut()
            .unwrap()
            .current
            .roughness_factor = 0.2;
        harness.run_steps(3);
        harness
            .render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path(
                "material-studio-editing",
            ))
            .unwrap();
    }
}
