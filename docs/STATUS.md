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
  (committed in `901fab8`).
- Increment 25 — performance overlay in Vulpes Player (F3, `toggle_stats`); 226 tests
  (committed in `901fab8`; GUI → `docs/MANUAL_TESTS.md` T1–T4).
- Increment 26 — scene exposure (EV) in `[environment]`, Editor and CLI; 229 tests
  (committed in `901fab8`; GUI → `docs/MANUAL_TESTS.md` V11).
- Increment 27 — Vulpes logo as window icon of every app and in the Hub navigation; 231 tests
  (committed in `55cee3e`; GUI → `docs/MANUAL_TESTS.md` L1–L3).

## In progress

### Increment 28 — fix: CI crash on Linux and Windows paths shown as `\\?\C:\…`

Owner request (2026-12-02): CI must pass on GitHub when this increment ends. Branch suggestion: `fix/ci-and-paths`.

**CI.** Run 46788469451 (commit `55cee3e`) failed only on `ubuntu-latest`: `vulpes-render --test render` died
with SIGSEGV after two tests. Flaky (the same tests passed on `901fab8`; logo commit did not touch render):
every render test creates its own wgpu instance + device in parallel on Mesa lavapipe, which is not safe
against concurrent instance/device creation and teardown. Fix: one process-wide lock held for the whole
life of each GPU test (render tests and the egui_kittest screenshot tests), poison-tolerant. Also bump
`actions/checkout` v4 → v5 (Node 20 deprecation annotation). The earlier failure (run 41837772226,
Windows GPU wait timeout) was already fixed in increment 24.

**Paths.** `Path::canonicalize` on Windows returns verbatim paths (`\\?\C:\Users\…`); the Hub shows them,
the CLI prints them, and a project registered with and without the prefix compares unequal. Fix: `dunce`
(CC0-1.0 OR MIT-0 OR Apache-2.0, no dependencies) strips the prefix whenever the path is representable
without it.

- [x] 1. GPU test lock: `vulpes-render` tests (`gpu()` returns a guard) and `vulpes-ui::testing`
      (`gpu_available_or_skip` → guard) at all GUI call sites; `actions/checkout@v5`.
      → `vulpes_render::headless::{GpuTestGuard, gpu_test_guard}` (static `Mutex`, poison-tolerant), re-exported
        by `vulpes-ui::testing`; GUI tests now start with
        `let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip(..) else { return };` (6 tests in 4 crates; the
        guard is bound first so it is released after the harness). Render tests wrap `HeadlessGpu` in a
        `TestGpu` (Deref) that holds the guard. Lavapipe cannot be reproduced on this Windows machine: the CI
        run after the owner's push is the real check.
- [x] 2. Workspace dependency `dunce` 1.0.5; every `canonicalize` in `vulpes-core` / `vulpes-app` →
      `dunce::canonicalize`; Hub registry simplifies paths stored by older versions on load; tests.
      → Hub `normalize` also simplifies paths of missing folders (`dunce::simplified`), so an old verbatim entry
        still matches. 2 tests (one Windows-only: an old registry with `\\?\` paths loads simplified and still
        blocks a duplicate import).
- [x] 3. Check remaining places that show or compare paths; Hub screenshot shows `C:\…`.
      → no `canonicalize` left outside tests; CLI paths come from `Project::discover` (now dunce). Hub
        screenshot shows `C:\Users\…\Desert-Racer`.
- [x] 4. Docs, full checks (also `--locked` like CI), "Ready to commit" entry; owner pushes and confirms the
      CI run is green.
      → README platform table: all three "builds and passes tests in CI" (run 43797034933 on `901fab8` was
        green on Linux, Windows and macOS; run 46788469451 green on Windows and macOS). KNOWN_LIMITATIONS
        Platforms updated.
      → `cargo deny` now failed locally: `pin-project-lite` 0.2.17 (via zbus/accesskit) was yanked after the
        last CI run, so the CI deny job would fail on any push. `cargo update -p pin-project-lite` → 0.2.19.
      → fmt ✔ clippy --locked -D warnings ✔ build --all-targets --locked ✔ test --locked ✔ (233) deny ✔;
        personal-path scan clean. Waiting for the owner's push to confirm CI (esp. ubuntu render tests).

## Next step

First: after the owner pushes increment 28, check the GitHub CI run (`gh run list --limit 3`, read-only); if a job
fails, fix it before anything else (owner requirement 2026-12-02: CI must be green at the end of each increment).
Then increment 29: pick the next non-reserved Stage 3 item (candidates: GPU timestamp queries for the overlay,
spot-light shadows, bloom on an HDR target, binary mesh cache in `.vulpes/cache/`, physics joints/triggers)
and write its steps under "In progress".
Increments may continue while earlier ones are uncommitted (owner decision 2026-11-03). Scripting, export targets, plugin ABI and networking
wait for the owner (§0.9). Owner, in parallel: push so CI runs, run `docs/MANUAL_TESTS.md`.

## Open questions / decisions for the owner

- ADR 0008 (own OS-dirs code instead of `directories`, to avoid an MPL-2.0
  transitive dependency) — decided without asking per your instruction; review if you prefer
  allowing MPL-2.0 instead.
- CI runs on push (see increment 28 for the last failure and its fix).
- The GitHub remote is already `eyboss202/vulpes-engine`; the crates' `repository` URL now matches it.

## Blockers

_None._

## Ready to commit

Increments 1–27 are committed (`e1e39a6`, `4256289`, `901fab8`, `55cee3e`).

### 28. Increment 28 — fix CI crash on Linux and Windows verbatim paths

- Branch: `fix/ci-and-paths`
- Message: `fix: serialize GPU tests (lavapipe crash in CI) and show Windows paths without the \\?\ prefix`
- Files: `.github/workflows/ci.yml`, `Cargo.toml`, `Cargo.lock`, `crates/vulpes-app/{Cargo.toml,src/hub.rs}`,
  `crates/vulpes-core/{Cargo.toml,src/ops.rs,src/project.rs,src/watch.rs}`,
  `crates/vulpes-render/{src/headless.rs,tests/render.rs}`, `crates/vulpes-ui/src/testing.rs`,
  `crates/{vulpes-editor,vulpes-hub,vulpes-material-studio,vulpes-player}/src/app.rs`, `README.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/STATUS.md`
- Checks (Windows 11, Rust 1.100.0): fmt ✔, clippy --locked -D warnings ✔, build --all-targets --locked ✔,
  test --locked ✔ (233 tests), cargo deny ✔. Personal-path scan: clean.
- After pushing: check that the "CI" run on GitHub is green on all five jobs (`gh run list --limit 1`).
- PR title: "Fix CI crash on Linux and Windows verbatim paths"
- PR description: The Linux CI job crashed with SIGSEGV in the render
  tests: every test created its own wgpu instance and device on parallel
  threads, which Mesa lavapipe does not survive reliably. GPU tests now
  take a process-wide lock (`vulpes_render::headless::gpu_test_guard`,
  used by the render tests and through `vulpes_ui::testing::gpu_test_or_skip`
  by the egui_kittest screenshot tests) and hold it until their device
  is dropped. On Windows, project paths were canonicalized to verbatim
  paths (`\\?\C:\...`) and shown that way in the Hub and the CLI; Vulpes
  now uses `dunce` (CC0-1.0 OR MIT-0 OR Apache-2.0) to canonicalize, and
  the Hub simplifies paths saved by older versions when it loads its
  list. Also updates the yanked `pin-project-lite` 0.2.17 to 0.2.19 (cargo
  deny failed on it), moves CI to `actions/checkout@v5` (Node 20
  deprecation), and records in the README that all three platforms
  build and pass the tests in CI.
