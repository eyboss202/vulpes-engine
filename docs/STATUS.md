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
- Increment 22 — input actions (ADR 0015): `input.toml`, `aupus input …`, player controls via actions, Editor Input settings; 213 tests
  (awaiting owner commit; GUI → `docs/MANUAL_TESTS.md` I1–I7, P3).
- Increment 23 — rigid-body physics (ADR 0016, Rapier): rigid body + collider components, `aupus-physics`,
  simulation in Aupus Player (P pause, Backspace restart), Editor Inspector sections + collider outline; 224 tests
  (awaiting owner commit; GUI → `docs/MANUAL_TESTS.md` F1–F8).

## In progress

### Increment 22 — input mapping (Stage 3 "Input")

Project-wide input actions (`input.toml` at the project root, ADR 0015), used by Aupus Player instead of
hard-coded keys, editable from the CLI and the Editor's Project Settings. Branch suggestion: `feat/input-map`.

- [x] 1. Housekeeping: drop committed "Ready to commit" entries (all in `e1e39a6 Build v1.0`), fix stale
      KNOWN_LIMITATIONS "General" line, add `repository` URL to `Cargo.toml` (remote now exists).
      → done; every crate inherits `repository.workspace = true`.
- [x] 2. Core `input` module: `InputKey` (keyboard, modifiers, mouse buttons; string names), `InputMap`
      (actions with name + bindings), defaults for the player actions, load/save (atomic, format version),
      validation (names, duplicates); unit tests.
      → `aupus_core::input`; missing built-ins get defaults on load (unbind = keep with `keys = []`);
        conflicts are warnings; `validate_project` includes it. 6 tests.
- [x] 3. `ops` + CLI: `aupus input show [--json]`, `aupus input bind <action> <key>...`,
      `aupus input unbind <action> [<key>...]`, `aupus input reset`; validation includes `input.toml`; tests.
      → also `aupus input keys` and `aupus input remove`; load/save live on `InputMap` (no extra ops). docs/CLI.md done.
- [x] 4. `aupus-ui::input`: `InputKey` ↔ egui key/modifier/pointer mapping, `ActionState` (held/pressed) from
      egui input; tests.
      → modifiers held via `InputState::modifiers`; taps within one frame count; `captured_key` for capture
        fields. Headless egui tests need `Event::ModifiersChanged` (RawInput has no `modifiers` field in 0.36).
- [x] 5. Player: load map at open + on file change; movement/sprint/reset/help via actions; help overlay lists
      bindings and highlights held actions; tests + screenshot.
      → `Player::poll_input` checks `input.toml` mtime on the 1 s forced poll; invalid file → defaults + orange note.
        Drag-to-look stays on mouse drag (not an action). Screenshot `player-input-help`.
- [x] 6. Editor: Project Settings "Input" section (actions, key chips, press-a-key capture, remove binding,
      add/remove custom action, reset defaults), undo not needed (direct save like other settings); tests.
      → `EditorModel::edit_input` re-reads the file before each edit (keeps CLI edits), never writes over an
        invalid file; shortcuts are paused while a key is being captured. Screenshot `editor-input`.
- [x] 7. ADR 0015, docs (ARCHITECTURE, CLI.md, KNOWN_LIMITATIONS, MANUAL_TESTS, README), full checks,
      "Ready to commit" entry.
      → fmt ✔, clippy -D warnings ✔, test ✔ (213 tests), cargo deny ✔; personal-path scan clean.

### Increment 23 — rigid-body physics (Stage 3 "Physics")

Scene entities gain optional rigid body + collider components; Aupus Player simulates them (Rapier,
Apache-2.0) so dynamic objects fall and collide. New crate `aupus-physics` (no UI types). ADR 0016.
Branch suggestion: `feat/physics`.

- [x] 1. Dependency check: `rapier3d` tree passes `cargo deny` (licenses, bans); pick version; crate skeleton.
- [x] 2. Core: `RigidBody` (dynamic/static/kinematic, mass) and `Collider` (box/sphere/capsule, size, friction,
      restitution) components in `*.scene.toml` (written only when used); validation; tests.
      → a collider belongs to the nearest body on itself/ancestors (`Scene::collider_owners`), else static;
        `Collider::fitted` / `set_shape` / `local_bounds`; warning `physics-body-without-collider`.
- [x] 3. `aupus-physics`: build a world from a `Scene` (world transforms, colliders fitted to scale), step at a
      fixed 60 Hz, write poses back to a runtime copy of the scene; tests (falling box rests on ground).
      → rapier3d 0.36 (`PhysicsWorld`); colliders get body mass / count; `advance` caps at 4 steps/frame;
        kinematic bodies are not moved yet (no game logic). 4 tests.
- [x] 4. Player: simulate while running; built-in actions `pause_physics` (P) and `restart` (Backspace)
      reset the simulation; reload restarts it; overlay shows state; tests.
      → `Player::{restart, advance, current_scene, physics_status}`; physics only when a body/collider exists;
        the loaded scene is never changed (runs on a copy). Screenshot `player-physics`.
- [x] 5. Editor: Inspector sections for Rigid body and Collider (add/remove, fit collider to mesh bounds),
      Add ▾ physics presets not needed; collider outline in the scene view; tests.
      → core `Collider::in_world` / `WorldShape` shared by physics and the green outline (selected entity's
        colliders + those of its body); `ops::mesh_bounds`; `EditorModel::{add_collider, fit_collider_to_mesh}`
        (one undo step each). Input test harness made taller (two more built-in actions). Screenshot `editor-physics`.
- [x] 6. ADR 0016, docs (ARCHITECTURE, KNOWN_LIMITATIONS, MANUAL_TESTS, README, THIRD_PARTY_NOTICES if needed),
      full checks, "Ready to commit" entry.
      → THIRD_PARTY_NOTICES unchanged (crates are covered by `cargo deny`); ADR 0015 wording updated (11 built-ins);
        `aupus scene show` lists bodies/colliders. fmt ✔ clippy ✔ test ✔ (224) deny ✔; personal-path scan clean.

## Next step

Increment 24: pick the next non-reserved Stage 3 item (candidates: spot-light shadows, exposure/post-processing,
binary mesh cache in `.aupus/cache/`, profiling overlay in the player, physics joints/triggers) and write its steps
under "In progress".
Increments may continue while earlier ones are uncommitted (owner decision 2026-11-03). Scripting, export targets, plugin ABI and networking
wait for the owner (§0.9). Owner, in parallel: push so CI runs, run `docs/MANUAL_TESTS.md`.

## Open questions / decisions for the owner

- ADR 0008 (own OS-dirs code instead of `directories`, to avoid an MPL-2.0
  transitive dependency) — decided without asking per your instruction; review if you prefer
  allowing MPL-2.0 instead.
- CI has never run (the `origin` remote exists; no run seen yet). Platform status in README stays "untested" until it does.

## Blockers

_None._

## Ready to commit

Increments 1–21 are in `e1e39a6 Build v1.0`.

### 22. Increment 22 — input actions

- Branch: `feat/input-map`
- Message: `feat: project input actions used by Aupus Player, editable from the CLI and the Editor`
- Files: `Cargo.toml`, `crates/*/Cargo.toml` (`repository.workspace = true`),
  `crates/aupus-core/src/{input.rs,error.rs,lib.rs,ops.rs}`, `crates/aupus-cli/src/main.rs`,
  `crates/aupus-cli/tests/cli.rs`, `crates/aupus-ui/src/{input.rs,lib.rs}`,
  `crates/aupus-player/src/{app.rs,model.rs}`, `crates/aupus-editor/src/{app.rs,model.rs}`,
  `docs/decisions/0015-input-actions.md`, `docs/decisions/README.md`, `docs/ARCHITECTURE.md`, `docs/CLI.md`,
  `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `README.md`, `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (213 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Input actions"
- PR description: Projects get an optional `input.toml` (ADR 0015) of named
  actions bound to keys, modifiers and mouse buttons. Nine built-in actions
  drive Aupus Player's fly controls, which no longer hard-code keys; project
  actions are shown (highlighted while held) in the player's help so
  bindings can be tried. `aupus input show|keys|bind|unbind|remove|reset`
  edits the map, and the Editor's Project tab has an Input section where
  keys are bound by pressing them. Validation reports invalid files and keys
  that trigger several actions; tools never overwrite an invalid file, and a
  running player picks up changes within a second. Also adds the repository
  URL to the crate manifests.

### 23. Increment 23 — rigid-body physics

- Branch: `feat/physics`
- Message: `feat: rigid-body physics (Rapier) simulated in Aupus Player, edited in the Editor`
- Overlap with 22: increments 22 and 23 touch several of the same files (`Cargo.toml`, `Cargo.lock`,
  `crates/aupus-core/src/{input.rs,lib.rs,ops.rs}`, the player and editor sources, CLI, most docs). Simplest:
  commit both together on one branch (e.g. `feat/input-and-physics`, message
  `feat: input actions and rigid-body physics`), or split with `git add -p`.
- Files: `Cargo.toml` (`rapier3d`, `aupus-physics`), `Cargo.lock`, `crates/aupus-physics/` (new),
  `crates/aupus-core/src/{scene.rs,validate.rs,ops.rs,lib.rs,input.rs}`,
  `crates/aupus-player/{Cargo.toml,src/model.rs,src/app.rs}`,
  `crates/aupus-editor/src/{app.rs,app/scene_ui.rs,model.rs}`, `crates/aupus-ui/src/scene_view.rs`,
  `crates/aupus-cli/src/main.rs`, `crates/aupus-cli/tests/cli.rs`,
  `docs/decisions/0016-rigid-body-physics.md` (new), `docs/decisions/{README.md,0015-input-actions.md}`,
  `docs/ARCHITECTURE.md`, `docs/CLI.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/MANUAL_TESTS.md`, `README.md`,
  `docs/STATUS.md`
- Checks: fmt ✔, clippy -D warnings ✔, test ✔ (224 tests), cargo deny ✔. Personal-path scan: clean.
- PR title: "Rigid-body physics"
- PR description: Scene entities can have a rigid body (dynamic, static or
  kinematic, with a mass) and a collider (box, sphere or capsule, with
  centre, friction and bounciness), written to `*.scene.toml` only when used
  (ADR 0016). A collider belongs to the rigid body on its entity or nearest
  ancestor, so bodies can be built from child shapes. The new `aupus-physics`
  crate builds a Rapier world from a scene and steps it at a fixed 60 Hz;
  Aupus Player simulates the running scene on a copy, with built-in actions
  to pause (P) and restart (Backspace), and restarts when the scene file
  changes. In the Editor, the Inspector gains Rigid body and Collider
  sections (with *Fit to mesh*), and the selected object's colliders are
  drawn as green wireframes using the same world-shape rule as the
  simulation. Validation checks masses, sizes and bounciness and warns about
  bodies without colliders; `aupus scene show` lists the new components.
