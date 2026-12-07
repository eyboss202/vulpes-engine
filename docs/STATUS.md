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
- Increment 28 — CI fix (GPU test lock for lavapipe) and Windows paths without `\\?\` (`dunce`); 233 tests
  (committed in `4b2f9d2`). CI result of that push not checked: `gh` is not logged in on this Linux machine.

## In progress

Owner request (2026-12-07): add the differentiating ideas to the plan (now in `docs/ROADMAP.md`,
"Planned differentiators") and keep developing, with priority on **performance** and **security**.
Order: 29 security hardening → 30 release-build optimization → 31 "Settle physics" in the Editor →
32 semantic scene diff (`vulpes scene diff`).

### Increment 29 — security hardening of untrusted inputs

Imported glTF files and textures come from outside the project and must never hang, exhaust memory or
crash the tools. Findings from a review (2026-12-07): (a) glTF nodes reached through several parents
(a DAG, which the glTF crate does not reject) are walked once per path → exponential time; (b) a primitive
without normals is unwelded (one vertex per index) *before* the vertex cap is checked → unbounded allocation;
(c) textures are decoded with the `image` crate's default limits (no dimension cap).
Branch suggestion: `fix/untrusted-input-hardening`.

- [ ] 1. glTF: each node visited once (a node reachable twice is an error), index count checked against the
      vertex cap before unwelding; tests with hostile files.
- [ ] 2. Textures: explicit decode limits (max dimension, max allocation) in validation and in the renderer; test.
- [ ] 3. `SECURITY.md`/docs: what untrusted input Vulpes accepts and the limits; checks; "Ready to commit".

### Increment 30 — optimized release builds

- [ ] 1. `[profile.release]`: thin LTO across crates, `codegen-units = 1`, debug info stripped; measure build
      time and binary size before/after; document in README (how to build optimized binaries).
- [ ] 2. Checks; "Ready to commit".

### Increment 31 — "Settle physics" in the Editor (planned differentiator D3)

Select objects with dynamic rigid bodies, run the physics simulation in the Editor until they come to rest,
and keep the resting transforms as one undo step (no Play mode round trip).

- [ ] 1. `vulpes-physics`: `settle(scene, entities, max_steps)` → resting transforms; tests (box falls onto ground).
- [ ] 2. Core edit op that applies a set of transforms as one undoable change; Editor action (menu + shortcut).
- [ ] 3. CLI `vulpes scene settle`; docs; manual tests; checks; "Ready to commit".

### Increment 32 — semantic scene diff (planned differentiator D2, first step)

- [ ] 1. `vulpes-core`: diff two scenes by entity UUID (added/removed/renamed/moved/components changed).
- [ ] 2. CLI `vulpes scene diff A B` (text + `--json`), usable as a Git `diff` driver (`docs/CLI.md`); tests.
- [ ] 3. Docs; checks; "Ready to commit".

## Next step

Continue with the first unticked step above. When `gh` is available, check the CI run of `4b2f9d2`
(`gh run list --limit 3`, read-only). Scripting, export targets, plugin ABI and networking wait for the
owner (§0.9).

## Open questions / decisions for the owner

- **Future license (owner, 2026-12-07): "when it is finished it will stop being open source."** This changes a
  fixed decision (`docs/MASTER_PROMPT.md` §0.10, ADR 0003) — nothing was changed in the license files.
  Facts to weigh: versions already published under MIT OR Apache-2.0 stay usable under those licenses forever
  (they cannot be withdrawn); as the copyright holder you can release *later* versions under another license;
  external contributions arrive under MIT OR Apache-2.0, which allows including them in a closed product if
  their notices are kept. Dependencies are permissive only, so closing the source is not blocked by them.
  Until you decide, the repository stays MIT OR Apache-2.0 and the README/CLAUDE.md rules stay as they are.
- ADR 0008 (own OS-dirs code instead of `directories`, to avoid an MPL-2.0
  transitive dependency) — decided without asking per your instruction; review if you prefer
  allowing MPL-2.0 instead.
- The GitHub remote is already `eyboss202/vulpes-engine`; the crates' `repository` URL now matches it.

## Blockers

_None._

## Ready to commit

Increments 1–28 are committed (`e1e39a6`, `4256289`, `901fab8`, `55cee3e`, `4b2f9d2`).

### Roadmap differentiators + serde_json security update

- Branch: `chore/roadmap-and-serde-json`
- Message: `chore: plan differentiators in the roadmap and update serde_json for RUSTSEC-2026-0649/0650`
- Files: `Cargo.toml`, `Cargo.lock`, `docs/ROADMAP.md`, `docs/STATUS.md`
- Why the update: `cargo deny` started failing on `serde_json` 1.0.154 (RUSTSEC-2026-0649 RawValue validation
  skip, RUSTSEC-2026-0650 stack overflow on untrusted input; glTF JSON is untrusted input) → 1.0.157.
  Without it the CI `deny` job fails on any push.
- Checks (Linux, Rust 1.99.1): fmt ✔, clippy --all-targets --locked -D warnings ✔, test --locked ✔
  (232 tests; the 233rd is Windows-only), cargo deny ✔. Personal-path scan of the diff: clean.
- Increments 29–32 are planned under "In progress" but not started (no code changes yet).
