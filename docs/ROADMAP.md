# Vulpes Engine — Roadmap

Stages are a prioritization guide, not a claim that future features
exist. See `docs/STATUS.md` for what is actually done.

## Stage 1 — Ecosystem foundation

Increments (master prompt §0.8). All eight are implemented; Stage 1 is
complete once CI has run and the owner has confirmed the manual tests
(`docs/STAGE_1_REPORT.md`).

1. Repository foundation: workspace, docs, ADRs, CI, licenses, community
   files.
2. `vulpes-core`: project manifest, asset UUIDs, material model,
   validation, atomic save, locks, change detection.
3. `vulpes` CLI: create, info, list assets, validate (`--json`).
4. `vulpes-ui`: Technical Studio theme and shared widgets.
5. Vulpes Hub: project list, create/import/open, remove from list,
   launch Editor and Material Studio, settings, log location.
6. `vulpes-render` + Material Studio: real wgpu PBR preview, property
   editing, textures, undo/redo, atomic save.
7. Vulpes Editor: dockable workspace (asset browser, inspector, viewport,
   log), launch Material Studio, file watching and conflict handling.
8. End-to-end verification and Stage 1 report.

## Stage 2 — Core editor workflows

Scene/world editing, entities and components, asset import pipeline
(glTF meshes), material assignment, play/test workflow, project
settings, undo/redo and recovery improvements.

Implemented in increments 9–16 (awaiting owner verification, see
`docs/STAGE_2_REPORT.md`): 9 mesh assets (glTF import), 10 scene model,
11 scene rendering, 12 scene editing, 13 project settings and crash
recovery, 14 transform gizmos, 15 Vulpes Player, 16 asset management.

## Stage 3 — Engine capabilities

Rendering (shadows, image-based lighting, post-processing, configurable
pipelines and quality settings), physics, animation, audio, input,
scripting (language choice reserved for the owner), UI, profiling,
build and packaging.

## Stage 4 — Ecosystem expansion

Further focused applications where there is a clear benefit (Animation
Studio, Asset Studio, Audio Studio, …); plugin/extension model.

## Stage 5 — Automation and advanced production

Stable automation API, optional MCP/agent integration with explicit
permissions, advanced graphics and performance workflows, more
export targets.

## Planned differentiators

Ideas that build on what sets Vulpes apart (text assets with UUIDs,
tools as separate processes over a shared filesystem, Rust, Rapier).
Added at the owner's request (2026-12-07). They are plans, not
features: each one is built as its own increment and listed in
`docs/STATUS.md` when it starts. Items marked (§0.9) touch a decision
reserved for the owner and wait for it.

Cross-cutting goals for every increment: **performance** (measure before
and after, no per-frame allocations in hot paths, optimized release
builds) and **security** (all project and imported files are untrusted
input: bounded memory and time, no path escapes, no `unsafe` code).

### Architecture-driven

- **D1 — Deterministic simulation and replays.** Record only inputs;
  replay any session bit-exactly; scrub, rewind and branch play sessions
  in the Editor. Bug reports become small replay files. Foundation for
  automated game tests (D12), playtest heatmaps (D13) and, later,
  rollback networking (§0.9). Decide before scripting exists.
- **D2 — Semantic scene diff and merge.** `vulpes scene diff` / `merge`
  by entity UUID, usable as Git diff and merge drivers; visual diff in
  the Editor (ghosted changes between two commits).
- **D3 — Keep simulation results.** "Settle physics" in the Editor
  (drop objects and keep where they come to rest, one undo step); later,
  bring a running Player's state back into the scene.
- **D4 — Studios as processes (§0.9 plugin model).** A `vulpes-studio-sdk`
  crate so third parties write focused tools in any language that read
  and write the shared format; a crash cannot take the Editor down.
- **D5 — Agent changes as proposals (Stage 5, §6.3).** Operations
  requested through the optional automation interface appear as
  reviewable proposals (ghosted objects, inspector diff) that the user
  accepts or rejects; each accepted proposal is one undo step, with an
  audit log.

### Market bets

- **D6 — Asset provenance and license checks.** Per-asset source,
  author, license and "AI-generated" flag; `vulpes credits` generates a
  credits list; builds fail on incompatible licenses.
- **D7 — Gaussian splats as an asset type** next to meshes (captured
  real-world environments), rendered with wgpu compute.
- **D8 — Performance budgets and zero shader stutter.** Target hardware
  profiles, per-scene budgets checked by the CLI/CI, live per-object cost
  in the Editor; all render pipelines created ahead of time.
- **D9 — Accessibility linter.** Colour-blindness simulation in the
  viewport, text contrast, photosensitive-flash detection on recorded
  frames, warnings for actions without a rebinding.
- **D10 — Web export (§0.9 export targets).** WebGPU/WASM builds of the
  Player.

### Small features, large impact

- **D11 — "Why is this dark?"** Click a pixel in the viewport to see its
  lighting breakdown (each light, shadow factor, ambient, exposure,
  inverted normals).
- **D12 — Game tests as software tests.** `vulpes test` runs headless
  scenarios with assertions and golden screenshots.
- **D13 — Local playtest heatmaps** from replay files testers choose to
  send (no telemetry).
- **D14 — Material from a photo** in Material Studio (de-lit albedo,
  estimated normal and roughness).

## Known future work (not scheduled)

- **Node-based material/shader graph** for Material Studio (explicitly
  out of scope for Stage 1).
- Image-based lighting in previews.
- UUID metadata for image files so texture references survive renames.
- Hub version management ("Downloads/Versions" section) once more than
  one installed version can exist.
