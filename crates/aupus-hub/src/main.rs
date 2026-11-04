//! Aupus Hub — the launcher and project manager of the Aupus ecosystem.

mod app;
mod model;

use aupus_app::launch::AppId;
use aupus_app::{AppDirs, logging};
use clap::Parser;

/// Aupus Hub: discover, create and open Aupus projects, and launch the
/// Aupus applications.
#[derive(Debug, Parser)]
#[command(name = "aupus-hub", version, about)]
struct Cli {}

fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    let dirs = AppDirs::detect();
    let _logging = logging::init(AppId::Hub, &dirs);
    let model = model::HubModel::load(dirs);
    let options = aupus_ui::shell::native_options(
        "Aupus Hub",
        AppId::Hub.executable_stem(),
        [1080.0, 700.0],
        [760.0, 480.0],
    );
    eframe::run_native(
        "Aupus Hub",
        options,
        Box::new(|cc| Ok(Box::new(app::HubApp::new(cc, model)))),
    )
    .map_err(|e| anyhow::anyhow!("Aupus Hub could not start its window: {e}"))?;
    Ok(())
}
