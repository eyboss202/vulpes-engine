//! Aupus Player — runs a scene full-window (ADR 0013).

mod app;
mod model;

use aupus_app::launch::{AppId, LaunchArgs};
use aupus_app::settings::Settings;
use aupus_app::{AppDirs, logging};
use clap::Parser;

/// Aupus Player: run a scene as a player would see it.
///
/// Usually started by the Editor's Run action:
/// `aupus-player --project <PATH> --asset <SCENE-UUID>`.
#[derive(Debug, Parser)]
#[command(name = "aupus-player", version, about)]
struct Cli {
    #[command(flatten)]
    launch: LaunchArgs,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let dirs = AppDirs::detect();
    let _logging = logging::init(AppId::Player, &dirs);
    let ui_scale = Settings::load(&dirs).map(|s| s.ui_scale).unwrap_or(1.0);
    let options = aupus_ui::shell::native_options(
        "Aupus Player",
        AppId::Player.executable_stem(),
        [1280.0, 720.0],
        [480.0, 320.0],
    );
    eframe::run_native(
        "Aupus Player",
        options,
        Box::new(move |cc| Ok(Box::new(app::PlayerApp::new(cc, cli.launch, ui_scale)))),
    )
    .map_err(|e| anyhow::anyhow!("Aupus Player could not start its window: {e}"))?;
    Ok(())
}
