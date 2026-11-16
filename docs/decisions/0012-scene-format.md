# ADR 0012 — Scene assets: a flat list of entities in TOML

Status: Accepted (format v0, unstable)

## Context

Stage 2 adds scene/world editing. A scene must be a human-readable text
asset with a UUID (§0.4), reference meshes and materials by UUID, merge
reasonably in version control, and be editable by the Editor, the CLI and
(later) other tools through shared core code.

## Decision

- A scene is `assets/scenes/<Name>.scene.toml`:

  ```toml
  format_version = 0
  id = "…"
  kind = "scene"
  name = "Main"

  [[entities]]
  id = "…"                       # stable entity UUID
  name = "Crate"
  parent = "…"                   # optional: another entity's id
  translation = [0.0, 0.5, 0.0]  # metres
  rotation = [0.0, 0.0, 0.0, 1.0] # unit quaternion x, y, z, w
  scale = [1.0, 1.0, 1.0]

  [entities.mesh_renderer]       # optional component
  mesh = "…"                     # mesh asset UUID
  material = "…"                 # optional material asset UUID

  [entities.light]               # optional component
  type = "directional"           # shines along the entity's -Z axis
  color = [1.0, 1.0, 1.0]        # linear RGB
  intensity = 3.0
  ```

- Entities are a **flat list**; hierarchy comes from `parent` ids, and
  list order is sibling order. This keeps TOML shallow (ADR 0005's
  concern about nesting does not arise) and makes diffs line-local.
- Components are optional typed tables on the entity rather than a
  generic component list: Stage 2 has two component types, and typed
  fields give precise validation. A generic component model can replace
  this in a later format version.
- Edit operations (add, remove with descendants, reparent with cycle
  check, duplicate with fresh ids) live in `vulpes-core::scene`, so the
  Editor and the CLI share them.
- Scenes are edited through the same document machinery as materials
  (undo/redo, lock, reload/conflict): `MaterialDocument` is generalised to
  `AssetDocument<T>`.

## Alternatives considered

- **Nested entity tables** (children inside parents): mirrors the tree,
  but deep TOML nesting is unreadable and reparenting rewrites large
  blocks.
- **JSON or RON for scenes**: no strong advantage for a flat list; one
  format for all assets keeps tooling simple.
- **Generic `[[entities.components]]` with a `type` field**: more
  extensible, weaker validation; deferred until there are more types.

## Consequences

- Invalid references (missing mesh/material, missing parent, cycles) are
  possible on disk and are reported by validation; loaders treat an
  entity with a missing or cyclic parent as a root.
- Merging two branches that both reorder entities may conflict; ids keep
  the result understandable.
