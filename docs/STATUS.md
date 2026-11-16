# Vulpes Engine — Status

Current stage: **Stage 3 — Engine capabilities** (pre-alpha). Stages 1 and 2 implemented, awaiting owner verification (`docs/STAGE_1_REPORT.md`, `docs/STAGE_2_REPORT.md`). The project was renamed to **Vulpes Engine** (increment 24, owner request 2026-11-15).

Increment order follows `docs/MASTER_PROMPT.md` §0.8.

## Done (verified)

- Increment 1 — repository foundation (checks green; awaiting owner commit).
  - `VULPES_MASTER_PROMPT.md` moved to `docs/MASTER_PROMPT.md`.
  - Stack versions: egui_dock 0.21 needs egui 0.36 → eframe/egui/egui-wgpu 0.36, wgpu 30 (ADR 0002).
  - Owner decisions (2026-11-03): copyright `eyboss202`; CoC contact via GitHub profile;
    continue increments without waiting for commits; don't ask questions.
- Increment 2 — `vulpes-core` (50 tests incl. data-level Scenario C/D journey; awaiting owner commit).
  - Locks use hard-link-into-place for atomic create; PID liveness via sysinfo
    (pid + start time); if the process table can't be read, locks are kept.
  - Asset DB rescans reread and hash every asset file (fine for Stage 1).
- Increment 3 — `vulpes-app` + `vulpes` CLI (checks green; awaiting owner commit).
  - `directories` dropped: its tree pulls `option-ext` (MPL-2.0) → own
    implementation in `vulpes-app::dirs` (ADR 0008).
  - CLI exit codes 0/1/2/3, `--json`, project discovery upward (docs/CLI.md).
- Increment 4 — `vulpes-ui` theme + widgets (7 tests incl. WCAG contrast; awaiting owner commit).
  - egui 0.36 API: `App::ui(&mut self, ui, frame)`, `egui::Panel::top/left(...)`,
    `CentralPanel::show(ui, ..)`, `Context::run_ui`; headless tests must
    `out.textures_delta.clear()`.
  - egui default fonts rejected (Ubuntu Font License) → bundled Inter + JetBrains Mono (OFL).
  - cargo-deny: `unmaintained = "workspace"` (transitive `paste`, `zbus_names` notices).
- Increment 5 — Vulpes Hub (model tests + headless screenshots; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` H1–H14, A, B).
  - Smoke-run on this machine: Hub window starts (Xwayland) without errors.
  - `egui_kittest` (wgpu) renders screenshots headlessly → `target/screenshots/hub-*.png`.
  - File dialogs: `rfd` (xdg-portal on Linux); every dialog also accepts a typed path.
- Increment 6 — `vulpes-render` + Material Studio (124 tests workspace-wide; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` B1–B16).
  - Viewport lives in `vulpes-ui::viewport` (registered native texture), so `vulpes-render` stays egui-free;
    `vulpes-ui::material_editor` + `vulpes-core::document` are meant to be reused by the Editor inspector.
  - Texture refresh every 2 s only re-decodes changed files and rebuilds the GPU material only on change
    (`MaterialTextures::same_as`).
  - Smoke-run: `vulpes-material-studio --project … --asset …` starts with the GPU preview, no warnings.
  - Fixed wrong CLI examples in README (`--project` is a subcommand option: `vulpes validate --project P`).
- Increment 7 — Vulpes Editor (136 tests workspace-wide; awaiting owner commit;
  GUI not yet manually verified → `docs/MANUAL_TESTS.md` A3–A9, C1–C5, D1–D5).
  - Lock hand-off Editor → Material Studio (ADR 0010): release, launch, read-only until the Studio
    held+released the lock or 20 s passed; logic in `MaterialDocument` + `EditorModel`, tested with a fake launcher.
  - `MaterialDocument::sync_with_disk` now shared by Studio and Editor; `Launcher` trait moved to `vulpes-app`.
  - Validation issues now carry the asset id (`ops::validate_project`), also visible in `vulpes validate --json`.
  - Persistent-state messages use `widgets::callout`; the old `banner` showed a Dismiss button that did nothing there.
- Increment 8 — Stage 1 report (`docs/STAGE_1_REPORT.md`); clean-tree build ✔; 137 tests.
- Increment 9 — mesh assets (ADR 0011): glTF import, `vulpes mesh import|show`, mesh preview in Editor and Studio; 149 tests.
- Increment 10 — scene model (ADR 0012): `Scene`, edit ops, `AssetDocument<T>`, scene validation, `vulpes scene new|show`; 159 tests.
- Increment 11 — scene rendering (`SceneRenderer`, multi-object draws, scene light, framing camera); 166 tests.
- Increment 12 — Editor scene editing: Hierarchy, scene view (pick, outline, orbit/pan/zoom, frame), entity inspector, scene documents; 171 tests.
- Increment 13 — project settings (default scene, rename) and crash recovery (autosave every 30 s, restore offer) in Editor and Studio; 176 tests.
- Increment 14 — transform gizmos (move/rotate/scale, W/E/R, one undo step per drag); 180 tests.
- Increment 15 — `vulpes-player` (ADR 0013), camera component, Run ▶ (F5) in the Editor; 187 tests.
- Increment 16 — asset management: rename/delete (trash)/references in core, CLI and Editor; drag materials onto objects and meshes into scenes; 191 tests.
- Increment 17 — Stage 2 report (`docs/STAGE_2_REPORT.md`); clean-tree build ✔ (2m56s), 191 tests ✔; ROADMAP/README updated.
- Increment 18 — directional-light shadow mapping in scenes (PCF); 192 tests.
- Increment 19 — viewport quality: 4× MSAA, procedural ground grid, clickable light/camera icons; 194 tests.
  - Dead end recorded: a LineList grid rendered wide blocky bands on lavapipe at large sizes with MSAA → replaced by a per-pixel grid on one quad.
- Increment 20 — point and spot lights (ADR 0014), up to 8 per scene; Editor light types; 198 tests.
- Increment 21 — scene environment (sky gradient ambient, reflections, sky background); Editor Environment inspector; 201 tests.
- Increment 22 — input actions (ADR 0015): `input.toml`, `vulpes input …`, player controls via actions, Editor Input settings; 213 tests
  (committed in `4256289`; GUI → `docs/MANUAL_TESTS.md` I1–I7, P3).
- Increment 23 — rigid-body physics (ADR 0016, Rapier): rigid body + collider components, `vulpes-physics`,
  simulation in Vulpes Player (P pause, Backspace restart), Editor Inspector sections + collider outline; 224 tests
  (committed in `4256289`; GUI → `docs/MANUAL_TESTS.md` F1–F8).
- Increment 24 — project renamed to Vulpes Engine; first build and test run on Windows 11; 224 tests
  (awaiting owner commit).
- Increment 25 — performance overlay in Vulpes Player (F3, `toggle_stats`); 226 tests
  (awaiting owner commit; GUI → `docs/MANUAL_TESTS.md` T1–T4).
- Increment 26 — scene exposure (EV) in `[environment]`, Editor and CLI; 229 tests
  (awaiting owner commit; GUI → `docs/MANUAL_TESTS.md` V11).

## In progress

### Increment 24 — rename the project to Vulpes Engine

Owner request (2026-11-15): every name, identifier, path and document uses "Vulpes" (`vulpes`, `VULPES`).
Branch suggestion: `chore/rename-vulpes`.

User-visible effects (format v0 is unstable, so no migration code):
project manifest `vulpes-project.toml`, derived folder `.vulpes/`, binaries `vulpes-hub`, `vulpes-editor`,
`vulpes-material-studio`, `vulpes-player` and the `vulpes` CLI, env vars `VULPES_HOME` / `VULPES_BIN_DIR`,
OS data folders named `vulpes`, default project location `Vulpes Projects`. Projects created before the
rename open only after renaming their manifest and derived folder by hand; the Hub starts with an empty list.

- [x] 1. Replace every spelling in all tracked text files (incl. `Cargo.lock`, CI, ADRs, master prompt — owner
      approved), rename `crates/*` folders, fix articles ("an" → "a").
      → plain word replacement (same length, so formatting is unchanged); no compound identifiers or binary
        files contained the name; whole-tree grep finds no old spelling.
- [x] 2. Rust toolchain on this machine (Windows 11; none installed, MSVC Build Tools 2022 present), then
      `cargo build`, fmt, clippy, test, deny.
      → owner approved installing rustup (stable 1.100.0, MSVC) and cargo-deny 0.20.2 (release binary, sha256
        checked). First clean build 11m47s. `cargo fmt` reordered imports (`vulpes_*` now sorts after
        `eframe`/`egui`/`glam`). `Cargo.lock` only reordered the renamed packages (same versions).
      → First Windows run found one test problem: `vulpes-player` screenshots ran 200 rendered frames to let
        physics settle; on a software adapter that exceeds egui_kittest's 10 s GPU wait ("PollError … timed
        out"). The test now advances physics through the model and renders once.
- [x] 3. Review docs for wording, personal-path scan, "Ready to commit" entry.
      → README/KNOWN_LIMITATIONS: Windows builds and passes tests locally (still "untested" until CI/manual).

### Increment 25 — performance overlay in Vulpes Player (Stage 3 "Profiling and debugging")

A toggleable overlay (built-in action `toggle_stats`, default F3) with frame rate, frame-time statistics and
graph, CPU time spent in physics and in recording the scene render, and what was drawn (objects, triangles,
lights, resolution). Branch suggestion: `feat/player-stats` (commit together with 24 if 24 is not committed
yet: both touch the renamed crate folders).

- [x] 1. `vulpes-player::stats`: `FrameStats` (rolling window of frame times + named CPU sections; average,
      worst, frame rate), no UI types; unit tests.
      → 240-frame window; sections keep first-recorded order; NaN/negative samples ignored. 2 tests. Also dropped the
        unused `egui-wgpu` workspace dependency (cargo 1.100 warns; everything uses `eframe::egui_wgpu`).
- [x] 2. `vulpes-render`: `SceneRenderInfo` reports triangles and lights; tests.
      → `triangles`, `lights` (sun + punctual used), `lights_dropped`, `shadows`; `GpuMesh::triangle_count`,
        `GpuMaterial::casts_shadow` (shared with the shadow pass).
- [x] 3. Core: built-in action `toggle_stats` (F3); update built-in counts in tests, ADR 0015, docs/CLI.md.
      → no count was hard-coded in tests (they use `BUILTIN_ACTIONS.len()`); ADR 0015 and MANUAL_TESTS I1 updated.
- [x] 4. Player: measure frames/physics/render, overlay (numbers + frame-time graph), F3 toggles; tests +
      screenshot `player-stats`.
      → frame time = wall clock between `ui` calls; "physics" recorded only when the scene has physics
        components; "render" = CPU time to record + submit. Overlay top right, 340 pt wide (narrower wrapped).
        Editor input screenshot still fits all 12 built-ins. Dead end: a perl `s|…|…|` with `|i|` in the
        pattern became an alternation and corrupted line 1 of `app.rs` (repaired) — use Edit for code with `|`.
- [x] 5. Docs (ARCHITECTURE, KNOWN_LIMITATIONS, MANUAL_TESTS, README), full checks, "Ready to commit" entry.
      → MANUAL_TESTS T1–T4. fmt ✔ clippy ✔ test ✔ (226) deny ✔; personal-path scan clean.

### Increment 26 — scene exposure (Stage 3 "Rendering": first post-processing control)

Scenes get an exposure in EV in `[environment]` (like Godot's Environment tonemap exposure): every +1 doubles
the image brightness before ACES tone mapping; the sky background follows. Written only when not 0, so
existing files are unchanged. Branch suggestion: `feat/exposure` (commit after/with 24–25).

- [x] 1. Core: `Environment::exposure` (EV, default 0, `skip_serializing_if` 0), validation (finite, ±16),
      tests (round trip, old files load, invalid values reported).
      → `scene::MAX_EXPOSURE` = 16; error `value-out-of-range`. 2 tests.
- [x] 2. Render: `Lighting::exposure` multiplier → shader (lit colour before tone mapping, sky background);
      `scene_lighting` maps EV; tests (brighter/darker pixels).
      → multiplier in `punctual_info.y` (spare uniform slot); non-finite → 1; theme background (no environment)
        is not exposed. Screenshots `render-scene-exposure-{+2,-2}`.
- [x] 3. Editor: Environment inspector "Exposure" (EV) with one undo step per drag; `vulpes scene show`
      prints it when not 0; tests + screenshot.
      → undo via the inspector's existing `interaction_finished` commit. `scene show` now prints an
        `environment:` line (sky light, exposure when not 0). Screenshot `editor-environment`.
- [x] 4. Docs (ARCHITECTURE, ADR 0012 note, KNOWN_LIMITATIONS, MANUAL_TESTS, CLI.md, README), full checks,
      "Ready to commit" entry.
      → ADR 0012 does not describe `[environment]` (ARCHITECTURE does), so no ADR change. MANUAL_TESTS V11.
        fmt ✔ clippy ✔ test ✔ (229) deny ✔; personal-path scan clean.

## Next step

Increment 27: pick the next non-reserved Stage 3 item (candidates: GPU timestamp queries for the overlay,
spot-light shadows, bloom on an HDR target, binary mesh cache in `.vulpes/cache/`, physics joints/triggers)
and write its steps under "In progress".
Increments may continue while earlier ones are uncommitted (owner decision 2026-11-03). Scripting, export targets, plugin ABI and networking
wait for the owner (§0.9). Owner, in parallel: push so CI runs, run `docs/MANUAL_TESTS.md`.

## Open questions / decisions for the owner

- ADR 0008 (own OS-dirs code instead of `directories`, to avoid an MPL-2.0
  transitive dependency) — decided without asking per your instruction; review if you prefer
  allowing MPL-2.0 instead.
- CI has never run (the `origin` remote exists; no run seen yet). Platform status in README stays "untested" until it does.
- The GitHub remote is already `eyboss202/vulpes-engine`; the crates' `repository` URL now matches it.

## Blockers

_None._

## Ready to commit

Increments 1–23 are committed (`e1e39a6`, `4256289`).

### 24. Increment 24 — rename to Vulpes Engine

- Branch: `chore/rename-vulpes`
- Message: `chore: rename the project to Vulpes Engine`
- Stage with `git add -A` so git records the `crates/vulpes-*` folders as renames of the old ones.
- Files: every tracked text file that named the project (all crates — folders renamed —, `Cargo.toml`,
  `Cargo.lock`, `.github/`, `.gitignore`, `CLAUDE.md`, community files, `README.md`, `THIRD_PARTY_NOTICES.md`,
  all of `docs/` incl. ADRs and `MASTER_PROMPT.md`), plus `crates/vulpes-player/src/app.rs` (test fix) and
  `docs/KNOWN_LIMITATIONS.md` / `README.md` (Windows status).
- Checks (Windows 11, Rust 1.100.0): fmt ✔, clippy -D warnings ✔, test ✔ (224 tests), cargo deny ✔.
  Personal-path scan: clean. Whole-tree search: no old spelling left.
- PR title: "Rename the project to Vulpes Engine"
- PR description: Renames the project, its applications and crates to
  Vulpes (Vulpes Hub, Vulpes Editor, Vulpes Player, the `vulpes` CLI,
  `vulpes-*` crates). Project files are now `vulpes-project.toml` with
  derived data in `.vulpes/`, application data lives in `vulpes` folders
  and the environment overrides are `VULPES_HOME` and `VULPES_BIN_DIR`.
  Format v0 is unstable, so there is no migration: older projects need
  their manifest and derived folder renamed by hand. Also makes the
  player's physics screenshot test settle the simulation without
  queuing 200 GPU frames, which timed out on a software adapter on
  Windows, and records that Windows now builds and passes the tests
  locally.

### 25. Increment 25 — performance overlay in Vulpes Player

- Branch: `feat/player-stats`
- Message: `feat: performance overlay in Vulpes Player (F3)`
- Order: commit 24 first. If 24 is still uncommitted when you commit, the two cannot be separated easily
  (25 edits files inside the renamed, still-untracked crate folders): then commit both together with
  `git add -A` and the message `chore: rename to Vulpes Engine; feat: performance overlay in Vulpes Player`.
- Files: `Cargo.toml` (unused `egui-wgpu` entry removed), `crates/vulpes-player/src/{stats.rs (new),app.rs,main.rs}`,
  `crates/vulpes-render/src/{preview.rs,scene.rs}`, `crates/vulpes-render/tests/render.rs`,
  `crates/vulpes-core/src/input.rs`, `docs/decisions/0015-input-actions.md`, `docs/ARCHITECTURE.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `README.md`, `docs/STATUS.md`
- Checks (Windows 11, Rust 1.100.0): fmt ✔, clippy -D warnings ✔, test ✔ (226 tests), cargo deny ✔.
  Personal-path scan: clean.
- PR title: "Performance overlay in Vulpes Player"
- PR description: A new built-in input action, `toggle_stats` (F3 by
  default, rebindable like the others), shows a performance overlay in
  Vulpes Player: frames per second, a graph of the last 240 frame times
  with a 60 fps line, average and worst frame time, the CPU time spent
  stepping physics and recording the scene's GPU work, and what was drawn
  (objects, triangles, lights with shadows, resolution), with a warning
  when lights exceed the 8 point/spot light limit. `SceneRenderInfo` now
  reports triangles, lights used and left out, and whether shadows were
  rendered. GPU time is not measured yet (documented in
  KNOWN_LIMITATIONS). Tested by unit tests for the statistics, render
  tests for the new counts and a headless player test that toggles the
  overlay (screenshot `player-stats`); manual checks T1–T4.

### 26. Increment 26 — scene exposure

- Branch: `feat/exposure`
- Message: `feat: scene exposure in EV, edited in the Editor and shown by the CLI`
- Order: after 24 and 25 (same caveat: if they are still uncommitted, the renamed crate folders make
  separate commits hard; committing 24–26 together with `git add -A` is the simple option).
- Files: `crates/vulpes-core/src/{scene.rs,validate.rs}`, `crates/vulpes-render/src/{preview.rs,preview.wgsl,scene.rs}`,
  `crates/vulpes-render/tests/render.rs`, `crates/vulpes-editor/src/{app.rs,app/scene_ui.rs}`,
  `crates/vulpes-cli/src/main.rs`, `crates/vulpes-cli/tests/cli.rs`, `docs/ARCHITECTURE.md`, `docs/CLI.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `README.md`, `docs/STATUS.md`
- Checks (Windows 11, Rust 1.100.0): fmt ✔, clippy -D warnings ✔, test ✔ (229 tests), cargo deny ✔.
  Personal-path scan: clean.
- PR title: "Scene exposure"
- PR description: Scenes can set an exposure in EV in their
  `[environment]` table (written only when not 0, so existing files are
  unchanged). The renderer multiplies the lit colour by 2^EV before ACES
  tone mapping and scales the sky background the same way, in the
  Editor's scene view and in Vulpes Player. The Editor's Environment
  inspector has an Exposure field (one undo step per drag), validation
  rejects values that are not numbers or beyond ±16 EV, and
  `vulpes scene show` prints the environment with its exposure. Tested
  by core round-trip and validation tests, a render test comparing
  object and sky brightness at −2, 0 and +2 EV, an Editor screenshot test
  and CLI tests; manual check V11.
