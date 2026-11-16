//! Helpers for GUI tests that render screenshots headlessly.
//!
//! Rendering tests need a wgpu adapter. On machines without a GPU, a
//! software adapter (e.g. lavapipe on Linux) works; when no adapter exists
//! at all, tests skip with an explicit message instead of failing.

use std::path::PathBuf;

use eframe::wgpu;

/// Returns `true` if any wgpu adapter (hardware or software) is available.
/// Prints an explicit skip message otherwise.
pub fn gpu_available_or_skip(test: &str) -> bool {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    if adapters.is_empty() {
        eprintln!(
            "SKIPPED {test}: no wgpu adapter available (install a software Vulkan driver such as lavapipe to run it)"
        );
        false
    } else {
        true
    }
}

/// Where tests write screenshots for the owner to inspect:
/// `<workspace>/target/screenshots/<name>.png` (not version-controlled).
pub fn screenshot_path(name: &str) -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let dir = target.join("screenshots");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{name}.png"))
}
