//! Vulpes Hub — the launcher and project manager of the Vulpes ecosystem.

mod app;
mod model;

use clap::Parser;
use vulpes_app::launch::AppId;
use vulpes_app::{AppDirs, logging};

/// Vulpes Hub: discover, create and open Vulpes projects, and launch the
/// Vulpes applications.
#[derive(Debug, Parser)]
#[command(name = "vulpes-hub", version, about)]
struct Cli {}

fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    let dirs = AppDirs::detect();
    let _logging = logging::init(AppId::Hub, &dirs);
    let model = model::HubModel::load(dirs);
    let options = vulpes_ui::shell::native_options(
        "Vulpes Hub",
        AppId::Hub.executable_stem(),
        [1080.0, 700.0],
        [760.0, 480.0],
    );
    eframe::run_native(
        "Vulpes Hub",
        options,
        Box::new(|cc| Ok(Box::new(app::HubApp::new(cc, model)))),
    )
    .map_err(|e| anyhow::anyhow!("Vulpes Hub could not start its window: {e}"))?;
    Ok(())
}
