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

## Known future work (not scheduled)

- **Node-based material/shader graph** for Material Studio (explicitly
  out of scope for Stage 1).
- Image-based lighting in previews.
- UUID metadata for image files so texture references survive renames.
- Hub version management ("Downloads/Versions" section) once more than
  one installed version can exist.
