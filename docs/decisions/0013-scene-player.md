# ADR 0013 — Running scenes in a separate `vulpes-player` process; camera component

Status: Accepted

## Context

Stage 2 asks for a play/test workflow. Vulpes has no game logic or
scripting yet (the scripting language is a Stage 3 decision reserved for
the owner), so "playing" a scene today means seeing it as a player would:
full window, no editor overlays, from a chosen viewpoint, moving around
it. The workflow should already have the shape the real runtime will
have later.

## Decision

- A new executable **`vulpes-player`** (fifth binary, alongside ADR 0004's
  four) opens one scene: `vulpes-player --project <path> --asset <scene-uuid>`
  (the standard launch contract). It is a runtime, not a tool: no
  editing, no Hub entry.
- The Editor's **Run** action (F5) asks to save the open scene if it has
  unsaved changes, then launches the player as an independent process
  through the `Launcher` abstraction. The Editor keeps running; a crash
  in the player cannot take the Editor down.
- The player watches the project and reloads the scene, meshes and
  materials when files change, so "edit in the Editor, save, look in the
  player" is a tight loop without restarting.
- Scenes gain a **camera component** (`[entities.camera]`,
  `fov_y_degrees`, looking along the entity's −Z axis like lights). The
  player starts at the first camera entity; without one it frames the
  whole scene. The player's free-fly controls (WASD/QE, right-drag to
  look) are a testing aid, not game input.
- The renderer accepts any camera through a small `Camera` trait (view-
  projection and eye position), implemented by the orbit camera (editor
  views) and a new fly camera (player).

## Alternatives considered

- **Play mode inside the Editor window**: no extra binary, but couples
  the future runtime to the editor process and UI, and a runtime crash
  would lose editor work.
- **Wait for scripting before any play workflow**: leaves Stage 2 without
  a way to see a scene as a player would.

## Consequences

- One more binary to build and ship; the launch contract and
  `VULPES_BIN_DIR` apply unchanged.
- The player uses eframe/egui for its window today; when the runtime grows
  (input, game loop, scripting) it may move to a dedicated window loop
  without changing how the Editor launches it.
