# Architecture Decision Records

Each significant technical or product decision is recorded here as a
numbered ADR. ADRs are append-only: to change a decision, write a new ADR
that supersedes the old one and update the old one's status.

Format: Context → Decision → Alternatives considered → Consequences.

| # | Title | Status |
|---|---|---|
| [0001](0001-language-rust.md) | Rust and a single Cargo workspace | Accepted |
| [0002](0002-graphics-and-ui-stack.md) | wgpu, eframe/egui and egui_dock | Accepted |
| [0003](0003-license-and-open-source.md) | MIT OR Apache-2.0, public repository | Accepted |
| [0004](0004-process-model.md) | Separate executables over shared crates, filesystem as shared data | Accepted |
| [0005](0005-project-and-asset-format-v0.md) | Project and asset format v0 (TOML) | Accepted |
| [0006](0006-crate-layout.md) | Crate layout and boundaries | Accepted |
| [0007](0007-documentation-layout.md) | Documentation layout | Accepted |
| [0008](0008-os-directories.md) | OS directories without the `directories` crate | Accepted |
| [0009](0009-technical-studio-theme.md) | Technical Studio theme and bundled fonts | Accepted |
| [0010](0010-lock-hand-off-editor-to-studio.md) | Lock hand-off when the Editor opens a material in Material Studio | Accepted |
| [0011](0011-mesh-assets.md) | Mesh assets: imported glTF files with a TOML descriptor | Accepted |
| [0012](0012-scene-format.md) | Scene assets: a flat list of entities in TOML | Accepted |
| [0013](0013-scene-player.md) | Running scenes in a separate `vulpes-player` process; camera component | Accepted |
| [0014](0014-punctual-lights.md) | Point and spot lights in scenes | Accepted |
| [0015](0015-input-actions.md) | Input actions in `input.toml` | Accepted |
| [0016](0016-rigid-body-physics.md) | Rigid-body physics with Rapier | Accepted |
