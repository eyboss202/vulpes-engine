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

## In progress

### Increment 27 — Vulpes logo (owner provided `Logo/Vulpes-Engine-logo.png`, 2026-11-22)

The owner created the logo, so using it is not a reserved decision; no trademark/brand policy is written
(that stays reserved, §0.9). The original stays untouched in `Logo/` as the master file.
Branch suggestion: `feat/logo`.

- [x] 1. Derived assets in `crates/vulpes-ui/assets/logo/`: the orange rounded square cropped out of the black
      margin, corners transparent, at 256 px (window icon + in-app) and 64 px; generation script kept in-repo.
      → `make_icons.py` (Pillow): red channel / 245 = coverage (orange and white both have R ≥ 245, margin is
        black), un-premultiplied, cropped (920×887), centred on a square canvas, Lanczos resize.
- [x] 2. `vulpes-ui::branding`: embedded PNGs, `app_icon()` → `egui::IconData`, `logo(ui, size)` widget;
      `shell::native_options` sets the icon for Hub, Editor, Material Studio and Player; tests.
      → `image` crate (already a workspace dependency) decodes; texture cached in egui temp data per size class
        (64 px image up to 64 physical px). 2 tests.
- [x] 3. Hub: logo beside the "Vulpes Hub" title; screenshot test still passes.
      → 30 pt logo + title on one row, badge/version below (a 44 pt logo made the title wrap in the 190 pt nav).
        Not repeated on the home view (same screen already shows it).
- [x] 4. Docs: README (logo at the top, name/logo not covered by the code license), THIRD_PARTY_NOTICES
      (project-owned asset note), KNOWN_LIMITATIONS (no executable/file icon on Windows yet), MANUAL_TESTS;
      full checks, "Ready to commit" entry.
      → MANUAL_TESTS L1–L3. fmt ✔ clippy ✔ test ✔ (231) deny ✔; personal-path scan clean.
        Windows note: one test run failed with "Acesso negado (os error 5)" / LNK1104 on the freshly linked
        `vulpes-core` test exe (file left delete-pending, no Vulpes process running — likely antivirus); the
        rest of the workspace ran meanwhile and a later `cargo test -p vulpes-core` passed.
      → Owner request: master renamed `Logo/Vulpus-Engine-logo.png` → `Logo/Vulpes-Engine-logo.png` (spelling);
        script and THIRD_PARTY_NOTICES updated; regenerated images are byte-identical.

## Next step

Increment 28: pick the next non-reserved Stage 3 item (candidates: GPU timestamp queries for the overlay,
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

Increments 1–26 are committed (`e1e39a6`, `4256289`, `901fab8`).

### 27. Increment 27 — Vulpes logo

- Branch: `feat/logo`
- Message: `feat: Vulpes logo as window icon and in the Hub`
- Files: `Logo/Vulpes-Engine-logo.png` (owner's master), `crates/vulpes-ui/assets/logo/{make_icons.py,
  vulpes-logo-256.png,vulpes-logo-64.png}` (new), `crates/vulpes-ui/src/branding.rs` (new),
  `crates/vulpes-ui/{Cargo.toml,src/lib.rs,src/shell.rs}`, `Cargo.lock`, `crates/vulpes-hub/src/app.rs`,
  `README.md`, `THIRD_PARTY_NOTICES.md`, `docs/{ARCHITECTURE.md,KNOWN_LIMITATIONS.md,MANUAL_TESTS.md,STATUS.md}`
- Checks (Windows 11, Rust 1.100.0): fmt ✔, clippy -D warnings ✔, test ✔ (231 tests), cargo deny ✔.
  Personal-path scan: clean.
- PR title: "Vulpes logo"
- PR description: Adds the Vulpes logo. The owner's master image stays
  in `Logo/`; `crates/vulpes-ui/assets/logo/make_icons.py` derives
  256 px and 64 px versions with the black margin removed and
  transparent rounded corners. The new `vulpes-ui::branding` module
  embeds them, provides the window icon used by Vulpes Hub, Vulpes
  Editor, Material Studio and Vulpes Player (replacing the empty icon
  set so far), and a `logo` widget, now shown next to the title in the
  Hub's navigation. The README shows the logo and states that the code
  license grants no rights to the Vulpes name or logo; the logo is
  listed under project assets in THIRD_PARTY_NOTICES. Executables have
  no embedded file icon yet (KNOWN_LIMITATIONS). Tested by unit tests
  for the embedded images and the Hub screenshot test; manual checks
  L1–L3.
