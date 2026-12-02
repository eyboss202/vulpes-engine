# Manual Tests

GUI behavior that cannot be fully verified automatically. The owner runs
these on Linux. A scenario is **verified** only after the owner confirms
it (record the date and commit below).

Automated coverage that already exists:

- Data-level journey (Scenario C/D): `crates/vulpes-core/tests/journey.rs`.
- Hub logic (create/import/remove/rename/open, corrupt list):
  `crates/vulpes-hub/src/model.rs` tests.
- Headless screenshots of every Hub view: `cargo test -p vulpes-hub
  screenshots` writes `target/screenshots/hub-*.png`.
- Preview renderer: `cargo test -p vulpes-render` renders real images
  (`target/screenshots/render-*.png`) and checks pixels.
- Editor logic (select, save, hand-off to Material Studio and back,
  conflicts, validation, scene editing, scene locks and reload):
  `crates/vulpes-editor/src/model.rs` tests; screenshots `editor-*.png`
  (including `editor-scene.png`).
- Scene rendering: `cargo test -p vulpes-render` (`render-scene-*.png`).
- Player: `crates/vulpes-player/src/model.rs` tests; screenshots `player-*.png`.
- Material Studio logic (create/edit/save, lock → read-only, texture
  import, external change reload/conflict, watcher):
  `crates/vulpes-material-studio/src/model.rs` tests; screenshots
  `material-studio-*.png`.

## Setup

```sh
cargo build --workspace
# Use a throwaway Vulpes home so your real settings are untouched:
export VULPES_HOME=/tmp/vulpes-manual-test
export VULPES_BIN_DIR="$PWD/target/debug"
./target/debug/vulpes-hub
```

## Hub basics

| # | Step | Expected |
|---|---|---|
| H1 | Start the Hub with an empty `VULPES_HOME`. | Home shows "No projects yet". Navigation: Home, Projects, Applications, Recent work, Settings. No disabled or placeholder entries. |
| H2 | Home → **New project…** (or Ctrl+N). Leave the name empty. | Folder preview says "enter a name first". **Create** shows "invalid name … must not be empty". |
| H3 | Name `Test One`, keep the location, untick "Open in Vulpes Editor", **Create**. | Notification "Created "Test One"". Project appears with "0 assets". Folder `<location>/Test-One` contains `vulpes-project.toml`, `assets/`, `.gitignore`. |
| H4 | Create `Test One` again in the same location after adding a file to `Test-One/`. | Error: the folder is not empty. Nothing is overwritten. |
| H5 | Projects → **Import…**, choose a folder that is not a project. | Error mentions `vulpes-project.toml`. |
| H6 | Create a project with the CLI (`vulpes new /tmp/cli-proj`), then import it in the Hub. | It appears in the list. Importing again says it is already listed. |
| H7 | **More → Rename…** → `Renamed`. | Name changes in the list and in `vulpes-project.toml`; folder name unchanged. |
| H8 | **More → Remove from list…** → confirm. | Dialog explains files are kept. After confirming, the project disappears from the list; the folder still exists. |
| H9 | Rename or delete a listed project's folder in the file manager, then focus the Hub (or press F5). | The row shows "folder missing" with guidance; **Open** is not offered. |
| H10 | **More → Show in file manager**. | The system file manager opens the project folder. |
| H11 | Settings → change UI scale and default location. Restart the Hub. | Values persist (`$VULPES_HOME/config/settings.toml`). |
| H12 | Settings → Log files → **Show folder**. | Folder opens and contains `vulpes-hub.log`. |
| H13 | Write garbage into `$VULPES_HOME/config/hub.toml`, restart. | Red banner explains the list could not be read; Settings → Recovery → **Reset project list…** keeps `hub.toml.corrupt`. |
| H14 | Applications with `VULPES_BIN_DIR` unset and binaries moved away. | Each app shows "was not found at …" and **Launch** is disabled with an explanation. |

## Scenario A — Full project workflow

| # | Step | Expected |
|---|---|---|
| A1 | Hub → select a project → **Open**. | Vulpes Editor starts with that project (window title contains the project name). |
| A2 | Close the Editor. Hub → Projects. | "Last opened just now". |
| A3 | Open the project in the Editor again. | Workspace: Assets (left), Viewport (center), Inspector (right), Log and Problems (bottom). Tabs can be dragged to other places and resized; they cannot be closed. |
| A4 | Assets → **New material…** → `Brick`; select it; edit properties in the Inspector. | The Viewport shows it on a sphere/cube/plane and updates live; title gets `*`; the Log tab shows "created material". |
| A5 | Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y; Ctrl+S. | Undo/redo work; save clears `*` and the badge. |
| A6 | With unsaved changes, click another material; then **Close project**; then close the window. | Each time "Save changes?" (Save / Discard / Cancel). |
| A7 | Break a texture reference (rename the image), then Problems → **Validate project**. | Problems lists the missing texture with its file; a **Select** button jumps to the material. The Inspector shows the error under the texture slot. |
| A8 | Log → filter "Warnings and errors", then **Clear**. | Only warnings/errors are listed; Clear empties the list. |
| A9 | Start `vulpes-editor` without arguments. | Start screen with the folder field and the Hub's projects. |

## Scenario B — Independent material workflow

| # | Step | Expected |
|---|---|---|
| B1 | Hub → Applications → Material Studio → **Launch**. | Material Studio starts with a project/material picker; the Editor is not started. |
| B2 | Hub → project → **More → Open with Material Studio**. | Material Studio opens with that project's materials listed. |
| B3 | In the picker of B1, open a project listed under "Projects from Vulpes Hub", or type/browse a folder. | The project opens; window title is "<project> — Material Studio". |
| B4 | **New material…** → `Steel`. | It appears in the list and opens; file `assets/materials/Steel.material.toml` exists. Preview shows a grey sphere. |
| B5 | Drag in the preview; scroll; **Reset view**; switch Sphere / Cube / Plane. | Camera orbits and zooms smoothly; reset restores the start view; the shape changes. |
| B6 | Change every property: base color (incl. alpha), metallic, roughness, normal scale, occlusion strength, emissive color, alpha mode (Mask shows "Alpha cutoff"; Blend is see-through), double-sided (visible on the plane from below). | The preview updates live; the title gets `*` and an "unsaved changes" badge appears. |
| B7 | Ctrl+Z several times, then Ctrl+Shift+Z / Ctrl+Y. Also the toolbar buttons. | Each slider drag is one undo step; redo restores. |
| B8 | Base color → Texture → **Choose → Import image…**, pick a PNG outside the project. | Image is copied to `assets/textures/` and shown on the sphere. Choose lists it afterwards. |
| B9 | Ctrl+S. Then `vulpes material show <id> --project <p>` (or open the `.toml`). | Badge disappears; the file contains the new values. |
| B10 | Rename or delete the assigned image in the file manager. | Within ~2 s a red error appears under the texture slot ("does not exist"); the app does not crash. Restore it → the error disappears. |
| B11 | Edit the `.toml` in a text editor while the material has **no** unsaved changes. | Notification "Material reloaded"; preview and properties update. |
| B12 | Make an unsaved change, then edit the `.toml` externally again. | Orange banner: keep my changes / load the version on disk. Both choices work. |
| B13 | **Save As…** → `Steel Copy`. | A new material with its own id appears and is now the open one; the original file is unchanged. |
| B14 | Start a second Material Studio on the same project and open `Steel`. | "Material in use" dialog naming the other process; **Open read-only** shows a read-only badge, disabled properties, and Save is disabled. |
| B15 | With unsaved changes: open another material, close the project, and close the window. | Each time a "Save changes?" dialog appears (Save / Discard / Cancel); Cancel keeps everything. |
| B16 | Start `vulpes-material-studio --project <p> --asset <id>` (id from `vulpes assets --project <p>`). | Opens directly on that material. A wrong id shows an error banner instead of crashing. |

## Meshes (Stage 2, increment 9)

Any small `.glb` works, e.g. the Khronos glTF sample models (`Box`,
`Duck`, `DamagedHelmet`).

| # | Step | Expected |
|---|---|---|
| M1 | Editor → Assets → **Import mesh…** → pick a `.glb`. | It appears under **Meshes** and is selected; the Viewport shows it centred; the Inspector shows name, files, id, vertices, triangles and size. Folder `assets/meshes/<Name>/` holds the copy and `<Name>.mesh.toml`. |
| M2 | Import a `.gltf` that uses a separate `.bin` file. | The `.bin` is copied too; the mesh renders. |
| M3 | Import a file that is not glTF (rename a `.txt` to `.glb`). | Red error "cannot be imported as a mesh"; nothing is copied. |
| M4 | Select a material, then Viewport → **Mesh…** → pick the mesh. | The material is previewed on the mesh; switching back to Sphere works. |
| M5 | Material Studio → preview → **Mesh…**. | Same list of project meshes; the material is shown on the chosen mesh. |
| M6 | Delete the mesh's `.glb` in the file manager; Problems → **Validate project**. | Error "source file … does not exist" with a **Select** button. |
| M7 | `vulpes mesh import model.glb --project <p>`, then `vulpes mesh show <id> --project <p>`. | Prints the descriptor, vertex/triangle counts and bounds; the Editor lists the mesh within ~2 s. |

## Scenes (Stage 2, increment 12)

| # | Step | Expected |
|---|---|---|
| S1 | Editor → Assets → **New scene…** → `Level`. | It opens: Hierarchy shows "Sun"; Viewport shows "Scene: Level"; file `assets/scenes/Level.scene.toml` exists. |
| S2 | Hierarchy → **Add ▾ → Cube**, then **Sphere** and **Plane**. | Objects appear in the Viewport; a `Cube`/`Sphere`/`Plane` mesh asset is created once each under `assets/meshes/`. |
| S3 | Click an object in the Viewport; click empty space. | The object gets an orange outline and is shown in the Inspector; clicking empty space clears the selection. |
| S4 | Inspector: change position, rotation (degrees) and scale with the drag fields. | The object moves live; Ctrl+Z undoes each drag; the toolbar says "scene" and shows "unsaved changes". |
| S5 | Inspector → Material → pick a material; then **Edit**. | The object uses that material; Edit shows the material in the Inspector; editing it updates the scene live before saving. |
| S6 | Drag the Sphere row onto the Cube row in the Hierarchy; move the Cube. | The Sphere becomes a child (indented, collapsible) and follows the Cube. Dragging it to the empty area below the tree moves it back to the top level without jumping. |
| S7 | Right-click a row → Duplicate / Add child / Delete. | Each works and can be undone. |
| S8 | Select the Sun; rotate it. | Shading changes (light direction). Set intensity 0 → the scene gets dark except ambient light. |
| S9 | Drag to orbit, Shift+drag / middle-drag to pan, scroll to zoom, **Frame** (F). | Camera moves smoothly; F frames the selection (or the whole scene). |
| S10 | Ctrl+S; then `vulpes scene show <id> --project <p>`. | Badge clears; the CLI prints the same tree with mesh and material names. |
| S11 | With unsaved scene changes: open another scene, **Close** the scene, close the window. | "Save changes?" names the scene; Cancel keeps everything. With a material also unsaved, quitting names both. |
| S12 | Edit the `.scene.toml` in a text editor while the scene has no unsaved changes. | The Editor reloads it within ~2 s. With unsaved changes: Keep mine / Load the version on disk. |
| S13 | Start a second Editor on the same project and open the same scene. | It opens read-only with a callout naming the other process; it becomes editable within ~2 s after the first Editor closes the scene. |
| S14 | Delete a mesh used by the scene; look at the Viewport header and run Validate. | "1 problem(s)" (hover lists it); the object is not drawn; Problems lists the missing mesh with an **Open** button for the scene. |

## Viewport quality (Stage 3, increments 18–19)

| # | Step | Expected |
|---|---|---|
| V1 | Scene with a cube above a plane; rotate the Sun. | The cube casts a soft-edged shadow that moves with the light; the material preview (Asset preview) has no shadow. |
| V2 | Look at object edges. | Edges are smooth (anti-aliased). |
| V3 | Orbit and zoom far out / close in. | A ground grid with a red X axis and a blue Z axis; spacing adapts (0.1 / 1 / 10 m …) and fades out with distance; objects on the ground hide it. |
| V5 | Hierarchy **Add ▾ → Point light**; move it near the ground; set the Sun's intensity to 0. | A warm pool of light around the "P" icon fading out by its range; Inspector shows Type, Range, Color, Intensity. |
| V6 | **Add ▾ → Spot light**; aim it with the rotate gizmo; change inner/outer cone. | A lit disc where it points, with a soft edge between the cones; the "S" icon's arrow shows its direction. |
| V7 | Change a light's Type in the Inspector between Directional, Point and Spot; save and open the `.scene.toml`. | Range/cone fields appear only for kinds that use them. |
| V8 | Hierarchy → **Environment** (top row). | The Inspector shows Sky/Horizon/Ground colours and Intensity; changing them recolours the background and the ambient light live; Ctrl+Z works. |
| V9 | Untick "Sky and ambient light". | The neutral editor background and lighting return; the `[environment]` table disappears from the saved file. |
| V10 | A metallic, smooth material on a sphere in a scene with the default sky; Run ▶. | The sphere reflects a blue sky above and darker ground below, in the Editor and in the player. |
| V11 | Environment → drag **Exposure** to +2 EV, then to −2 EV; Ctrl+Z; save and Run ▶. | The whole view (objects and sky) brightens, then darkens, live; one Ctrl+Z per drag; the player shows the same brightness; the `.scene.toml` has `exposure = …` only while it is not 0. |
| V4 | Click the orange "L" icon of the Sun (and the blue "C" icon of a camera). | The entity is selected; its arrow shows where it points; the gizmo moves/rotates it. |

## Transform gizmos (Stage 2, increment 14)

| # | Step | Expected |
|---|---|---|
| G1 | Select an object in a scene. | Red/green/blue handles appear at its origin; hovering a handle turns it yellow. |
| G2 | **Move** (W): drag the red handle. | The object slides along world X under the pointer; the Inspector's position updates live. Ctrl+Z undoes the whole drag in one step. |
| G3 | **Rotate** (E): drag a ring. | The object turns around that world axis through its origin. |
| G4 | **Scale** (R): drag the green square. | The object stretches along its own Y axis; it never collapses below 1 % or flips. |
| G5 | Move a child whose parent is rotated and scaled. | The child follows the pointer in world space; its Inspector values are relative to the parent. |
| G6 | Open a read-only scene (locked by another Editor). | No gizmo is shown. Dragging elsewhere still orbits. |

## Asset management (Stage 2, increment 16)

| # | Step | Expected |
|---|---|---|
| AM1 | Assets → right-click a material used in the open scene → **Rename…** → `Gloss`. | File renamed; the object keeps the material; Inspector shows "Gloss". |
| AM2 | Rename an imported mesh. | Its folder and descriptor are renamed; objects using it still draw. |
| AM3 | Rename the open scene while it has unsaved changes. | Error: save or discard first. After saving, renaming works and the scene stays open. |
| AM4 | **Delete…** a material used by objects. | The dialog lists the objects using it; after Delete it disappears from Assets, `.vulpes/trash/` holds it, objects fall back to the default grey and Validate reports the missing material. |
| AM5 | Open a material in Material Studio, then try to rename/delete it in the Editor. | Refused, naming Material Studio. |
| AM6 | Drag a material from Assets onto an object in the Viewport (or onto a Hierarchy row). | While dragging, the object under the pointer is outlined; dropping assigns the material (one undo step). Dropping on empty space does nothing; dropping on the Sun's Hierarchy row reports that it has no mesh renderer. |
| AM7 | Drag a mesh from Assets into the Viewport or the Hierarchy. | A new object with that mesh is added and selected. |
| AM8 | `vulpes asset refs <id>`, `vulpes asset rename …`, `vulpes asset delete …`. | Same results as in the Editor. |

## Running scenes (Stage 2, increment 15)

| # | Step | Expected |
|---|---|---|
| P1 | Scene with objects → Hierarchy **Add ▾ → Camera**; move it with the gizmo to look at the objects. | Hierarchy shows "camera"; Inspector shows Field of view (50°). |
| P2 | Make a change, then **Run ▶** (or F5). | "Save changes?" names the scene; Save → Vulpes Player opens full-window from the camera's viewpoint. The Editor stays usable. |
| P3 | In the player: WASD (and arrow keys), Q/E, drag to look, Shift, scroll, R, H. | Movement and looking work; the help lists every action with its keys and highlights the ones held; scroll changes the speed shown in the overlay; R returns to the start; H hides the help. |
| P4 | With the player open, change a material colour in the Editor and save; move an object and save the scene. | The player shows the changes within ~1 s without restarting. |
| P5 | Delete the camera entity, save, Run again. | The player frames the whole scene instead. |
| P6 | `./target/debug/vulpes-player` without arguments; and with a wrong scene id. | A clear red message explains how to run a scene; no crash. |
| P7 | Move `vulpes-player` out of `target/debug`, then Run. | Red error naming the expected path and `VULPES_BIN_DIR`. |

## Input actions (Stage 3, increment 22)

| # | Step | Expected |
|---|---|---|
| I1 | Editor → **Project** tab. | An "Input" section lists the twelve built-in actions (including `pause_physics`, `restart` and `toggle_stats`) with their keys as chips. |
| I2 | **+ Key** on `move_forward`, press `I`. Then click the `W ×` chip. | `I` appears and `W` disappears; `input.toml` appears next to `vulpes-project.toml`. Gizmo shortcuts (W/E/R) did not fire while the key was captured. |
| I3 | **+ Key** on `sprint`, then click the "Press a key or click here…" field with the right mouse button. | `MouseRight` is bound. **Cancel** on another capture binds nothing. |
| I4 | Type `jump` in the new-action field, **Add action**, bind Space. Bind `H` to `jump` too. | `jump` has Remove; a warning says H triggers several actions. Validate shows the same warning. |
| I5 | With Vulpes Player open (Run ▶), change bindings in the Editor. | Within ~1 s the player's help shows the new keys and `I` flies forward, `W` no longer does; holding Space highlights `jump`. |
| I6 | Write `keys = ["Hyper"]` into `input.toml` by hand. | The Editor shows a red callout explaining the problem and does not overwrite the file; the player keeps working with default controls and says so in orange. Deleting the file restores the defaults. |
| I7 | **Reset built-in keys**. | Built-in actions get their default keys back; `jump` is kept. |

## Physics (Stage 3, increment 23)

| # | Step | Expected |
|---|---|---|
| F1 | Scene with a Plane and a Cube above it (Position Y = 3). Select the Cube → **Add component ▾ → Rigid body**, then **Add component ▾ → Collider**. | Rigid body (Dynamic, 1 kg) and Collider (Box, sized to the cube) sections appear; a green wireframe box surrounds the cube in the viewport. Undo removes the collider in one step. |
| F2 | Select the Plane → **Add component ▾ → Collider**. | Note says "Static: no rigid body on this object or its parents."; a flat green box outlines the plane. |
| F3 | Save, **Run ▶**. | The cube falls and comes to rest on the plane; the help overlay shows "physics running · 1 body · 2 colliders" and the time. |
| F4 | In the player: **P**, then **P** again; then **Backspace**. | P freezes and resumes the cube (overlay says "paused" in orange); Backspace puts it back at the start and it falls again. |
| F5 | Cube collider → Shape **Sphere**, Bounciness 0.8; save. | The player restarts within ~1 s; the cube now rolls/bounces like a ball. Back in the Editor, **Fit to mesh** resizes the sphere around the cube; friction and bounciness are kept. |
| F6 | Add a child Empty under the Cube with a Capsule collider; select the Cube. | Both colliders are outlined; the child's note says it moves with the Cube's rigid body; in the player they fall as one object. |
| F7 | Remove the Cube's collider (keep the child's), and remove the child. | Problems shows "rigid body 'Cube' has no collider…" as a warning; in the player the cube falls through the floor. |
| F8 | `vulpes scene show <UUID>` on that scene. | Lines show `dynamic body: 1 kg; collider: box` etc. |

## Performance overlay (Stage 3, increment 25)

| # | Step | Expected |
|---|---|---|
| T1 | Run a scene; press **F3**. | A "Performance" panel appears top right: frames per second, a frame-time graph with a 60 fps line, frame and render (CPU) times, objects/triangles drawn, lights (with "shadows" when the sun casts them) and the resolution. F3 hides it again; H still toggles the help independently. |
| T2 | Run the physics scene from F1–F3 and press F3. | A "physics (CPU)" row appears; P (pause) brings its time close to zero. |
| T3 | Resize the player window; add 10 point lights to the scene and save. | Resolution follows the window; the panel shows 9 lights and an orange note that 2 lights are not used. |
| T4 | While the player runs: `vulpes input bind toggle_stats F4` (or add F4 in the Editor's Project tab). | Within ~1 s F4 also toggles the panel and the help overlay lists "F3 / F4". |

## Logo (Stage 3, increment 27)

| # | Step | Expected |
|---|---|---|
| L1 | Start the Hub. | The orange Vulpes logo (V with a fox) is the window and taskbar icon, with transparent rounded corners. The navigation shows the logo left of "Vulpes Hub". |
| L2 | Open a project in the Editor, then Material Studio and Run ▶ (Vulpes Player). | Each window and its taskbar entry show the same logo. |
| L3 | (Linux, Wayland session) Start the Hub. | The window may show a generic icon: Wayland takes icons from a desktop file, which Vulpes does not install yet (KNOWN_LIMITATIONS). |

## Project settings and recovery (Stage 2, increment 13)

| # | Step | Expected |
|---|---|---|
| R1 | Editor → Project tab → Default scene → `Level`; close and reopen the project. | `Level` opens automatically; `vulpes info` shows it. |
| R2 | Project tab → rename to `Renamed` → **Rename**. | Title and Hub list show the new name; the folder is unchanged. |
| R3 | Edit a scene, wait 35 s, then kill the Editor (`kill -9 <pid>`). Reopen the project. | The Hierarchy shows "Unsaved changes were recovered … N minute(s) ago" with **Restore them** / **Discard them**. Restore brings the edits back (Ctrl+Z undoes it). |
| R4 | Same with a material in Material Studio (kill it, reopen the material). | Same offer in Material Studio. |
| R5 | Discard the offer; reopen. | No offer; `.vulpes/recovery/` no longer has that file. |

## Scenario C — Focused tool launched from the Editor

Start from the Hub (Scenario A) so `VULPES_BIN_DIR` is set.

| # | Step | Expected |
|---|---|---|
| C1 | Editor → select `Brick` (no unsaved changes) → toolbar **Open in Material Studio** (or double-click it in Assets, or right-click → Open in Material Studio). | Material Studio opens directly on `Brick`, **editable** (no "Material in use" dialog). The Hub is not involved. |
| C2 | Look at the Editor. | Inspector shows a blue "Read-only" callout explaining the material is open in Material Studio; "Open in Material Studio" is disabled. |
| C3 | Make an unsaved change in the Editor to another material, then try C1 on it. | "Save changes?" before Material Studio starts. Cancel keeps everything. |
| C4 | Toolbar of Assets → **Material Studio**. | Material Studio starts on this project with its material list (no material open). |
| C5 | Temporarily move `vulpes-material-studio` out of `target/debug`, then C1. | Red error naming the expected path and `VULPES_BIN_DIR`; the material stays editable in the Editor. |

## Scenario D — Shared material data

Continue from C1/C2.

| # | Step | Expected |
|---|---|---|
| D1 | In Material Studio change `Brick`'s base color and press Ctrl+S. | Within ~2 s the Editor's Inspector and Viewport show the new color (notification "was updated on disk and reloaded"). Same asset, same id — no import step. |
| D2 | Close Material Studio. | Within ~2 s the Editor says the material can be edited here again; the callout disappears and properties are enabled. |
| D3 | In the Editor make an unsaved change to `Brick`; in a second terminal run `vulpes-material-studio --project <p> --asset <id>`. | Material Studio shows "Material in use" (Vulpes Editor holds it) and offers read-only. |
| D4 | Keep the unsaved Editor change; edit the `.toml` in a text editor and save. | Editor shows an orange conflict callout: Keep my changes / Load the version on disk. Nothing is overwritten silently. |
| D5 | Material Studio → **New material…** `Stone` → save. | `Stone` appears in the Editor's Assets list within ~2 s. |

## Verification log

| Date | Commit | Scenarios | Result | Notes |
|---|---|---|---|---|
| | | | | |
