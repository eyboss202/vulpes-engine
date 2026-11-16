# ADR 0015 — Input actions in `input.toml`

Status: Accepted (format v0, unstable)

## Context

Stage 3 lists input as an engine capability. Vulpes Player hard-coded its
fly controls (WASD, Q/E, Shift, R, H). Games need their own controls,
and future game logic (the scripting language is still an owner
decision, §0.9) should ask about *actions* rather than specific keys, so
that projects and players can rebind them.

## Decision

- A project's input map lives in `input.toml` next to
  `vulpes-project.toml`. It is project configuration, not an asset: it has
  no UUID, is not indexed or locked, and is optional. A missing file means
  the defaults.

  ```toml
  format_version = 0

  [[action]]
  name = "move_forward"
  keys = ["W", "ArrowUp"]

  [[action]]
  name = "jump"
  keys = ["Space"]
  ```

- An action has a name (lowercase ASCII letters, digits and `_`,
  starting with a letter, so it can be used as an identifier) and a list
  of bindings. Any bound key activates the action. Bindings are named
  keys: letters, digits (`0`–`9`), `F1`–`F12`, arrows, editing and
  punctuation keys, the modifiers `Shift`, `Ctrl`, `Alt` (either side)
  and `MouseLeft`, `MouseRight`, `MouseMiddle`. Names are matched
  without regard to case; `vulpes input keys` lists them.
- **Built-in actions** drive Vulpes Player (`move_forward`,
  `move_back`, `move_left`, `move_right`, `move_up`, `move_down`,
  `sprint`, `reset_view`, `toggle_help`, and since ADR 0016
  `pause_physics` and `restart`, and since increment 25 `toggle_stats`
  for the performance overlay). They always exist: built-ins
  missing from the file get their default keys on load, so unbinding
  one means keeping it with `keys = []`. They cannot be removed. Other
  actions are the project's own; for now the player only shows them
  (highlighted while held) so their bindings can be tried out.
- A key bound to several actions triggers all of them; validation
  reports this as a warning (`input-key-conflict`). Unknown keys, invalid
  names and newer format versions make the file invalid
  (`input-invalid`); tools then use the default controls and never
  overwrite the file.
- The model lives in `vulpes_core::input` (`InputKey`, `InputMap`). The
  egui mapping and per-frame action state (`ActionState`: held, pressed
  this frame, axes) live in `vulpes_ui::input`, so a future runtime can
  reuse the core model without egui.
- Every edit (CLI, Editor) reads the file, changes it and saves it
  atomically, so edits from different tools are not lost. Running
  players pick up changes within about a second (they check the file's
  modification time; the project watcher only covers `assets/`).

## Alternatives considered

- A section in `vulpes-project.toml`: mixes frequently edited bindings
  with identity data that the Hub and every tool read; a separate file
  keeps diffs and merge conflicts small.
- An asset kind with a UUID: several input maps per project (per
  platform or player) are not needed yet; the file can become an asset
  later without changing the action model.
- Axis bindings (gamepad sticks, mouse movement) and modifier chords
  (`Ctrl+S`): not needed by the player; actions can gain them later in a
  backwards-compatible way (new optional fields).
