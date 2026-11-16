//! The "open a project" start screen shared by the Editor and Material
//! Studio when they are started without `--project`.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};

use crate::theme::{palette, spacing};
use crate::widgets;

/// A project known to Vulpes Hub.
#[derive(Debug, Clone, Copy)]
pub struct KnownProject<'a> {
    /// Display name.
    pub name: &'a str,
    /// Project folder.
    pub path: &'a Path,
    /// Whether the folder exists and holds a readable project.
    pub available: bool,
}

/// Draws the picker: a folder field (typed or browsed) and the Hub's
/// project list. Returns the folder the user chose to open.
pub fn project_picker(
    ui: &mut Ui,
    path_input: &mut String,
    projects: &[KnownProject<'_>],
) -> Option<PathBuf> {
    let mut chosen = None;
    widgets::section_header(ui, "Open a project");
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(path_input)
                .hint_text("Project folder")
                .desired_width(420.0),
        );
        if ui.button("Browse…").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            *path_input = dir.display().to_string();
        }
        let has_input = !path_input.trim().is_empty();
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui
            .add_enabled(has_input, egui::Button::new("Open"))
            .clicked()
            || enter)
            && has_input
        {
            chosen = Some(PathBuf::from(path_input.trim()));
        }
    });
    ui.add_space(spacing::LG);
    widgets::section_header(ui, "Projects from Vulpes Hub");
    if projects.is_empty() {
        ui.label(
            RichText::new("No projects yet. Create one in Vulpes Hub or with `vulpes new`.")
                .color(palette::TEXT_MUTED),
        );
    }
    for known in projects {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    known.available,
                    egui::Button::new(RichText::new(known.name).strong()),
                )
                .on_disabled_hover_text("The project folder is missing or cannot be opened.")
                .clicked()
            {
                chosen = Some(known.path.to_path_buf());
            }
            ui.label(
                RichText::new(known.path.display().to_string())
                    .monospace()
                    .small()
                    .color(palette::TEXT_FAINT),
            );
        });
    }
    chosen
}
