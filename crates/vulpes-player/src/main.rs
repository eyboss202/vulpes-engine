//! Vulpes Player — runs a scene full-window (ADR 0013).

mod app;
mod model;
mod stats;

use clap::Parser;
use vulpes_app::launch::{AppId, LaunchArgs};
use vulpes_app::settings::Settings;
use vulpes_app::{AppDirs, logging};

/// Vulpes Player: run a scene as a player would see it.
///
/// Usually started by the Editor's Run action:
/// `vulpes-player --project <PATH> --asset <SCENE-UUID>`.
#[derive(Debug, Parser)]
#[command(name = "vulpes-player", version, about)]
struct Cli {
    #[command(flatten)]
    launch: LaunchArgs,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let dirs = AppDirs::detect();
    let _logging = logging::init(AppId::Player, &dirs);
    let ui_scale = Settings::load(&dirs).map(|s| s.ui_scale).unwrap_or(1.0);
    let options = vulpes_ui::shell::native_options(
        "Vulpes Player",
        AppId::Player.executable_stem(),
        [1280.0, 720.0],
        [480.0, 320.0],
    );
    eframe::run_native(
        "Vulpes Player",
        options,
        Box::new(move |cc| Ok(Box::new(app::PlayerApp::new(cc, cli.launch, ui_scale)))),
    )
    .map_err(|e| anyhow::anyhow!("Vulpes Player could not start its window: {e}"))?;
    Ok(())
}
