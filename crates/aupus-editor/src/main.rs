//! Aupus Editor — the integrated editor for whole projects.

mod app;
mod model;
#[cfg(test)]
mod test_support;

use aupus_app::launch::{AppId, LaunchArgs, SystemLauncher};
use aupus_app::settings::Settings;
use aupus_app::{AppDirs, logging};
use clap::Parser;

/// Aupus Editor: open a project and work on its assets.
///
/// Without arguments it shows a project picker.
#[derive(Debug, Parser)]
#[command(name = "aupus-editor", version, about)]
struct Cli {
    #[command(flatten)]
    launch: LaunchArgs,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let dirs = AppDirs::detect();
    let logging = logging::init(AppId::Editor, &dirs);
    let ui_scale = Settings::load(&dirs).map(|s| s.ui_scale).unwrap_or(1.0);
    let model = model::EditorModel::new(dirs);
    let options = aupus_ui::shell::native_options(
        "Aupus Editor",
        AppId::Editor.executable_stem(),
        [1440.0, 900.0],
        [960.0, 600.0],
    );
    let log_buffer = logging.buffer.clone();
    eframe::run_native(
        "Aupus Editor",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::EditorApp::new(
                cc,
                model,
                Box::new(SystemLauncher),
                log_buffer,
                cli.launch,
                ui_scale,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Aupus Editor could not start its window: {e}"))?;
    drop(logging);
    Ok(())
}
