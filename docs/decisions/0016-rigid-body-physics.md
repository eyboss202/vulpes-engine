# ADR 0016 — Rigid-body physics with Rapier

Status: Accepted (format v0, unstable)

## Context

Stage 3 lists physics as an engine capability. Scenes (ADR 0012) can be
built in the Editor and run in Vulpes Player (ADR 0013), but nothing
moves. The master prompt (§ alternatives) allows adopting focused
libraries such as a physics engine through an ADR, as long as Vulpes
keeps its own data model and architecture.

## Decision

- **Library:** [Rapier](https://rapier.rs) (`rapier3d` 0.36,
  Apache-2.0), wrapped by a new crate `vulpes-physics` with no UI types.
  Its dependency tree passes `cargo deny` (licenses and bans). Rapier
  is pure Rust, cross-platform, actively maintained, and deterministic
  for a given platform and build.
- **Components** on scene entities, written to `*.scene.toml` only when
  used:

  ```toml
  [entities.rigid_body]
  type = "dynamic"        # dynamic | static | kinematic
  mass = 2.0              # kg, default 1 (omitted when 1)

  [entities.collider]
  shape = "box"           # box | sphere | capsule
  size = [1.0, 1.0, 1.0]  # box (full extents); radius / height for the others
  center = [0.0, 0.5, 0.0]
  friction = 0.5          # default 0.5
  restitution = 0.0       # bounciness 0..1, default 0
  ```

  Dimensions are in the entity's local units and scale with it. A sphere
  grows with the largest scale axis; a capsule (along local Y) takes its
  radius from the larger of the X and Z scales.
  `Collider::in_world` holds this rule, used by both the simulation and
  the Editor's collider outline, so what is drawn is what collides.
- **Ownership:** a collider belongs to the rigid body on its entity or
  on its nearest ancestor (`Scene::collider_owners`), so a body can be
  made of several child shapes. A collider without a body is static. A
  dynamic body's mass is spread evenly over its colliders; a body with
  no collider is a warning (`physics-body-without-collider`).
- **Simulation:** `vulpes_physics::Simulation` is built from a scene's
  world transforms and steps at a fixed 60 Hz (at most 4 steps per
  frame, so a slow frame slows the simulation rather than piling up
  work). It writes the poses of dynamic bodies back into a *copy* of
  the scene, converting to each entity's parent space and keeping its
  scale. The saved scene and the Editor never change.
- **Vulpes Player** simulates while running. Two built-in input actions
  (ADR 0015) control it: `pause_physics` (P) and `restart` (Backspace).
  Reloading a changed scene restarts the simulation. The help overlay
  shows the state, the body and collider counts and the simulated time.
- **Vulpes Editor**: Inspector sections for Rigid body and Collider
  (Add component ▾, shape-specific fields, *Fit to mesh* using the mesh
  bounds, Remove); the selected entity's colliders, and those belonging
  to its body, are drawn as green wireframes in the scene view.
  Physics does not run inside the Editor; Run (F5) opens the player.

## Consequences

- Kinematic bodies exist in the format but stay in place until game
  logic (scripting, an owner decision) can move them.
- No joints, triggers, collision layers, continuous collision detection
  or mesh colliders yet; each needs format additions.
- `vulpes-player` now depends on Rapier (larger binary, longer clean
  build); the Editor and other tools do not.

## Alternatives considered

- **Own physics code:** a rigid-body solver with stable stacking and
  friction is a large, specialised project; not worth it before games
  can be made at all.
- **Jolt or PhysX through bindings:** mature, but C++ toolchains and
  build friction on every platform (ADR 0001), and unsafe FFI.
- **avian (Bevy physics):** tied to Bevy's ECS; Vulpes has its own scene
  model.
- **Running physics in the Editor viewport:** useful later (simulate
  and keep results), but needs a separate runtime copy and undo rules;
  the player already covers trying it out.
