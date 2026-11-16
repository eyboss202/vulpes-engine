# Stage 2 Report — Core editor workflows

Status: **implemented, awaiting owner verification** (like Stage 1: CI
has not run yet and the manual tests in `docs/MANUAL_TESTS.md` have not
been confirmed by the owner).

Stage 2 (master prompt §10) asks to expand the Editor with real,
integrated workflows. Increments 9–16 cover every item:

| Stage 2 item | What exists | Evidence |
|---|---|---|
| Scene/world editing | Scene assets (ADR 0012); Editor Hierarchy with drag-to-reparent, add/duplicate/delete; scene view with orbit/pan/zoom, Frame, click-to-select and outline; move/rotate/scale gizmos (W/E/R) | `vulpes-core::scene` tests (hierarchy, reparent keeping world transform, cycles); Editor model tests (`scene_editing_lifecycle`, locks, reload); gizmo math tests; screenshots `editor-scene.png`; MANUAL_TESTS S1–S14, G1–G6 |
| Object/component workflows | Entities with transform plus mesh renderer, directional light and camera components; entity inspector with add/remove component | Scene and validation tests; CLI `scene show`; MANUAL_TESTS S4–S8, P1 |
| Asset browser and import pipeline | glTF 2.0 import (.glb/.gltf with buffers, ADR 0011); primitives generated as mesh assets; scenes/materials/meshes in Assets; rename, delete to trash, references; CLI equivalents | `mesh` and `ops` tests (import, bad files rejected, rename/delete/refs); CLI e2e tests; MANUAL_TESTS M1–M7, AM1–AM8 |
| Material assignment and preview | Material picker per object, drag a material onto an object, "Edit" jumps to the material; unsaved material edits shown live in the scene; previews on project meshes | `SceneRenderer` tests (two materials, unsaved override); Editor `assign_material` test; MANUAL_TESTS S5, AM6, M4–M5 |
| Play/test workflow | `vulpes-player` process (ADR 0013): Run ▶ (F5) saves and launches it; starts at the first camera; free-fly controls; reloads on save | Player model tests and screenshot; Editor `run_scene` test with a fake launcher; MANUAL_TESTS P1–P7 |
| Project settings | Project panel: rename, default scene (opened automatically), folder, id, format; `vulpes info` shows it | Core and Editor tests; MANUAL_TESTS R1–R2 |
| Undo/redo and save/recovery improvements | Generic `AssetDocument<T>` gives scenes the same undo, locks, reload/conflict handling as materials; one undo step per drag; crash recovery of unsaved edits every 30 s in Editor and Material Studio | `document` tests (`scene_documents_share_the_same_machinery`, `unsaved_edits_survive_a_crash`); Studio and Editor recovery tests; MANUAL_TESTS R3–R5 |

## Numbers

- 191 automated tests (workspace), including headless GPU rendering and
  screenshot tests that skip with a message when no GPU adapter exists.
- A clean copy of the tree builds and passes the tests with `--locked`
  following the README (Linux).
- New dependencies: `gltf` 1.4 and `base64` 0.22 (MIT OR Apache-2.0),
  accepted by `cargo deny`.

## What the owner needs to do

1. Commit the pending increments (`docs/STATUS.md` → Ready to commit).
2. Push to GitHub so CI runs on Linux, Windows and macOS.
3. Run the Stage 2 sections of `docs/MANUAL_TESTS.md` (M, S, G, R, P,
   AM) on Linux and record the result.

## Known limitations

See `docs/KNOWN_LIMITATIONS.md`. The most visible: one material slot per
mesh; only directional lights; no shadows or environment lighting; no
gizmo snapping; lights and cameras have no icon in the scene view; the
player has no game logic, physics, audio or scripting.

## Next: Stage 3 — engine capabilities

Stage 3 (rendering quality, physics, animation, audio, input, scripting,
build and packaging) contains decisions reserved for the owner
(master prompt §0.9): the game **scripting language**, **export
targets**, the **plugin ABI** and **networking**. Work that does not
depend on them (shadows, image-based lighting, input mapping, an asset
cache) can start first.
