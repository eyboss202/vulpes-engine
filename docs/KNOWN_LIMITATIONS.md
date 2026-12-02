# Known Limitations

Vulpes Engine is **pre-alpha**. This list is kept honest and current.

## General

- Not usable for making games yet. Scenes can be built in the Editor and
  viewed (and simulated) in Vulpes Player, but there is no game logic,
  scripting, audio or game export.
- Project and asset format **v0 is unstable**: files may change without
  migration between versions until a v1 format is designed.

## Platforms

- Linux, Windows and macOS build and pass the tests in GitHub CI (Linux
  renders with the Mesa lavapipe software driver); Linux and Windows 11
  were also built and tested locally. The owner's manual verification is
  pending on all three.
- GPU tests within one test binary run one at a time (a process-wide
  lock): parallel wgpu devices crashed lavapipe in CI.

## Project and assets

- Asset kinds: **material**, **mesh** and **scene**. Scene components:
  mesh renderer, light (directional, point, spot) and camera.
- Meshes (ADR 0011): only glTF 2.0 (`.glb`, `.gltf`). All triangle
  primitives are merged into one geometry with one material slot; glTF
  materials, skins, morph targets and animations are ignored (validation
  reports them). Meshes are loaded on the UI thread, so very large files
  pause the window briefly. Editing a mesh's glTF file outside Vulpes is
  picked up by the preview, but not reported as an asset change.
- Texture references are project-relative **paths**, not UUIDs: moving
  or renaming an image file breaks the materials that use it (validation
  reports it). Material-to-material references do not exist yet.
- Deleted assets go to `.vulpes/trash/` and must be restored by moving
  them back by hand; there is no trash browser yet. Textures (plain
  images) are not assets and cannot be renamed or deleted from the Editor.
- Asset locks are **advisory**: programs that do not know about Vulpes
  (text editors, scripts) can still modify locked files.
- Change detection rereads every asset file on each rescan; this is fine
  for small projects but will need caching for large ones.
- Texture formats: PNG and JPEG only.

## Rendering and Material Studio

- Environment lighting is a three-colour sky gradient (scenes) or a
  neutral two-colour ambient (material previews), not image-based
  lighting from HDR environment maps; reflections are therefore smooth
  colour gradients. Post-processing is limited to a per-scene exposure
  (EV) followed by a fixed ACES tone map: no automatic exposure, bloom,
  colour grading or choice of tone map, and the exposure lives in the
  optional `[environment]` table (a scene without one is not exposed).
  Material previews (one object) have no shadows.
- Previews show a built-in shape (sphere, cube, plane) or a project mesh,
  centred and scaled to fit the view.
- No node-based shader graph (planned, see ROADMAP).
- Textures are sampled with linear filtering and repeat wrapping; glTF
  texture transforms and per-texture samplers are not supported.
- A `PreviewRenderer` renders one view per submitted command buffer (its
  camera/light and object uniforms are shared); each viewport owns its
  own renderer.
- Scenes use their first directional light plus at most 8 point/spot
  lights; only the directional light casts shadows. Its shadow map (2048², one
  cascade) covers the whole scene, so shadows in large scenes are soft
  and blocky; blended (transparent) objects do not cast shadows.
- Read-only mode (material locked by another tool) disables editing;
  use Save As to get an editable copy.

## Vulpes Editor

- Scene editing: gizmos move and rotate along world axes and scale along
  local axes, without snapping or numeric entry while dragging (use the
  Inspector's fields for exact values); picking uses bounding boxes, so
  clicks near an object's corners may select it; one scene is open at a
  time; Run opens the saved scene in Vulpes Player rather than playing it
  inside the Editor.
- Workspace panels can be moved and resized but not closed, and the
  layout is not saved between sessions.
- Changes made by other tools appear after up to ~2 seconds (polling),
  and a material handed to Material Studio becomes editable in the
  Editor again up to ~2 seconds after the Studio releases it (ADR 0010).
- Log times are shown in UTC.
- Vulpes Player shows a scene, simulates its rigid bodies and offers
  free-fly controls: no game logic, scripting or audio yet (scripting is
  a Stage 3 decision). Its controls follow the project's input actions (ADR 0015);
  project actions are only shown in its help overlay until game logic
  exists. Looking around is always a mouse drag, and scrolling changes
  the speed; neither can be rebound.
- Input bindings are single keys or mouse buttons: no key combinations
  (`Ctrl+S`), gamepads or mouse-movement axes. Left and right modifier
  keys are not told apart. The Editor binds keys by pressing them, so a
  key the window manager or OS intercepts cannot be captured there (use
  `vulpes input bind`). `input.toml` is not locked; the CLI and Editor
  re-read it before each change. It uses an egui window (ADR 0013) and redraws
  continuously while open.
- The player's performance overlay (F3) measures CPU time only: frame
  time, physics stepping and recording/submitting the scene's GPU work.
  GPU time is not measured (no timestamp queries yet), so a GPU-bound
  scene shows up only as long frames. There is no overlay in the
  Editor's viewport and nothing is logged or exported.
- Physics (ADR 0016) runs only in Vulpes Player, not in the Editor's
  viewport, and its results are never saved. Shapes are boxes, spheres
  and capsules (no mesh colliders); no joints, triggers, collision
  layers or continuous collision detection, so small fast objects can
  pass through thin ones. Kinematic bodies stay in place until game
  logic exists. A slow frame rate slows the simulation down (at most 4
  steps of 1/60 s per frame). Collider outlines are shown only for the
  selected object and its body.
- Crash recovery saves unsaved edits every 30 seconds, so up to 30
  seconds of work can be lost in a crash. Project settings hold only the
  name and the default scene.

## User interface

- The Vulpes logo is the window/taskbar icon of every application at run
  time only. The executables themselves have no embedded icon (Windows
  Explorer shows a generic one), there is no macOS app bundle, and on
  Wayland the icon needs a desktop file, which Vulpes does not install.
- Dark theme only (Technical Studio). No light theme yet.
- Bundled fonts (Inter, JetBrains Mono) cover Latin, Greek and Cyrillic;
  emoji and CJK characters in names render as replacement boxes.
