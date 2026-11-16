//! Material Studio — the focused Vulpes tool for PBR materials.

mod app;
mod model;

use clap::Parser;
use vulpes_app::launch::{AppId, LaunchArgs};
use vulpes_app::settings::Settings;
use vulpes_app::{AppDirs, logging};

/// Material Studio: create and edit PBR materials in a Vulpes project.
///
/// Without arguments it shows a project picker.
#[derive(Debug, Parser)]
#[command(name = "vulpes-material-studio", version, about)]
struct Cli {
    #[command(flatten)]
    launch: LaunchArgs,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let dirs = AppDirs::detect();
    let _logging = logging::init(AppId::MaterialStudio, &dirs);
    let ui_scale = Settings::load(&dirs).map(|s| s.ui_scale).unwrap_or(1.0);
    let studio = model::Studio::new(dirs);
    let options = vulpes_ui::shell::native_options(
        "Material Studio",
        AppId::MaterialStudio.executable_stem(),
        [1320.0, 820.0],
        [900.0, 560.0],
    );
    eframe::run_native(
        "Material Studio",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::StudioApp::new(
                cc, studio, cli.launch, ui_scale,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Material Studio could not start its window: {e}"))?;
    Ok(())
}
