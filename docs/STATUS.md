# Aupus Engine — Status

Current stage: **Stage 3 — Engine capabilities** (pre-alpha). Stages 1 and 2 implemented, awaiting owner verification (`docs/STAGE_1_REPORT.md`, `docs/STAGE_2_REPORT.md`).

Increment order follows `docs/MASTER_PROMPT.md` §0.8.

## Done (verified)

- Increment 1 — repository foundation (checks green; awaiting owner commit).
  - `AUPUS_MASTER_PROMPT.md` moved to `docs/MASTER_PROMPT.md`.
  - Stack versions: egui_dock 0.21 needs egui 0.36 → eframe/egui/egui-wgpu 0.36, wgpu 30 (ADR 0002).
  - Owner decisions (2026-11-03): copyright `eyboss202`; CoC contact via GitHub profile;
    continue increments without waiting for commits; don't ask questions.
- Increment 2 — `aupus-core` (50 tests incl. data-level Scenario C/D journey; awaiting owner commit).
  - Locks use hard-link-into-place for atomic create; PID liveness via sysinfo
    (pid + start time); if the process table can't be read, locks are kept.
  - Asset DB rescans reread and hash every asset file (fine for Stage 1).
- Increment 3 — `aupus-app` + `aupus` CLI (checks green; awaiting owner commit).
  - `directories` dropped: its tree pulls `option-ext` (MPL-2.0) → own
    implementation in `aupus-app::dirs` (ADR 0008).
  - CLI exit codes 0/1/2/3, `--json`, project discovery upward (docs/CLI.md).
- Increment 4 — `aupus-ui` theme + widgets (7 tests incl. WCAG contrast; awaiting owner commit).
  - egui 0.36 API: `App::ui(&mut self, ui, frame)`, `egui::Panel::top/left(...)`,
    `CentralPanel::show(ui, ..)`, `Context::run_ui`; headless tests must
    `out.textures_delta.clear()`.
  - egui default fonts rejected (Ubuntu Font License) → bundled Inter + JetBrains Mono (OFL).
  - cargo-deny: `unmaintained = "workspace"` (transitive `paste`, `zbus_names` notices).
- Increment 5 — Aupus Hub (model tests + headless screenshots; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` H1–H14, A, B).
  - Smoke-run on this machine: Hub window starts (Xwayland) without errors.
  - `egui_kittest` (wgpu) renders screenshots headlessly → `target/screenshots/hub-*.png`.
  - File dialogs: `rfd` (xdg-portal on Linux); every dialog also accepts a typed path.
- Increment 6 — `aupus-render` + Material Studio (124 tests workspace-wide; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` B1–B16).
  - Viewport lives in `aupus-ui::viewport` (registered native texture), so `aupus-render` stays egui-free;
    `aupus-ui::material_editor` + `aupus-core::document` are meant to be reused by the Editor inspector.
  - Texture refresh every 2 s only re-decodes changed files and rebuilds the GPU material only on change
    (`MaterialTextures::same_as`).
  - Smoke-run: `aupus-material-studio --project … --asset …` starts with the GPU preview, no warnings.
  - Fixed wrong CLI examples in README (`--project` is a subcommand option: `aupus validate --project P`).
- Increment 7 — Aupus Editor (136 tests workspace-wide; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` A3–A9, C1–C5, D1–D5).
  - Lock hand-off Editor → Material Studio (ADR 0010): release, launch, read-only until the Studio
    held+released the lock or 20 s passed; logic in `MaterialDocument` + `EditorModel`, tested with a fake launcher.
  - `MaterialDocument::sync_with_disk` now shared by Studio and Editor; `Launcher` trait moved to `aupus-app`.
  - Validation issues now carry the asset id (`ops::validate_project`), also visible in `aupus validate --json`.
  - Persistent-state messages use `widgets::callout`; the old `banner` showed a Dismiss button that did nothing there.
- Increment 8 — Stage 1 report (`docs/STAGE_1_REPORT.md`); clean-tree build ✔; 137 tests.
- Increment 9 — mesh assets (ADR 0011): glTF import, `aupus mesh import|show`, mesh preview in Editor and Studio; 149 tests.
- Increment 10 — scene model (ADR 0012): `Scene`, edit ops, `AssetDocument<T>`, scene validation, `aupus scene new|show`; 159 tests.
- Increment 11 — scene rendering (`SceneRenderer`, multi-object draws, scene light, framing camera); 166 tests.
- Increment 12 — Editor scene editing: Hierarchy, scene view (pick, outline, orbit/pan/zoom, frame), entity inspector, scene documents; 171 tests.
- Increment 13 — project settings (default scene, rename) and crash recovery (autosave every 30 s, restore offer) in Editor and Studio; 176 tests.
- Increment 14 — transform gizmos (move/rotate/scale, W/E/R, one undo step per drag); 180 tests.
- Increment 15 — `aupus-player` (ADR 0013), camera component, Run ▶ (F5) in the Editor; 187 tests.
- Increment 16 — asset management: rename/delete (trash)/references in core, CLI and Editor; drag materials onto objects and meshes into scenes; 191 tests.
- Increment 17 — Stage 2 report (`docs/STAGE_2_REPORT.md`); clean-tree build ✔ (2m56s), 191 tests ✔; ROADMAP/README updated.
- Increment 18 — directional-light shadow mapping in scenes (PCF); 192 tests.
- Increment 19 — viewport quality: 4× MSAA, procedural ground grid, clickable light/camera icons; 194 tests.
  - Dead end recorded: a LineList grid rendered wide blocky bands on lavapipe at large sizes with MSAA → replaced by a per-pixel grid on one quad.
- Increment 20 — point and spot lights (ADR 0014), up to 8 per scene; Editor light types; 198 tests.
- Increment 21 — scene environment (sky gradient ambient, reflections, sky background); Editor Environment inspector; 201 tests.

## In progress

Stage 2 plan (master prompt §10 Stage 2; order = vertical slice "import a mesh → place it in a scene with
a material → see it in the Editor"):

- Increment 9 — mesh assets: glTF import, `*.mesh.toml`, geometry loading, CLI, render + Editor preview
- Increment 10 — scene model in core: `*.scene.toml`, entities (UUID, name, parent, transform,
  mesh renderer = mesh + material UUIDs, directional light), validation, CLI
- Increment 11 — scene rendering in `aupus-render` (many objects, per-object transforms, material cache)
- Increment 12 — Editor scene editing: hierarchy, scene viewport (orbit/fly), selection + picking,
  transform inspector, add/duplicate/delete, assign mesh/material, undo/redo, save, locks
- Increment 13 — project settings panel + recovery (autosave of unsaved scene edits)
- Later in Stage 2: transform gizmos, play/test workflow

### Increment 22 — not started

- [ ] Pick the next non-reserved Stage 3 item (candidates: binary mesh cache in `.aupus/cache/`, input mapping for
      the player, shadows for spot lights, post-processing/exposure) and write its steps here before coding.

## Next step

Increment 22 (choose next non-reserved Stage 3 item). Stage 3 continues with work that needs no reserved decision (image-based lighting, input mapping); scripting, export targets, plugin ABI and networking wait for the owner (§0.9) under "In progress". Owner, in parallel: commit, create
the GitHub repository for CI, run `docs/MANUAL_TESTS.md`.

## Open questions / decisions for the owner

- `Cargo.toml` has no `repository` URL yet: add it once the GitHub repository exists.
- ADR 0008 (own OS-dirs code instead of `directories`, to avoid an MPL-2.0
  transitive dependency) — decided without asking per your instruction; review if you prefer
  allowing MPL-2.0 instead.
- CI has never run (no remote yet). Platform status in README stays "untested" until it does.

## Blockers

_None._

## Ready to commit

Commit these in order. Each entry lists its files; `docs/STATUS.md` belongs
to the latest entry.

### 1. Increment 1 — repository foundation

- Branch: `chore/foundation` (or commit directly on `main` as the first commit).
- Message: `chore: set up workspace, docs, ADRs, CI and community files`
- Files: `.gitignore`, `Cargo.toml`, `Cargo.lock`, `rustfmt.toml`, `deny.toml`,
  `CLAUDE.md`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CODE_OF_CONDUCT.md`,
  `CONTRIBUTING.md`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `.github/`,
  `docs/` (MASTER_PROMPT, PRODUCT_VISION, ROADMAP, ARCHITECTURE,
  KNOWN_LIMITATIONS, STATUS, decisions/0001–0007), `crates/aupus-core/` (skeleton).
  If committing increments separately, commit the skeleton `crates/aupus-core`
  as it is now only if increment 2 is not yet in the tree; otherwise include
  it with increment 2.
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (1 test), cargo deny ✔.
- Git identity: `user.email` is a GitHub noreply address ✔.
- PR title: "Repository foundation: workspace, docs, ADRs, CI"
- PR description: Sets up the Cargo workspace, MIT OR Apache-2.0 licensing,
  community files (Contributor Covenant 3.0, security policy, contributing
  guide), Stage 0 documents (product vision, roadmap, architecture, known
  limitations), ADRs 0001–0007, cargo-deny policy and a CI workflow for
  Linux/Windows/macOS. Tested locally on Linux with fmt/clippy/test/deny.
  Limitation: CI has not yet run.

### 2. Increment 2 — core crate

- Branch: `feat/core`
- Message: `feat(core): project manifest, material model, atomic save, locks and change detection`
- Files: `Cargo.toml`, `Cargo.lock`, `crates/aupus-core/`, `docs/ARCHITECTURE.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (50 tests), cargo deny ✔.
- PR title: "Core crate: projects, materials, atomic saves, locks, change detection"
- PR description: Adds `aupus-core` with the project manifest (format v0),
  UUID asset identity, the glTF metallic-roughness material model with TOML
  round-trip and validation, atomic saves, advisory per-asset locks with
  stale-lock cleanup, an asset database with change detection, a notify file
  watcher and shared operations (create material, save-as, import texture,
  validate project). Includes a data-level integration test of Scenario C/D.
  Limitations: texture references are paths; locks are advisory.

### 3. Increment 3 — `aupus-app` and the `aupus` CLI

- Branch: `feat/cli`
- Message: `feat(cli): add aupus CLI and shared app services (dirs, logging, launch, hub data)`
- Files: `Cargo.toml`, `Cargo.lock`, `crates/aupus-app/`, `crates/aupus-cli/`,
  `crates/aupus-core/src/project.rs`, `crates/aupus-core/src/error.rs`,
  `docs/CLI.md`, `docs/ARCHITECTURE.md`, `docs/decisions/0008-os-directories.md`,
  `docs/decisions/README.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (73 tests), cargo deny ✔.
- PR title: "aupus CLI and shared application services"
- PR description: Adds `aupus-app` (OS directories, logging to stderr/file/
  in-memory buffer, the launch contract with `--project`/`--asset` and
  `AUPUS_BIN_DIR`, Hub registry and settings) and the `aupus` CLI (`new`,
  `info`, `assets`, `validate`, `material new|show`, `asset new-id`) with
  `--json` output and exit codes 0/1/2/3. End-to-end tests run the binary.
  Limitation: JSON schema is not yet stable.

### 4. Increment 4 — Technical Studio theme

- Branch: `feat/ui-theme`
- Message: `feat(ui): add Technical Studio theme, bundled OFL fonts and shared widgets`
- Files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/aupus-ui/` (incl. `assets/fonts/`),
  `THIRD_PARTY_NOTICES.md`, `docs/decisions/0009-technical-studio-theme.md`,
  `docs/decisions/README.md`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔, cargo deny ✔.
- PR title: "Technical Studio theme and shared widgets"
- PR description: Adds `aupus-ui` with the palette (WCAG-tested contrast),
  spacing and typography (Inter + JetBrains Mono, SIL OFL 1.1, recorded in
  THIRD_PARTY_NOTICES), and shared widgets (headers, badges, buttons, empty
  states, banners, confirm dialog, notifications). Disables egui's default
  fonts (Ubuntu Font License). Limitation: dark theme only.

### 5. Increment 5 — Aupus Hub

- Branch: `feat/hub`
- Message: `feat(hub): add Aupus Hub with project list, create/import/remove, launching and settings`
- Files: `Cargo.toml`, `Cargo.lock`, `crates/aupus-hub/`, `crates/aupus-ui/src/{lib.rs,shell.rs,testing.rs}`,
  `crates/aupus-ui/Cargo.toml`, `crates/aupus-app/src/{lib.rs,os.rs}`, `docs/MANUAL_TESTS.md`,
  `docs/ARCHITECTURE.md`, `README.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (91 tests), cargo deny ✔.
- PR title: "Aupus Hub"
- PR description: Adds the Hub: Home, Projects (status: ok / folder missing /
  cannot be opened; open in Editor, open with Material Studio, show in file
  manager, rename, remove from list with confirmation — never deletes files),
  create and import dialogs, Applications (launch standalone, honest
  executable status), Recent work, Settings (default location, UI scale, log
  and config folders, recovery for a corrupt project list). Logic lives in a
  tested model; headless screenshots render every view. Manual checklist in
  docs/MANUAL_TESTS.md (not yet run by the owner).

### 6. Increment 6 — preview renderer and Material Studio

- Branch: `feat/material-studio`
- Message: `feat(material-studio): add wgpu PBR preview renderer and Material Studio`
- Files: `Cargo.lock`, `crates/aupus-render/`, `crates/aupus-material-studio/`,
  `crates/aupus-core/src/{lib.rs,document.rs,history.rs}`,
  `crates/aupus-ui/Cargo.toml`, `crates/aupus-ui/src/{lib.rs,material_editor.rs,viewport.rs}`,
  `README.md`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`,
  `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (124 tests; GPU tests ran on this machine), cargo deny ✔.
  `git diff`-equivalent scan for secrets/absolute paths: clean.
- PR title: "Preview renderer and Material Studio"
- PR description: Adds `aupus-render`, a wgpu/WGSL renderer for material
  previews: glTF 2.0 metallic-roughness shading (GGX, Smith, Schlick) with one
  directional light and hemispherical ambient light, sphere/cube/plane meshes
  with tangents, orbit camera, sRGB/linear textures with mipmaps, offscreen
  targets and headless rendering (pixel-checked tests). Adds
  `MaterialDocument` and undo history to `aupus-core`, and a shared material
  property editor and 3D viewport to `aupus-ui`. Adds Material Studio:
  project picker or `--project`/`--asset`, material list, every §0.5
  property with live preview, texture assignment and import, undo/redo,
  save/save-as (atomic), unsaved-changes prompts, lock warning with
  read-only mode, and reload/conflict handling for changes made on disk by
  other programs. Fixes CLI examples in the README. Limitations: no
  image-based lighting or shadows; preview shapes only. GUI checklist B1–B16
  in docs/MANUAL_TESTS.md is not yet run by the owner.

### 7. Increment 7 — Aupus Editor

- Branch: `feat/editor`
- Note: increments 6 and 7 both changed `crates/aupus-core/src/{document.rs,lib.rs}`,
  `crates/aupus-material-studio/src/`, `crates/aupus-ui/` and docs, and nothing is committed yet.
  Committing 6 and 7 separately would need partial staging; simplest is to commit them as two
  commits where the first already contains the current versions of those shared files, or as one
  commit with both messages' content.
- Message: `feat(editor): add Aupus Editor with dockable workspace and Material Studio hand-off`
- Files: `Cargo.lock`, `crates/aupus-editor/`, `crates/aupus-core/src/{document.rs,lib.rs,ops.rs}`,
  `crates/aupus-app/src/launch.rs`, `crates/aupus-hub/src/{app.rs,model.rs}`,
  `crates/aupus-material-studio/src/{app.rs,model.rs}`, `crates/aupus-ui/Cargo.toml`,
  `crates/aupus-ui/src/{lib.rs,project_picker.rs,widgets.rs}`, `README.md`,
  `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`,
  `docs/decisions/0010-lock-hand-off-editor-to-studio.md`, `docs/decisions/README.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (136 tests; GPU screenshot tests ran), cargo deny ✔.
  Scan for secrets/absolute paths: clean.
- PR title: "Aupus Editor"
- PR description: Adds the Editor: an egui_dock workspace with Assets,
  Viewport (shared material preview), Inspector (shared property editor),
  Problems (project validation with jump-to-asset) and Log panels; start
  screen or `--project/--asset`; undo/redo, save/save-as, unsaved-changes
  prompts, conflict handling for changes made by other tools. "Open in
  Material Studio" hands the material's lock to the Studio and shows it
  read-only, reloading on every save, until the Studio releases it
  (ADR 0010). Moves disk reconciliation into `MaterialDocument` (shared by
  Studio and Editor) and the `Launcher` trait into `aupus-app`; validation
  issues now carry their asset id; persistent messages no longer show a
  non-working Dismiss button. Limitations: materials only; layout not
  saved; panels not closeable. Manual checklist A3–A9, C, D not yet run.

### 8. Increment 8 — Stage 1 verification report

- Branch: `docs/stage-1-report`
- Message: `docs: add Stage 1 report and align docs with the verified state`
- Files: `docs/STAGE_1_REPORT.md`, `README.md`, `docs/ROADMAP.md`, `docs/KNOWN_LIMITATIONS.md`,
  `crates/aupus-editor/src/model.rs` (test `corrupt_and_missing_files_give_actionable_errors`),
  `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (137 tests), cargo deny ✔; clean-tree build ✔ (Linux).
- PR title: "Stage 1 report"
- PR description: Adds docs/STAGE_1_REPORT.md mapping every Stage 1
  acceptance item to its evidence (tests, manual tests, files) and listing
  what still needs the maintainer (CI run, manual verification). Updates
  README "What works today", ROADMAP and KNOWN_LIMITATIONS (platform
  status was overstated: CI has not run yet). Adds an Editor test for
  corrupt and missing project files.

### 9. Increment 9 — mesh assets (glTF import)

- Branch: `feat/mesh-assets`
- Message: `feat(assets): import glTF meshes as mesh assets and preview them`
- Files: `Cargo.toml`, `Cargo.lock`, `crates/aupus-core/Cargo.toml`,
  `crates/aupus-core/src/{asset.rs,assetdb.rs,error.rs,lib.rs,mesh.rs,ops.rs,validate.rs}`,
  `crates/aupus-cli/src/main.rs`, `crates/aupus-cli/tests/cli.rs`,
  `crates/aupus-render/src/{lib.rs,preview.rs,preview.wgsl,headless.rs}`, `crates/aupus-render/tests/render.rs`,
  `crates/aupus-ui/Cargo.toml`, `crates/aupus-ui/src/viewport.rs`, `crates/aupus-material-studio/src/app.rs`,
  `crates/aupus-editor/Cargo.toml`, `crates/aupus-editor/src/{app.rs,main.rs,model.rs,test_support.rs}`,
  `docs/decisions/0011-mesh-assets.md`, `docs/decisions/README.md`, `docs/ARCHITECTURE.md`, `docs/CLI.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (149 tests), cargo deny ✔ (new deps: `gltf` 1.4.1
  MIT/Apache-2.0 without its `import` feature, `base64` 0.22 MIT/Apache-2.0). Personal-path scan: clean.
- PR title: "Mesh assets: glTF import and preview"
- PR description: Adds the `mesh` asset kind (ADR 0011): importing a .glb/.gltf
  copies it (with its buffer files) into assets/meshes/<Name>/ next to a
  `<Name>.mesh.toml` descriptor that carries the UUID. Geometry loading merges
  all triangle primitives with node transforms, generates missing normals and
  tangents, and reports ignored parts. Validation covers missing/broken sources.
  CLI: `aupus mesh import|show`. The renderer gains a per-object transform and
  can preview any uploaded mesh (auto-framed); the Editor lists and imports
  meshes and shows their statistics; both the Editor and Material Studio can
  preview a material on a project mesh. Limitation: one material slot per mesh.

### 10. Increment 10 — scene model

- Branch: `feat/scenes`
- Message: `feat(scenes): add scene assets with entity hierarchy, validation and CLI`
- Files: `crates/aupus-core/src/{asset.rs,assetdb.rs,document.rs,lib.rs,ops.rs,scene.rs,validate.rs}`,
  `crates/aupus-cli/src/main.rs`, `crates/aupus-cli/tests/cli.rs`, `docs/decisions/0012-scene-format.md`,
  `docs/decisions/README.md`, `docs/ARCHITECTURE.md`, `docs/CLI.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (159 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Scene assets"
- PR description: Adds `*.scene.toml` (ADR 0012): a flat list of entities with
  parent ids, TRS transforms, and optional mesh renderer (mesh + material
  UUIDs) and directional light components. Core provides world transforms and
  edit operations (add, remove subtree, reparent keeping the world transform,
  duplicate with fresh ids); missing parents and cycles degrade to roots.
  `MaterialDocument` is generalised to `AssetDocument<T>` so scenes get undo,
  locks and reload/conflict handling. Validation checks structure and every
  mesh/material reference. CLI: `aupus scene new|show`. Fixes `aupus asset
  new-id`, which only worked for materials.

### 11. Increment 11 — scene rendering

- Branch: `feat/scene-render`
- Message: `feat(render): draw scenes with many objects, cached assets and scene lighting`
- Files: `crates/aupus-render/Cargo.toml`, `crates/aupus-render/src/{camera.rs,lib.rs,mesh.rs,preview.rs,scene.rs}`,
  `crates/aupus-render/tests/render.rs`, `Cargo.lock`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (166 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Scene rendering"
- PR description: The renderer can draw many objects per pass (object
  transforms in a dynamic-offset uniform buffer; opaque first, blended back to
  front). `SceneRenderer` draws a scene asset: resolves mesh/material UUIDs via
  the asset database, caches GPU meshes and materials (reloading changed
  files), accepts unsaved material overrides, uses the scene's first
  directional light, and reports bounds and missing assets. The orbit camera
  gains `framing` and `pan` with zoom-dependent clip planes. Built-in shapes
  can be exported as glTF (`MeshData::to_gltf`). Headless tests check two
  differently-coloured objects, overrides, missing assets and lighting.

### 12. Increment 12 — scene editing in the Editor

- Branch: `feat/scene-editing`
- Message: `feat(editor): edit scenes with a hierarchy, 3D scene view and entity inspector`
- Files: `Cargo.lock`, `crates/aupus-core/src/ops.rs` (`create_mesh_from_gltf`), `crates/aupus-ui/Cargo.toml`,
  `crates/aupus-ui/src/{lib.rs,scene_view.rs}`, `crates/aupus-editor/Cargo.toml`,
  `crates/aupus-editor/src/{app.rs,model.rs}`, `crates/aupus-editor/src/app/scene_ui.rs`, `README.md`,
  `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (171 tests), cargo deny ✔; Editor smoke run clean.
  Personal-path scan: clean.
- PR title: "Scene editing in the Editor"
- PR description: The Editor opens and creates scenes. A Hierarchy panel shows
  the entity tree (drag rows to re-parent, context menu to add a child,
  duplicate, move to top level, delete; Add menu for empties, cube/sphere/plane
  primitives — their mesh assets are generated once — lights and project
  meshes). The Viewport renders the open scene with orbit/pan/zoom, Frame (F),
  click-to-select via ray picking and an outline of the selection. The
  Inspector edits the selected entity: name, transform, mesh renderer (mesh
  and material pickers, Edit material) and directional light. Scenes use the
  shared document machinery: undo/redo, save/save-as, locks (read-only with
  automatic take-back) and reload/conflict handling. Save/Undo act on the
  document shown in the Inspector, and unsaved-change prompts name exactly the
  documents an action would close. Unsaved material edits show in the scene
  live. Limitation: no transform gizmos or play mode yet.

### 13. Increment 13 — project settings and crash recovery

- Branch: `feat/settings-recovery`
- Message: `feat: default scene, project settings panel and crash recovery for unsaved edits`
- Files: `crates/aupus-core/src/{document.rs,lib.rs,ops.rs,project.rs}`, `crates/aupus-cli/src/main.rs`,
  `crates/aupus-editor/src/{app.rs,model.rs}`, `crates/aupus-editor/src/app/scene_ui.rs`,
  `crates/aupus-material-studio/src/{app.rs,model.rs}`, `docs/ARCHITECTURE.md`, `docs/CLI.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (176 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Project settings and crash recovery"
- PR description: Projects can name a default scene (manifest `default_scene`),
  which the Editor opens automatically; validation warns if it is missing and
  `aupus info` shows it. The Editor gains a Project panel (rename, default
  scene, folder, id, format). Unsaved edits of editable documents are written
  to `.aupus/recovery/` every 30 seconds by the Editor and Material Studio;
  reopening an asset after a crash offers to restore them (undoable) or
  discard them. Read-only documents never write or offer recovery, so one tool
  cannot pick up another tool's live edits.

### 14. Increment 14 — transform gizmos

- Branch: `feat/gizmos`
- Message: `feat(editor): move, rotate and scale gizmos in the scene view`
- Files: `crates/aupus-ui/src/{gizmo.rs,lib.rs,scene_view.rs}`, `crates/aupus-editor/src/app.rs`,
  `crates/aupus-editor/src/app/scene_ui.rs`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`,
  `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (180 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Transform gizmos"
- PR description: The selected entity gets move (world axes), rotate (world
  axes through its origin) and scale (local axes) handles in the scene view,
  switched with W/E/R or the view toolbar. Hovered handles highlight; a drag
  edits the transform live, converted into the parent's space, and becomes a
  single undo step on release. Read-only scenes show no gizmo. The handle
  math (projection, hit-testing, drag → transform) is unit-tested.

### 15. Increment 15 — run a scene in Aupus Player

- Branch: `feat/player`
- Message: `feat(player): run scenes in a separate Aupus Player with a camera component`
- Files: `Cargo.lock`, `crates/aupus-player/`, `crates/aupus-app/src/launch.rs`,
  `crates/aupus-core/src/{lib.rs,scene.rs,validate.rs}`, `crates/aupus-cli/src/main.rs`,
  `crates/aupus-render/src/{camera.rs,lib.rs,preview.rs,scene.rs}`, `crates/aupus-editor/src/{app.rs,model.rs}`,
  `crates/aupus-editor/src/app/scene_ui.rs`, `docs/decisions/0013-scene-player.md`, `docs/decisions/README.md`,
  `README.md`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (187 tests), cargo deny ✔; player smoke run clean.
  Personal-path scan: clean.
- PR title: "Aupus Player: run scenes"
- PR description: Adds `aupus-player` (ADR 0013), a separate runtime process
  that opens one scene full-window. It starts at the scene's first camera
  entity (new `camera` component with a vertical field of view) or frames the
  scene, offers free-fly controls (WASD/QE, drag to look, Shift, scroll for
  speed, R reset, H help), and reloads the scene and its assets when files
  change. The Editor's Run ▶ (F5) asks to save the scene and launches the
  player through the shared launcher; cameras can be added and edited in the
  Hierarchy and Inspector. The renderer now accepts any camera through a
  `Camera` trait (orbit and fly cameras). No game logic or scripting yet.

### 16. Increment 16 — asset management

- Branch: `feat/asset-management`
- Message: `feat: rename, delete and find references of assets; drag-and-drop assignment`
- Files: `crates/aupus-core/src/ops.rs`, `crates/aupus-cli/src/main.rs`, `crates/aupus-cli/tests/cli.rs`,
  `crates/aupus-ui/src/scene_view.rs`, `crates/aupus-editor/src/{app.rs,model.rs}`,
  `crates/aupus-editor/src/app/scene_ui.rs`, `docs/ARCHITECTURE.md`, `docs/CLI.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (191 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Asset management"
- PR description: Core operations to rename an asset (file and name, keeping
  its UUID so references survive; imported meshes move with their folder), to
  delete it into `.aupus/trash/` (restorable by hand) and to list the scene
  entities that use it; all refuse assets another tool has open. The CLI gains
  `aupus asset rename|delete|refs`. In the Editor, every asset has Rename… and
  Delete… (the dialog lists broken references; open documents are closed and
  reopened as needed), materials can be dragged onto objects in the Viewport or
  Hierarchy to assign them, and meshes dragged into the scene to add them.

### 17. Increment 17 — Stage 2 report

- Branch: `docs/stage-2-report`
- Message: `docs: add Stage 2 report and update roadmap`
- Files: `docs/STAGE_2_REPORT.md`, `docs/ROADMAP.md`, `README.md`, `docs/MANUAL_TESTS.md` (AM6 wording), `docs/STATUS.md`
- Checks: clean-tree build ✔ and 191 tests ✔ (`--locked`, Linux); fmt/clippy/deny ✔.
- PR title: "Stage 2 report"
- PR description: Maps every Stage 2 item (scene editing, components, asset
  pipeline, material assignment, play/test workflow, project settings,
  undo/recovery) to its implementation and evidence, and lists what the
  maintainer still has to verify (CI, manual tests).

### 18. Increment 18 — directional-light shadows

- Branch: `feat/shadows`
- Message: `feat(render): shadow mapping for the scene's directional light`
- Files: `crates/aupus-render/src/{preview.rs,preview.wgsl,scene.rs,shadow.wgsl}`, `crates/aupus-render/tests/render.rs`,
  `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (192 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Shadows for the directional light"
- PR description: Scenes now cast shadows from their directional light: a
  depth pass renders opaque and masked objects from the light into a 2048²
  shadow map whose orthographic box is fitted to the drawn objects, and the
  main shader samples it with 3×3 PCF and depth/normal-offset bias. Material
  previews (single object) stay unshadowed. A headless test checks that a cube
  darkens the ground on the side away from the light.

### 19. Increment 19 — viewport quality and usability

- Branch: `feat/viewport-quality`
- Message: `feat(render): MSAA, ground grid and light/camera icons in scene views`
- Files: `crates/aupus-render/src/{preview.rs,preview.wgsl,scene.rs}`, `crates/aupus-render/tests/render.rs`,
  `crates/aupus-ui/src/scene_view.rs`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`,
  `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (194 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Viewport quality: MSAA, ground grid, light and camera icons"
- PR description: Preview and scene renders use 4× MSAA. Scene views draw a
  ground grid (one quad, lines computed per pixel with derivative-based
  anti-aliasing, red X and blue Z axes, spacing adapted to the camera height,
  fading with distance, hidden by objects on the ground). Lights and cameras
  get clickable icons with an arrow showing where they point, so they can be
  selected and moved in the view. Headless tests check the grid.

### 20. Increment 20 — point and spot lights

- Branch: `feat/punctual-lights`
- Message: `feat: point and spot lights in scenes`
- Files: `crates/aupus-core/src/{scene.rs,validate.rs}`, `crates/aupus-render/src/{lib.rs,preview.rs,preview.wgsl,scene.rs}`,
  `crates/aupus-render/tests/render.rs`, `crates/aupus-ui/src/scene_view.rs`, `crates/aupus-editor/src/app.rs`,
  `crates/aupus-editor/src/app/scene_ui.rs`, `docs/decisions/0014-punctual-lights.md`, `docs/decisions/README.md`,
  `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (198 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Point and spot lights"
- PR description: Light components gain point and spot types (ADR 0014) with a
  range and spot cone angles, written only when used. The renderer adds up to
  8 point/spot lights per scene to the directional light, with glTF
  KHR_lights_punctual attenuation and smooth cones (the BRDF is now a shared
  shader function). The Editor adds them from the Add menu, edits type, range
  and cones in the Inspector, and shows P/S icons. Headless tests check falloff
  and cone coverage.

### 21. Increment 21 — scene environment lighting

- Branch: `feat/environment`
- Message: `feat: scene environment with sky background, ambient light and reflections`
- Files: `crates/aupus-core/src/{lib.rs,scene.rs,validate.rs}`, `crates/aupus-render/src/{preview.rs,preview.wgsl,scene.rs}`,
  `crates/aupus-render/tests/render.rs`, `crates/aupus-editor/src/{app.rs,model.rs}`,
  `crates/aupus-editor/src/app/scene_ui.rs`, `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`,
  `docs/MANUAL_TESTS.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (201 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Scene environment lighting"
- PR description: Scenes can define an `[environment]` (sky, horizon and ground
  colours, intensity; new scenes get a default sky). It lights objects through
  a three-colour gradient (diffuse by normal, specular by reflection, blurred
  with roughness) and is drawn as the background of scene views and the player.
  The Editor edits it from an Environment row in the Hierarchy.

