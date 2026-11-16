# ADR 0001 — Rust and a single Cargo workspace

Status: Accepted (fixed by the owner, master prompt §0.2)

## Context

Vulpes is a long-term, cross-platform 3D engine developed by a solo owner
with an AI implementation agent. The toolchain must be reproducible on
Linux, Windows and macOS with minimal setup friction, and must make
cross-platform CI cheap.

## Decision

- Rust, stable toolchain, edition 2024.
- One Cargo workspace; all crates live under `crates/`.
- `Cargo.lock` is committed (the workspace ships binaries).
- Errors: `thiserror` in libraries, `anyhow` only at application
  boundaries (binaries).
- Logging/diagnostics: `tracing` + `tracing-subscriber`.
- Math: `glam`. Serialization: `serde`. CLI: `clap`. File watching:
  `notify`. OS paths: `directories`. Images: `image`. Mesh import:
  `gltf` (when needed).

## Alternatives considered

- **C++ with Vulkan and Qt or Dear ImGui.** Mature engine ecosystem, but
  CMake and dependency management create heavy friction for agent-driven
  development and cross-platform builds; Qt adds LGPL obligations.
- **Building on an existing engine (Bevy, Godot, …).** Faster early
  results, but subordinates Vulpes's architecture, data model and release
  cadence to another project. Vulpes is its own engine on low-level
  libraries; focused libraries (physics, audio) may be adopted later via
  ADRs.
- **Web-based UI (Tauri/Electron).** Good UI tooling, but splits the stack
  and complicates sharing GPU viewports with the native renderer.

## Consequences

- `cargo build/test/clippy/fmt` are the only build tools needed.
- Compile times for wgpu/egui are significant; dev profile optimizes
  dependencies (`opt-level = 2`) to keep the GUI usable in debug builds.
