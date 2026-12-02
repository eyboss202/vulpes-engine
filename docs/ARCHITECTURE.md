# Vulpes Engine — Architecture

This document describes the architecture **as implemented**. Decisions
and their rationale are in `docs/decisions/`.

## Overview

```
 vulpes-hub   vulpes-editor   vulpes-material-studio   vulpes-player   vulpes (CLI)
     \            |                 |                   /
      \           |                 |                  /
       +----------+------ vulpes-ui (egui theme/widgets)
       |          |                 |
       |          +--- vulpes-render (wgpu preview renderer)
       |                            |
       +------------- vulpes-app (dirs, logging, launch contract, hub registry)
                                    |
                               vulpes-core (project/asset model, operations)
```

`vulpes-player` also uses `vulpes-physics` (Rapier, ADR 0016), which
depends only on `vulpes-core`.

Applications are separate processes (ADR 0004). They share data only
through project files on disk.

## Crates

See ADR 0006 for responsibilities. Current state:

| Crate | State |
|---|---|
| `vulpes-core` | implemented and tested (increment 2) |
| `vulpes-app` | implemented and tested (increment 3) |
| `vulpes-cli` (`vulpes`) | implemented, end-to-end tested (increment 3); see `docs/CLI.md` |
| `vulpes-ui` | theme + shared widgets (increment 4), ADR 0009; `shell` (window options, logo as window icon), `branding` (embedded logo images, `logo` widget), `testing` (headless screenshot helpers), `input` (`InputKey` ↔ egui keys/modifiers/pointer buttons, per-frame `ActionState`, key capture; ADR 0015) |
| `vulpes-hub` | Hub application (increment 5): `model.rs` (testable state/operations), `app.rs` (egui UI) |
| `vulpes-render` | wgpu material preview renderer (increment 6), egui-free; headless rendering for tests |
| `vulpes-material-studio` | Material Studio (increment 6): `model.rs` (open/lock/save/import/external changes), `app.rs` (egui UI) |
| `vulpes-player` | Vulpes Player (increment 15, ADR 0013): runs one scene full-window from its first camera with free-fly controls driven by the project's input actions (ADR 0015) and simulates its physics (ADR 0016) on a copy of the scene; reloads on file changes; F3 shows a performance overlay. `model.rs` (project, scene, input map, physics run/pause/restart, reload, start camera), `stats.rs` (rolling frame times and CPU time per section), `app.rs` (window, help and performance overlays) |
| `vulpes-physics` | Rigid-body physics (increment 23, ADR 0016), no UI types: `Simulation` builds a Rapier world from a scene's rigid bodies and colliders, steps at a fixed 60 Hz and writes dynamic poses back into a scene copy |
| `vulpes-editor` | Vulpes Editor (increments 7, 12): `model.rs` (asset selection, open scene + entity selection and edit operations, save, hand-off to Material Studio, validation, change polling), `app.rs` (egui_dock workspace: Assets, Hierarchy, Viewport, Inspector, Problems, Log), `app/scene_ui.rs` (Hierarchy, scene view, entity inspector) |

`vulpes-ui` also holds the pieces the Editor and Material Studio share:
`material_editor` (property editor for every §0.5 field),
`viewport::MaterialViewport` (the 3D preview inside egui),
`scene_view::SceneViewport` (scene rendering, orbit/pan/zoom, ray
picking against entity bounds, selection outline, transform gizmo,
clickable light/camera icons with their facing direction),
`gizmo` (move/rotate/scale handle math on a screen projection, unit
tested; a drag yields a new world transform that the view converts to
the parent's space),
`project_picker` (start screen without `--project`) and
`widgets::callout` (non-dismissible message for persistent states).

## Editing a material from two tools

Both tools open a material as a `MaterialDocument` (`vulpes-core`), which
holds the lock (or is read-only), undo history, and the reconciliation
with the file (`sync_with_disk`: silent reload when clean, conflict
prompt when dirty, missing/unreadable states). Each tool polls on
watcher events and every 2 s.

The Editor has one open scene (`SceneDocument`) and one selected asset
(`MaterialDocument` for materials). The Inspector shows the selected
entity or the selected asset, whichever the user touched last; Save,
Undo and Redo act on that document. Actions that would close a document
(open another scene, select another asset, close the project, quit) ask
about exactly the documents they close. The open material is passed to
the scene renderer as an override, so material edits show in the scene
before they are saved.

The Editor hands a material to Material Studio by releasing its lock,
launching the Studio with `--project/--asset`, and showing the material
read-only until the Studio has held and released the lock (or 20 s pass
without the Studio taking it). See ADR 0010.

## `vulpes-core` modules

| Module | Responsibility |
|---|---|
| `project` | Create/open projects, manifest parsing, format-version check, rename. |
| `asset` | `AssetId` (UUID v4), `AssetKind`, `CURRENT_FORMAT_VERSION`. |
| `material` | glTF 2.0 metallic-roughness material model, TOML load/save. |
| `names` | Display-name and file-name validation, `ProjectPath` (project-relative, `/`-separated, never escapes the project). |
| `validate` | `Issue`/`Severity`, material validation, texture file checks (exists, inside project, decodable PNG/JPEG). |
| `atomic` | Atomic save (temp + fsync + rename, backup kept until success). |
| `lock` | Advisory per-asset locks in `.vulpes/locks/`, stale-lock detection (pid + process start time). |
| `assetdb` | In-memory asset index, rescan with change list (added/modified/removed), duplicate-id detection. |
| `watch` | `notify`-based watcher on `assets/`, filters save artifacts and hidden files. |
| `ops` | Shared operations: create material/scene, save-as, find by id, import texture, import mesh, create mesh from glTF data, mesh bounds, rename asset, delete asset (to `.vulpes/trash/`), find references, assign new id, validate project. |
| `mesh` | Mesh assets (ADR 0011): `MeshAsset` descriptor (`*.mesh.toml`) and glTF 2.0 loading into one merged `MeshGeometry` (node transforms baked, normals/tangents generated when missing). |
| `scene` | Scene assets (ADR 0012, 0014): `Scene`/`Entity` (flat list, parent ids, TRS, mesh renderer, directional/point/spot light, camera, rigid body, collider), world transforms, collider ownership and world-space collider shapes (`Collider::in_world`, ADR 0016), edit operations (add, remove subtree, reparent keeping the world transform, duplicate). |
| `input` | Input actions (ADR 0015): `InputKey` (named keys, modifiers, mouse buttons), `InputMap` (`input.toml`: actions and bindings, built-in player actions with defaults, bind/unbind/add/remove/reset, conflicts), validation. |
| `history` | Snapshot undo/redo; the UI commits one step per finished interaction (e.g. one slider drag). |
| `document` | `AssetDocument<T: DocumentAsset>` (`MaterialDocument`, `SceneDocument`): an open asset with saved/current versions, undo/redo, its lock or read-only mode, save/save-as, and reconciliation with changes made on disk by other programs. Shared by Material Studio and the Editor. Crash recovery: editable documents write unsaved edits to `.vulpes/recovery/<uuid>.toml` (`autosave`, every 30 s in the GUIs) and offer them when reopened (`recovered`, `restore`); saving or discarding removes them. Read-only documents never write or offer recovery. |

## On-disk layout (format v0, ADR 0005)

```
MyGame/
├── vulpes-project.toml          # manifest
├── input.toml                  # optional, ADR 0015: input actions and their keys
├── .gitignore                  # ignores .vulpes/
├── assets/
│   ├── materials/
│   │   └── Red Brick.material.toml
│   ├── scenes/
│   │   └── Main.scene.toml     # ADR 0012: entities with parent ids
│   ├── meshes/                 # ADR 0011: one folder per imported mesh
│   │   └── Crate/
│   │       ├── Crate.mesh.toml # descriptor: id, name, source
│   │       └── Crate.glb       # the imported glTF file, untouched
│   └── textures/
│       └── brick.png
└── .vulpes/                     # derived data, never committed
    ├── trash/<time>-<uuid>/        # deleted assets, restorable by hand
    ├── locks/<asset-uuid>.lock
    └── recovery/<asset-uuid>.toml  # unsaved edits, for crash recovery
```

`vulpes-project.toml` (`default_scene` is optional: the scene the Editor
opens with the project):

```toml
format_version = 0
id = "1b0c6f2e-…"
name = "MyGame"
engine_version = "0.1.0"
```

`Red Brick.material.toml` (missing fields take glTF 2.0 defaults):

```toml
format_version = 0
id = "6f1c0d3e-…"
kind = "material"
name = "Red Brick"
base_color_factor = [0.8, 0.8, 0.8, 1.0]
base_color_texture = "assets/textures/brick.png"   # optional
metallic_factor = 0.0
roughness_factor = 0.5
normal_scale = 1.0
occlusion_strength = 1.0
emissive_factor = [0.0, 0.0, 0.0]
alpha_mode = "opaque"        # opaque | mask | blend
alpha_cutoff = 0.5
double_sided = false
# optional: metallic_roughness_texture, normal_texture,
#           occlusion_texture, emissive_texture
```

Lock file (`.vulpes/locks/<uuid>.lock`):

```toml
pid = 4242
process_start = 1762180000
application = "Material Studio"
acquired_at = 1762180123
```

## Change propagation

1. A tool saves an asset with `atomic_write` (temp file → rename).
2. The Editor's `ProjectWatcher` reports changed paths under `assets/`
   (temp/backup files are filtered out).
3. The Editor calls `AssetDatabase::rescan()`, which compares content
   fingerprints and returns `AssetChange`s keyed by path and carrying the
   asset UUID. A renamed file appears as `Removed` + `Added` with the same
   UUID.
4. If the Editor has unsaved edits to a changed asset, it must prompt
   (keep mine / load theirs) instead of overwriting.

This journey is covered at the data level by
`crates/vulpes-core/tests/journey.rs`.

## Launch contract (ADR 0004)

Applications start each other as independent processes:

- **Executables** live in one directory: `vulpes-hub`, `vulpes-editor`,
  `vulpes-material-studio`, `vulpes-player`, `vulpes` (plus `.exe` on
  Windows). The Editor's Run action starts `vulpes-player --project …
  --asset <scene>` (ADR 0013). A program
  looks for siblings next to its own executable. Override for
  development: `VULPES_BIN_DIR=/path/to/target/debug`.
- **Arguments** (every GUI application):
  - `--project <PATH>` — project folder or its `vulpes-project.toml`.
  - `--asset <UUID>` — asset to open; requires `--project`.
  - No arguments: the application shows its own start screen (Material
    Studio: a project/material picker).
- Arguments are passed as separate argv entries (no shell quoting).
- The launcher does not wait for the child; a background thread reaps it.
- A missing executable produces an actionable error naming the expected
  path and `VULPES_BIN_DIR`.

Implemented in `vulpes-app::launch` (`AppId`, `LaunchArgs`, `locate`,
`spawn`).

## Application data (outside projects)

`vulpes-app::dirs::AppDirs` (ADR 0008). `VULPES_HOME` relocates all of it.

| File | Contents |
|---|---|
| `<config>/hub.toml` | Known projects (path, name, id, last opened) and recent work. Read-modify-write on every change, saved atomically. |
| `<config>/settings.toml` | Default project location, UI scale. |
| `<logs>/<app>.log` | Per-application log (moved to `.old.log` above 5 MB). |

Removing a project from the Hub edits only `hub.toml`.

## GUI application structure

Each GUI binary follows the same pattern:

- `main.rs`: parse `clap` arguments (`LaunchArgs` where relevant), detect
  `AppDirs`, initialize logging, build the model, run eframe with
  `vulpes_ui::shell::native_options`.
- `model.rs`: state and operations with no egui types, unit-tested.
- `app.rs`: draws the UI, collects user intents as `Action`s and applies
  them after drawing (avoids borrow conflicts, keeps logic in the model).
  Starting other apps goes through `vulpes_app::launch::Launcher`
  (`SystemLauncher` in the binaries, a fake in tests).
- Headless screenshot tests (`egui_kittest` with the wgpu renderer) render
  each main view to `target/screenshots/` and skip with a message when no
  GPU adapter exists.

## Rendering (`vulpes-render`)

- `PreviewRenderer` owns the WGSL pipelines (opaque/blend ×
  single/double-sided, plus a background gradient), the three preview
  meshes (UV sphere, cube, plane — with tangents) and 1×1 fallback
  textures. It takes the caller's `wgpu::Device`/`Queue`: eframe's in the
  apps, `HeadlessGpu` in tests.
- Shading: glTF 2.0 metallic-roughness (GGX, height-correlated Smith,
  Schlick Fresnel), one directional light and a two-color hemispherical
  ambient term. Base color and emissive textures are sRGB; the others are
  linear. Mip chains are generated on the CPU; images larger than 2048 px
  are downscaled for the preview only.
- `GpuMaterial` holds one material's uniform and textures. Factor edits
  only rewrite the uniform; texture changes rebuild it. `TextureCache`
  decodes each image once and reloads it when its size or mtime changes.
- Each draw has an object uniform (model matrix and normal matrix,
  bind group 2). `PreviewObject` is either a built-in shape at its
  natural size or an uploaded `GpuMesh` (from `MeshGeometry`), centred
  and scaled to fit the view.
- `render_items` draws many objects in one pass: object transforms live in
  one uniform buffer addressed with dynamic offsets (grown on demand);
  opaque and masked objects are drawn first, blended ones back to front.
- `scene::SceneRenderer` draws a `Scene`: it resolves mesh and material
  UUIDs through the `AssetDatabase`, caches GPU meshes (reloaded when the
  glTF file changes) and materials (factor edits update the uniform only),
  accepts unsaved material overrides, lights the scene with its first
  directional light, and reports world bounds (for camera framing and
  picking), counts (objects, triangles, lights used and left out,
  shadows; shown by the player's performance overlay) and problems
  (missing assets) instead of failing.
- Renderers take any `Camera` (view-projection + eye): `OrbitCamera` in
  editor views, `FlyCamera` (first person, built from an entity transform)
  in the player.
- Environment: scenes may define `[environment]` (sky, horizon and ground
  colours, intensity, optional `exposure` in EV). It lights objects through
  a three-colour gradient (diffuse by the normal, specular by the
  reflection vector, blurred with roughness) and is drawn as the
  background of scene views and the player. The exposure multiplies the
  lit colour by 2^EV before ACES tone mapping and scales the sky
  background the same way (`Lighting::exposure`).
- Lights: the scene's first directional light (with shadows) plus up to
  8 point/spot lights in a uniform array (glTF `KHR_lights_punctual`
  attenuation, smooth spot cones), collected by `scene_lighting`.
- Shadows (scenes only, `Lighting::shadows`): a depth pass renders the
  opaque and masked objects from the directional light into a 2048²
  shadow map with an orthographic box fitted to everything drawn; the
  main shader samples it with 3×3 PCF and depth + normal-offset bias.
- Scene and preview renders use 4× MSAA (resolved into the sampled
  texture). Scene views draw a ground grid: one quad under the camera
  whose lines are computed per pixel and fade with distance; objects
  resting on y = 0 hide it.
- `OrbitCamera::framing` fits any bounding sphere; near/far planes follow
  the zoom range; `pan` moves the target with the pointer.
- `PreviewTarget` is an offscreen sRGB color + depth target with an extra
  non-sRGB view. `vulpes-ui::viewport` registers that view as an egui
  texture (ADR 0002) and re-renders only when the material, camera, shape
  or size changes.
- Tests (`crates/vulpes-render/tests/render.rs`) render real images
  headlessly (software adapter when there is no GPU, skipped with a
  message when there is none) and check pixels; images go to
  `target/screenshots/render-*.png`.
