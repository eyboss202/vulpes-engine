# `vulpes` command-line interface

The CLI exposes the same project operations as the GUI applications
(they share `vulpes-core`). It never needs a GPU, a window, AI services or
an account.

```
vulpes [--json] <command>
```

Commands that work on a project accept `--project <PATH>` (`-p`). Without
it, the project containing the current directory is used (the nearest
folder upwards with a `vulpes-project.toml`).

| Command | What it does |
|---|---|
| `vulpes new <PATH> [--name <NAME>]` | Create a project in `PATH` (must not exist or be empty). The name defaults to the folder name. |
| `vulpes info` | Name, id, path, format version, asset count, default scene. |
| `vulpes assets` | List assets: id, kind, path (unreadable files are flagged). |
| `vulpes validate` | Check every asset and texture reference. |
| `vulpes material new <NAME> [--folder <PROJECT_PATH>]` | Create a material (default folder `assets/materials`). |
| `vulpes material show <UUID>` | Print a material as TOML (or JSON with `--json`). |
| `vulpes mesh import <FILE> [--name <NAME>]` | Import a `.glb`/`.gltf` file as a mesh asset into `assets/meshes/<NAME>/` (ADR 0011). Broken files are rejected before anything is copied. |
| `vulpes scene new <NAME> [--folder <PROJECT_PATH>]` | Create a scene with a sun light (default folder `assets/scenes`, ADR 0012). |
| `vulpes scene show <UUID>` | Print a scene's environment (sky light, exposure) and entity tree (meshes, materials, lights, cameras, rigid bodies, colliders); the full scene with `--json`. |
| `vulpes mesh show <UUID>` | Print a mesh descriptor and its geometry statistics (vertices, triangles, bounds, ignored parts). |
| `vulpes asset rename <FILE> <NAME>` | Rename an asset's file and name; the UUID (and every reference) stays valid. Meshes imported by Vulpes move with their folder. Refused while a tool has the asset open. |
| `vulpes asset delete <FILE>` | Move an asset to `.vulpes/trash/<time>-<uuid>/` (restore by moving it back); warns about scene references it breaks. |
| `vulpes asset refs <UUID>` | List the scenes and entities that use an asset as mesh or material. |
| `vulpes asset new-id <FILE>` | Give an asset file (material, mesh or scene) a new UUID (fixes copied files that share an id). `FILE` is relative to the project folder. |
| `vulpes input show` | List the project's input actions (`input.toml`, ADR 0015) with their keys, marking built-in and project actions and warning about keys that trigger several actions. |
| `vulpes input keys` | List the key and mouse button names that can be bound (case is ignored). |
| `vulpes input bind <ACTION> <KEY>...` | Bind keys to an action; a new action name creates a project action (lowercase letters, digits and `_`). |
| `vulpes input unbind <ACTION> [<KEY>...]` | Remove the given keys from an action, or all of its keys. |
| `vulpes input remove <ACTION>` | Remove a project action. Built-in actions cannot be removed, only unbound. |
| `vulpes input reset` | Restore the default bindings of the built-in actions; project actions are kept. |

## Output

- Text output is for people and may change.
- With `--json`, stdout contains exactly one JSON object with an `ok`
  field. On failure: `{"ok": false, "error": {"message": "..."}}`.
- Validation issues have a stable `code` (`texture-invalid`,
  `duplicate-id`, `asset-unreadable`, `value-out-of-range`,
  `name-empty`, `mesh-source-missing`, `mesh-source-invalid`,
  `mesh-invalid`, `mesh-partial`, `scene-duplicate-entity`,
  `scene-missing-parent`, `scene-parent-cycle`, `scene-invalid-transform`,
  `scene-zero-scale`, `scene-missing-mesh`, `scene-missing-material`,
  `scene-wrong-kind`, `project-default-scene-missing`, `input-unreadable`, `input-invalid`,
  `input-duplicate-action`, `input-key-conflict`), a `severity` (`error`/`warning`), a `message` and
  optionally `file` and `asset`.

The CLI is pre-alpha: command names and JSON fields may still change;
changes will be noted in `docs/STATUS.md` until a stable interface is
declared.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | `validate` found at least one error. |
| 2 | Usage error (unknown command, missing argument). |
| 3 | The operation failed (not a project, unreadable file, invalid input). |

## Examples

```sh
vulpes new "My Game"
cd "My Game"
vulpes material new "Red Brick"
vulpes --json assets
vulpes validate || echo "fix the reported problems"
vulpes input bind jump Space
```
