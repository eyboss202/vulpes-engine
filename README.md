<p align="center">
  <img src="crates/vulpes-ui/assets/logo/vulpes-logo-256.png" width="128" height="128" alt="Vulpes Engine logo">
</p>

# Vulpes Engine

> **Status: early development (pre-alpha).** Vulpes is not ready for
> making games. Formats, APIs and applications change without notice.

Vulpes Engine is an open-source, cross-platform 3D game-development
ecosystem written in Rust:

- **Vulpes Hub** — launcher and project manager.
- **Vulpes Editor** — the integrated editor for whole projects.
- **Material Studio** — a focused tool for PBR materials, launchable on
  its own or from the Hub/Editor.
- **`vulpes` CLI** — the same project operations for scripts and
  automation.

All tools share one project model on disk. AI is never required.

## What works today

Stage 1 (ecosystem foundation) is implemented and awaiting verification:

- Create, import and manage projects in the Hub or with the CLI.
- Create and edit PBR materials (glTF 2.0 metallic-roughness) with a
  live wgpu preview, textures, undo/redo and atomic saves — in Material
  Studio or in the Editor's inspector.
- Open a material from the Editor in Material Studio; saves appear in
  the Editor automatically, and two tools never silently overwrite each
  other (locks, conflict prompts).
- Stage 2 (in progress): import glTF meshes, build scenes in the Editor
  (hierarchy, gizmos, materials, lights, cameras), and run them in Vulpes
  Player to look around as a player would.
- Stage 3 (in progress): shadows, point and spot lights, a sky
  environment with an exposure control, project input actions
  (`input.toml`) that the player's controls follow, editable in the
  Editor or with `vulpes input`, and rigid-body physics: give objects a
  rigid body and colliders in the Editor, and they fall and collide in
  Vulpes Player. F3 in the player shows a performance overlay (frame
  rate, frame and CPU times, what was drawn).

There is no game logic, scripting, audio or game export yet: the player
shows a scene, simulates its physics and lets you fly around it. See
[`docs/STAGE_1_REPORT.md`](docs/STAGE_1_REPORT.md) and
[`docs/STAGE_2_REPORT.md`](docs/STAGE_2_REPORT.md) for the evidence,
[`docs/STATUS.md`](docs/STATUS.md) for the precise current state and
[`docs/KNOWN_LIMITATIONS.md`](docs/KNOWN_LIMITATIONS.md) for what is
missing.

## Platform status

| Platform | Status |
|---|---|
| Linux | builds and passes tests in CI (manual verification pending) |
| Windows | builds and passes tests in CI (manual verification pending) |
| macOS | builds and passes tests in CI (manual verification pending) |

Status labels follow the evidence: *verified* (manually tested by the
maintainer), *builds and passes tests in CI*, or *untested*.

## Building

Prerequisites:

- Rust stable via <https://rustup.rs>.
- Linux GUI apps: X11/Wayland and Vulkan (or GL) runtime libraries. On
  Debian/Ubuntu: `sudo apt install libxkbcommon-dev libwayland-dev
  libvulkan1 mesa-vulkan-drivers`.

```sh
cargo build --workspace
cargo test --workspace
```

## Running

The `vulpes` CLI (see [`docs/CLI.md`](docs/CLI.md)):

```sh
cargo run -p vulpes-cli -- new "My Game"
cargo run -p vulpes-cli -- material new "Red Brick" --project "My Game"
cargo run -p vulpes-cli -- validate --project "My Game"
```

Vulpes Hub (launcher and project manager):

```sh
cargo build --workspace
./target/debug/vulpes-hub
```

The Hub starts the other applications from the same folder as its own
executable (`target/debug` when built from source).

Vulpes Editor (dockable workspace: assets, 3D viewport, inspector,
problems, log; opens the selected material in Material Studio):

```sh
./target/debug/vulpes-editor --project "My Game"
```

Vulpes Player runs a saved scene full-window (the Editor's **Run ▶**, F5,
starts it for the open scene):

```sh
./target/debug/vulpes-player --project "My Game" --asset <scene-uuid>
```

Material Studio (PBR material editor with a live 3D preview) can also be
started on its own — without arguments it shows a project picker:

```sh
./target/debug/vulpes-material-studio
./target/debug/vulpes-material-studio --project "My Game"
./target/debug/vulpes-material-studio --project "My Game" --asset <material-uuid>
```

`vulpes assets --project "My Game"` lists material ids.

## Documentation

- [Product vision](docs/PRODUCT_VISION.md) ·
  [Roadmap](docs/ROADMAP.md) ·
  [Architecture](docs/ARCHITECTURE.md) ·
  [Decisions (ADRs)](docs/decisions/) ·
  [Known limitations](docs/KNOWN_LIMITATIONS.md)
- [Contributing](CONTRIBUTING.md) ·
  [Code of conduct](CODE_OF_CONDUCT.md) ·
  [Security](SECURITY.md) ·
  [Third-party notices](THIRD_PARTY_NOTICES.md)

## Privacy

Vulpes applications collect **no telemetry**.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms
or conditions.

The code license does not grant any rights to the "Vulpes" name or
logo.
