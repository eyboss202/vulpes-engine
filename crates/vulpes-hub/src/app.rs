//! Vulpes Hub user interface. All operations go through [`HubModel`]; this
//! module only draws and collects user intent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{Align, Key, Layout, Modifiers, RichText, Ui};
use vulpes_app::launch::AppId;
use vulpes_app::os::reveal_folder;
use vulpes_app::settings::UI_SCALE_RANGE;
use vulpes_ui::widgets::{self, Tone};
use vulpes_ui::{ConfirmDialog, DialogResult, Notifications, palette, spacing};

use crate::model::{HubModel, Launcher, ProjectRow, RowStatus, SystemLauncher};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Home,
    Projects,
    Applications,
    RecentWork,
    Settings,
}

impl View {
    const ALL: [View; 5] = [
        View::Home,
        View::Projects,
        View::Applications,
        View::RecentWork,
        View::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            View::Home => "Home",
            View::Projects => "Projects",
            View::Applications => "Applications",
            View::RecentWork => "Recent work",
            View::Settings => "Settings",
        }
    }
}

#[derive(Debug, Default)]
struct CreateDialog {
    name: String,
    location: String,
    open_after: bool,
    error: Option<String>,
}

#[derive(Debug, Default)]
struct ImportDialog {
    path: String,
    error: Option<String>,
}

#[derive(Debug)]
struct RenameDialog {
    path: PathBuf,
    name: String,
    error: Option<String>,
}

/// User intents collected while drawing, applied afterwards.
#[derive(Debug)]
enum Action {
    Open(AppId, PathBuf),
    Reveal(PathBuf),
    StartRename(PathBuf, String),
    AskRemove(PathBuf, String),
    Launch(AppId),
    OpenRecent(usize),
    NewProject,
    Import,
    Refresh,
}

/// The Hub application.
pub struct HubApp {
    model: HubModel,
    launcher: SystemLauncher,
    view: View,
    search: String,
    notifications: Notifications,
    error: Option<(String, String)>,
    create: Option<CreateDialog>,
    import: Option<ImportDialog>,
    rename: Option<RenameDialog>,
    remove: Option<(PathBuf, ConfirmDialog)>,
    reset_registry: Option<ConfirmDialog>,
    was_focused: bool,
    last_refresh: Instant,
}

impl HubApp {
    /// Creates the app.
    pub fn new(cc: &eframe::CreationContext<'_>, model: HubModel) -> Self {
        let scale = model.settings.ui_scale;
        vulpes_ui::install(&cc.egui_ctx, scale);
        HubApp {
            model,
            launcher: SystemLauncher,
            view: View::Home,
            search: String::new(),
            notifications: Notifications::default(),
            error: None,
            create: None,
            import: None,
            rename: None,
            remove: None,
            reset_registry: None,
            was_focused: true,
            last_refresh: Instant::now(),
        }
    }

    fn fail(&mut self, title: &str, message: impl Into<String>) {
        let message = message.into();
        tracing::warn!("{title}: {message}");
        self.error = Some((title.to_string(), message));
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Open(app, path) => match self.model.open_project(&self.launcher, app, &path) {
                Ok(()) => self
                    .notifications
                    .push(Tone::Success, format!("Opening in {}…", app.display_name())),
                Err(e) => self.fail(&format!("Could not open in {}", app.display_name()), e),
            },
            Action::Reveal(path) => {
                if let Err(e) = reveal_folder(&path) {
                    self.fail("Could not show the folder", e.to_string());
                }
            }
            Action::StartRename(path, name) => {
                self.rename = Some(RenameDialog {
                    path,
                    name,
                    error: None,
                })
            }
            Action::AskRemove(path, name) => {
                let dialog = ConfirmDialog::new(
                    format!("Remove \"{name}\" from the list?"),
                    format!(
                        "The project stays on disk at:\n{}\n\nYou can import it again at any time.",
                        path.display()
                    ),
                    "Remove from list",
                );
                self.remove = Some((path, dialog));
            }
            Action::Launch(app) => match self.model.launch_standalone(&self.launcher, app) {
                Ok(()) => self
                    .notifications
                    .push(Tone::Success, format!("Starting {}…", app.display_name())),
                Err(e) => self.fail(&format!("Could not start {}", app.display_name()), e),
            },
            Action::OpenRecent(i) => {
                if let Some(work) = self.model.registry.recent_work.get(i).cloned()
                    && let Err(e) = self.model.open_recent(&self.launcher, &work)
                {
                    self.fail("Could not reopen recent work", e);
                }
            }
            Action::NewProject => {
                self.create = Some(CreateDialog {
                    name: String::new(),
                    location: self
                        .model
                        .settings
                        .default_project_location
                        .display()
                        .to_string(),
                    open_after: true,
                    error: None,
                })
            }
            Action::Import => self.import = Some(ImportDialog::default()),
            Action::Refresh => {
                self.model.refresh();
                self.last_refresh = Instant::now();
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        let modal_open = self.create.is_some()
            || self.import.is_some()
            || self.rename.is_some()
            || self.remove.is_some();
        if modal_open {
            return actions;
        }
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                actions.push(Action::NewProject);
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                actions.push(Action::Import);
            }
            if i.consume_key(Modifiers::NONE, Key::F5) {
                actions.push(Action::Refresh);
            }
        });
        actions
    }

    fn nav(&mut self, ui: &mut Ui) {
        ui.add_space(spacing::MD);
        ui.horizontal(|ui| {
            ui.add_space(spacing::SM);
            vulpes_ui::branding::logo(ui, 30.0);
            widgets::title(ui, "Vulpes Hub");
        });
        ui.add_space(spacing::XS);
        ui.horizontal(|ui| {
            ui.add_space(spacing::SM);
            widgets::badge(ui, "pre-alpha", Tone::Warning);
            ui.label(
                RichText::new(format!("v{}", vulpes_core::ENGINE_VERSION))
                    .small()
                    .color(palette::TEXT_FAINT),
            );
        });
        ui.add_space(spacing::LG);
        for view in View::ALL {
            let selected = self.view == view;
            let text = RichText::new(view.label()).size(14.5).color(if selected {
                palette::TEXT
            } else {
                palette::TEXT_MUTED
            });
            let r = ui.add(
                egui::Button::selectable(selected, "")
                    .left_text(text)
                    .min_size(egui::vec2(ui.available_width(), 30.0)),
            );
            if r.clicked() {
                self.view = view;
                if view == View::Projects || view == View::Applications {
                    self.apply(Action::Refresh);
                }
            }
        }
    }

    fn home(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::title(ui, "Welcome to Vulpes");
        ui.label(
            RichText::new(
                "Open a project in Vulpes Editor, or work on materials directly in Material Studio.",
            )
            .color(palette::TEXT_MUTED),
        );
        ui.add_space(spacing::LG);
        ui.horizontal(|ui| {
            if widgets::primary_button(ui, "New project…")
                .on_hover_text("Ctrl+N")
                .clicked()
            {
                actions.push(Action::NewProject);
            }
            if ui
                .button("Import existing project…")
                .on_hover_text("Ctrl+O")
                .clicked()
            {
                actions.push(Action::Import);
            }
            if ui.button("Open Material Studio").clicked() {
                actions.push(Action::Launch(AppId::MaterialStudio));
            }
        });
        ui.add_space(spacing::LG);
        widgets::section_header(ui, "Recent projects");
        if self.model.rows.is_empty() {
            widgets::empty_state(
                ui,
                "No projects yet",
                "Create a new project or import an existing project folder.",
                None,
            );
        } else {
            let rows: Vec<ProjectRow> = self.model.rows.iter().take(5).cloned().collect();
            for row in &rows {
                project_row(ui, row, actions);
            }
            if self.model.rows.len() > 5 && ui.link("Show all projects").clicked() {
                self.view = View::Projects;
            }
        }
    }

    fn projects(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            widgets::title(ui, "Projects");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "New project…").clicked() {
                    actions.push(Action::NewProject);
                }
                if ui.button("Import…").clicked() {
                    actions.push(Action::Import);
                }
                if ui.button("Refresh").on_hover_text("F5").clicked() {
                    actions.push(Action::Refresh);
                }
            });
        });
        ui.add_space(spacing::SM);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Filter by name or path")
                .desired_width(320.0),
        );
        ui.add_space(spacing::SM);
        if self.model.rows.is_empty() {
            if widgets::empty_state(
                ui,
                "No projects in the list",
                "Projects you create or import appear here. Removing a project from the list never deletes it.",
                Some("New project…"),
            ) {
                actions.push(Action::NewProject);
            }
            return;
        }
        let needle = self.search.to_lowercase();
        let rows: Vec<ProjectRow> = self
            .model
            .rows
            .iter()
            .filter(|r| {
                needle.is_empty()
                    || r.known.name.to_lowercase().contains(&needle)
                    || r.known
                        .path
                        .display()
                        .to_string()
                        .to_lowercase()
                        .contains(&needle)
            })
            .cloned()
            .collect();
        if rows.is_empty() {
            ui.label(RichText::new("No project matches the filter.").color(palette::TEXT_MUTED));
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for row in &rows {
                project_row(ui, row, actions);
            }
        });
    }

    fn applications(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::title(ui, "Applications");
        ui.label(
            RichText::new(
                "Each tool is an independent application that works on the same project files.",
            )
            .color(palette::TEXT_MUTED),
        );
        ui.add_space(spacing::MD);
        for (app, description) in [
            (
                AppId::Editor,
                "The integrated editor for complete projects: asset browser, inspector, viewport and log. Opening it without a project shows a project picker.",
            ),
            (
                AppId::MaterialStudio,
                "Create and edit PBR materials with a live 3D preview, without opening the full editor. Opening it without a project shows a project and material picker.",
            ),
        ] {
            let location = self.launcher.locate(app);
            egui::Frame::group(ui.style())
                .fill(palette::BG_RAISED)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(app.display_name())
                                .family(vulpes_ui::theme::heading_family())
                                .size(16.0),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let available = location.is_ok();
                            if ui
                                .add_enabled(available, egui::Button::new("Launch"))
                                .on_disabled_hover_text("The executable was not found (see below).")
                                .clicked()
                            {
                                actions.push(Action::Launch(app));
                            }
                        });
                    });
                    ui.add(
                        egui::Label::new(RichText::new(description).color(palette::TEXT_MUTED))
                            .wrap(),
                    );
                    ui.add_space(spacing::XS);
                    let (text, tone) = match &location {
                        Ok(path) => (format!("Installed: {}", path.display()), Tone::Success),
                        Err(e) => (e.to_string(), Tone::Error),
                    };
                    ui.horizontal_top(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, tone.color());
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).small().color(palette::TEXT_MUTED),
                            )
                            .wrap(),
                        );
                    });
                });
            ui.add_space(spacing::SM);
        }
    }

    fn recent(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::title(ui, "Recent work");
        ui.label(
            RichText::new("Assets you recently opened in a focused tool.")
                .color(palette::TEXT_MUTED),
        );
        ui.add_space(spacing::MD);
        if self.model.registry.recent_work.is_empty() {
            widgets::empty_state(
                ui,
                "Nothing yet",
                "Materials you open in Material Studio are listed here so you can reopen them quickly.",
                None,
            );
            return;
        }
        let now = unix_now();
        egui::Grid::new("recent-work")
            .num_columns(4)
            .striped(true)
            .spacing([spacing::LG, spacing::SM])
            .show(ui, |ui| {
                for (i, work) in self.model.registry.recent_work.iter().enumerate() {
                    ui.label(RichText::new(&work.name).strong());
                    ui.label(
                        RichText::new(project_label(&self.model, &work.project))
                            .color(palette::TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new(relative_time(now, work.when)).color(palette::TEXT_FAINT),
                    );
                    if ui.button("Open").clicked() {
                        actions.push(Action::OpenRecent(i));
                    }
                    ui.end_row();
                }
            });
    }

    fn settings(&mut self, ui: &mut Ui) {
        widgets::title(ui, "Settings");
        ui.add_space(spacing::MD);
        if let Some(e) = self.model.settings_error.clone()
            && widgets::banner(
                ui,
                Tone::Warning,
                "Settings could not be read; defaults are in use",
                &format!("{e}\nSaving will replace the file."),
            )
        {
            self.model.settings_error = None;
        }
        widgets::section_header(ui, "Projects");
        let mut changed = false;
        ui.horizontal(|ui| {
            widgets::property_label(ui, "Default location for new projects");
        });
        ui.horizontal(|ui| {
            let mut loc = self
                .model
                .settings
                .default_project_location
                .display()
                .to_string();
            if ui
                .add(egui::TextEdit::singleline(&mut loc).desired_width(420.0))
                .changed()
            {
                self.model.settings.default_project_location = PathBuf::from(loc);
                changed = true;
            }
            if ui.button("Browse…").clicked()
                && let Some(dir) = rfd::FileDialog::new()
                    .set_directory(&self.model.settings.default_project_location)
                    .pick_folder()
            {
                self.model.settings.default_project_location = dir;
                changed = true;
            }
        });
        ui.add_space(spacing::MD);
        widgets::section_header(ui, "Interface");
        ui.horizontal(|ui| {
            widgets::property_label(ui, "UI scale");
            let r = ui.add(
                egui::Slider::new(&mut self.model.settings.ui_scale, UI_SCALE_RANGE)
                    .step_by(0.05)
                    .fixed_decimals(2),
            );
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        });
        ui.label(
            RichText::new("Applies here immediately; other Vulpes applications use it the next time they start.")
                .small()
                .color(palette::TEXT_FAINT),
        );
        if changed {
            match self.model.save_settings() {
                Ok(()) => {
                    ui.ctx().set_zoom_factor(self.model.settings.ui_scale);
                    self.notifications.push(Tone::Success, "Settings saved");
                }
                Err(e) => self.fail("Could not save settings", e),
            }
        }
        ui.add_space(spacing::MD);
        widgets::section_header(ui, "Diagnostics");
        let dirs = self.model.dirs.clone();
        for (label, dir) in [
            ("Log files", dirs.logs.clone()),
            ("Configuration", dirs.config.clone()),
        ] {
            ui.horizontal(|ui| {
                widgets::property_label(ui, label);
                ui.label(RichText::new(dir.display().to_string()).monospace());
                if ui.small_button("Show folder").clicked() {
                    let _ = std::fs::create_dir_all(&dir);
                    if let Err(e) = reveal_folder(&dir) {
                        self.fail("Could not show the folder", e.to_string());
                    }
                }
            });
        }
        ui.label(
            RichText::new("Vulpes collects no telemetry. Logs stay on this computer.")
                .small()
                .color(palette::TEXT_FAINT),
        );
        if self.model.registry_error.is_some() {
            ui.add_space(spacing::MD);
            widgets::section_header(ui, "Recovery");
            if widgets::danger_button(ui, "Reset project list…").clicked() {
                self.reset_registry = Some(
                    ConfirmDialog::new(
                        "Reset the project list?",
                        "The unreadable list is kept as hub.toml.corrupt next to the original. Your projects are not touched; import them again afterwards.",
                        "Reset list",
                    )
                    .destructive(),
                );
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(dialog) = &mut self.create {
            let mut close = false;
            let mut submit = false;
            let modal = egui::Modal::new(egui::Id::new("create-project")).show(ctx, |ui| {
                ui.set_width(460.0);
                widgets::title(ui, "New project");
                ui.add_space(spacing::SM);
                widgets::property_label(ui, "Name");
                let r = ui.add(
                    egui::TextEdit::singleline(&mut dialog.name)
                        .hint_text("My Game")
                        .desired_width(f32::INFINITY),
                );
                if dialog.name.is_empty() && !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                ui.add_space(spacing::SM);
                widgets::property_label(ui, "Location");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut dialog.location).desired_width(340.0));
                    if ui.button("Browse…").clicked()
                        && let Some(dir) = rfd::FileDialog::new()
                            .set_directory(&dialog.location)
                            .pick_folder()
                    {
                        dialog.location = dir.display().to_string();
                    }
                });
                let folder_text = if dialog.name.trim().is_empty() {
                    "Folder: enter a name first".to_string()
                } else {
                    let folder =
                        HubModel::new_project_folder(Path::new(&dialog.location), &dialog.name);
                    format!("Folder: {}", folder.display())
                };
                ui.label(
                    RichText::new(folder_text)
                        .small()
                        .monospace()
                        .color(palette::TEXT_FAINT),
                );
                ui.add_space(spacing::SM);
                ui.checkbox(
                    &mut dialog.open_after,
                    "Open in Vulpes Editor after creating",
                );
                if let Some(e) = &dialog.error {
                    ui.add_space(spacing::SM);
                    ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
                }
                ui.add_space(spacing::MD);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::primary_button(ui, "Create").clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
            if modal.should_close() {
                close = true;
            }
            if submit {
                let name = dialog.name.clone();
                let location = PathBuf::from(dialog.location.trim());
                let open_after = dialog.open_after;
                match self.model.create_project(&name, &location) {
                    Ok(project) => {
                        self.create = None;
                        self.notifications
                            .push(Tone::Success, format!("Created \"{}\"", project.name()));
                        if open_after {
                            self.apply(Action::Open(AppId::Editor, project.root().to_path_buf()));
                        }
                        return;
                    }
                    Err(e) => {
                        if let Some(d) = &mut self.create {
                            d.error = Some(e);
                        }
                    }
                }
            } else if close {
                self.create = None;
            }
        }

        if let Some(dialog) = &mut self.import {
            let mut close = false;
            let mut submit = false;
            let modal = egui::Modal::new(egui::Id::new("import-project")).show(ctx, |ui| {
                ui.set_width(460.0);
                widgets::title(ui, "Import project");
                ui.label(
                    RichText::new("Choose a folder that contains a vulpes-project.toml file.")
                        .color(palette::TEXT_MUTED),
                );
                ui.add_space(spacing::SM);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut dialog.path)
                            .hint_text("Project folder")
                            .desired_width(340.0),
                    );
                    if ui.button("Browse…").clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        dialog.path = dir.display().to_string();
                    }
                });
                if let Some(e) = &dialog.error {
                    ui.add_space(spacing::SM);
                    ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
                }
                ui.add_space(spacing::MD);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let enabled = !dialog.path.trim().is_empty();
                    if ui
                        .add_enabled(enabled, egui::Button::new("Import"))
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
            if modal.should_close() {
                close = true;
            }
            if submit {
                let path = PathBuf::from(dialog.path.trim());
                match self.model.import_project(&path) {
                    Ok(p) => {
                        self.notifications
                            .push(Tone::Success, format!("Imported \"{}\"", p.name()));
                        self.import = None;
                    }
                    Err(e) => {
                        if let Some(d) = &mut self.import {
                            d.error = Some(e);
                        }
                    }
                }
            } else if close {
                self.import = None;
            }
        }

        if let Some(dialog) = &mut self.rename {
            let mut close = false;
            let mut submit = false;
            let modal = egui::Modal::new(egui::Id::new("rename-project")).show(ctx, |ui| {
                ui.set_width(400.0);
                widgets::title(ui, "Rename project");
                ui.label(
                    RichText::new("Changes the display name. The folder is not renamed.")
                        .color(palette::TEXT_MUTED),
                );
                ui.add_space(spacing::SM);
                let r = ui
                    .add(egui::TextEdit::singleline(&mut dialog.name).desired_width(f32::INFINITY));
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if let Some(e) = &dialog.error {
                    ui.add(egui::Label::new(RichText::new(e).color(palette::ERROR)).wrap());
                }
                ui.add_space(spacing::MD);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::primary_button(ui, "Rename").clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
            if modal.should_close() {
                close = true;
            }
            if submit {
                let (path, name) = (dialog.path.clone(), dialog.name.clone());
                match self.model.rename_project(&path, &name) {
                    Ok(()) => {
                        self.rename = None;
                        self.notifications.push(Tone::Success, "Project renamed");
                    }
                    Err(e) => {
                        if let Some(d) = &mut self.rename {
                            d.error = Some(e);
                        }
                    }
                }
            } else if close {
                self.rename = None;
            }
        }

        if let Some((path, dialog)) = &self.remove {
            match dialog.show(ctx) {
                DialogResult::Open => {}
                DialogResult::Cancelled => self.remove = None,
                DialogResult::Confirmed => {
                    let path = path.clone();
                    self.remove = None;
                    match self.model.remove_project(&path) {
                        Ok(()) => self
                            .notifications
                            .push(Tone::Neutral, "Removed from the list (files kept)"),
                        Err(e) => self.fail("Could not remove the project from the list", e),
                    }
                }
            }
        }

        if let Some(dialog) = &self.reset_registry {
            match dialog.show(ctx) {
                DialogResult::Open => {}
                DialogResult::Cancelled => self.reset_registry = None,
                DialogResult::Confirmed => {
                    self.reset_registry = None;
                    match self.model.reset_registry() {
                        Ok(()) => self.notifications.push(Tone::Success, "Project list reset"),
                        Err(e) => self.fail("Could not reset the project list", e),
                    }
                }
            }
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn relative_time(now: u64, then: u64) -> String {
    if then == 0 {
        return "never".to_string();
    }
    let secs = now.saturating_sub(then);
    match secs {
        0..60 => "just now".to_string(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86400 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86400),
    }
}

fn project_label(model: &HubModel, path: &Path) -> String {
    model
        .registry
        .projects
        .iter()
        .find(|p| p.path == path)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| path.display().to_string())
}

fn project_row(ui: &mut Ui, row: &ProjectRow, actions: &mut Vec<Action>) {
    let path = row.known.path.clone();
    let ok = matches!(row.status, RowStatus::Ok { .. });
    egui::Frame::new()
        .fill(palette::BG_RAISED)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(egui::CornerRadius::same(vulpes_ui::theme::RADIUS))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&row.known.name).strong().size(15.0));
                        match &row.status {
                            RowStatus::Ok { assets } => {
                                let label = if *assets == 1 { "1 asset".to_string() } else { format!("{assets} assets") };
                                widgets::badge(ui, &label, Tone::Neutral);
                            }
                            RowStatus::Missing => {
                                widgets::badge(ui, "folder missing", Tone::Error);
                            }
                            RowStatus::Broken(_) => {
                                widgets::badge(ui, "cannot be opened", Tone::Error);
                            }
                        }
                    });
                    ui.label(
                        RichText::new(path.display().to_string())
                            .monospace()
                            .small()
                            .color(palette::TEXT_FAINT),
                    );
                    if let RowStatus::Broken(e) = &row.status {
                        ui.add(egui::Label::new(RichText::new(e).small().color(palette::ERROR)).wrap());
                    }
                    if row.status == RowStatus::Missing {
                        ui.label(
                            RichText::new("The folder was moved or deleted. Remove it from the list, or import it from its new location.")
                                .small()
                                .color(palette::TEXT_MUTED),
                        );
                    }
                    let now = unix_now();
                    ui.label(
                        RichText::new(format!("Last opened {}", relative_time(now, row.known.last_opened)))
                            .small()
                            .color(palette::TEXT_FAINT),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button("More", |ui| {
                        if ui
                            .add_enabled(ok, egui::Button::new("Open with Material Studio"))
                            .clicked()
                        {
                            actions.push(Action::Open(AppId::MaterialStudio, path.clone()));
                            ui.close();
                        }
                        if ui
                            .add_enabled(path.is_dir(), egui::Button::new("Show in file manager"))
                            .clicked()
                        {
                            actions.push(Action::Reveal(path.clone()));
                            ui.close();
                        }
                        if ui.add_enabled(ok, egui::Button::new("Rename…")).clicked() {
                            actions.push(Action::StartRename(path.clone(), row.known.name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Remove from list…").clicked() {
                            actions.push(Action::AskRemove(path.clone(), row.known.name.clone()));
                            ui.close();
                        }
                    });
                    if ok && widgets::primary_button(ui, "Open").on_hover_text("Open in Vulpes Editor").clicked() {
                        actions.push(Action::Open(AppId::Editor, path.clone()));
                    }
                });
            });
        });
    ui.add_space(spacing::XS);
}

impl eframe::App for HubApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        vulpes_ui::shell::clear_color()
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Re-check projects when the window regains focus (another tool may
        // have created, renamed or moved projects) and periodically.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if (focused && !self.was_focused) || self.last_refresh.elapsed() > Duration::from_secs(30) {
            self.apply(Action::Refresh);
        }
        self.was_focused = focused;

        let mut actions = self.shortcuts(&ctx);

        egui::Panel::left("hub-nav")
            .exact_size(190.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(palette::BG_APP)
                    .inner_margin(egui::Margin::symmetric(8, 8)),
            )
            .show(ui, |ui| self.nav(ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette::BG_PANEL)
                    .inner_margin(egui::Margin::same(spacing::XL as i8)),
            )
            .show(ui, |ui| {
                if let Some(e) = self.model.registry_error.clone() {
                    widgets::callout(
                        ui,
                        Tone::Error,
                        "The project list could not be read",
                        &format!("{e}\nYour projects are safe. Go to Settings → Recovery to reset the list."),
                    );
                    ui.add_space(spacing::SM);
                }
                if let Some((title, message)) = self.error.clone()
                    && widgets::banner(ui, Tone::Error, &title, &message)
                {
                    self.error = None;
                }
                match self.view {
                    View::Home => self.home(ui, &mut actions),
                    View::Projects => self.projects(ui, &mut actions),
                    View::Applications => self.applications(ui, &mut actions),
                    View::RecentWork => self.recent(ui, &mut actions),
                    View::Settings => self.settings(ui),
                }
            });

        for action in actions {
            self.apply(action);
        }
        self.dialogs(&ctx);
        self.notifications.show(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_app::AppDirs;

    /// Renders each Hub view headlessly and saves screenshots to
    /// `target/screenshots/hub-*.png` for visual inspection.
    #[test]
    fn screenshots_of_every_view() {
        let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip("hub screenshots") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let mut model = HubModel::load(AppDirs::under(&dir.path().join("home")));
        model.settings.default_project_location = dir.path().join("Vulpes Projects");
        let p = model.create_project("Orbital Station", dir.path()).unwrap();
        vulpes_core::ops::create_material(&p, None, "Hull Paint").unwrap();
        model.create_project("Desert Racer", dir.path()).unwrap();
        let gone = model.create_project("Old Prototype", dir.path()).unwrap();
        std::fs::remove_dir_all(gone.root()).unwrap();
        model.refresh();

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1080.0, 700.0))
            .wgpu()
            .build_eframe(|cc| HubApp::new(cc, model));
        for view in View::ALL {
            harness.state_mut().view = view;
            harness.run_steps(4);
            let image = harness.render().expect("render hub");
            let name = format!("hub-{}", view.label().to_lowercase().replace(' ', "-"));
            image
                .save(vulpes_ui::testing::screenshot_path(&name))
                .unwrap();
        }
        harness.state_mut().view = View::Projects;
        harness.state_mut().apply(Action::NewProject);
        harness.run_steps(4);
        let image = harness.render().expect("render dialog");
        image
            .save(vulpes_ui::testing::screenshot_path(
                "hub-new-project-dialog",
            ))
            .unwrap();
    }

    #[test]
    fn relative_times() {
        assert_eq!(relative_time(100, 0), "never");
        assert_eq!(relative_time(100, 90), "just now");
        assert_eq!(relative_time(4000, 100), "1 h ago");
        assert_eq!(relative_time(1000, 100), "15 min ago");
        assert_eq!(relative_time(300_000, 100), "3 days ago");
    }
}
