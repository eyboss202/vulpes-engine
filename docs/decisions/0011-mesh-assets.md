# ADR 0011 — Mesh assets: imported glTF files with a TOML descriptor

Status: Accepted (format v0, unstable)

## Context

Stage 2 needs meshes that scenes can reference and the renderer can draw.
Master prompt §0.4 requires every asset to be a human-readable text file
with a `format_version` and a stable UUID, and references between assets
to use UUIDs. glTF 2.0 is the interchange format Stage 1 materials were
designed around (§0.5). Mesh data itself is binary and large.

## Decision

- Importing a `.glb` or `.gltf` file creates a folder
  `assets/meshes/<Name>/` containing a copy of the file (plus the
  buffers and images a `.gltf` references by relative URI) and a
  descriptor `<Name>.mesh.toml`:

  ```toml
  format_version = 0
  id = "…uuid…"
  kind = "mesh"
  name = "Crate"
  source = "Crate.glb"   # relative to the descriptor's folder
  ```

  The descriptor is the asset (it carries the UUID); the glTF file is its
  source data and is never modified by Vulpes.
- Geometry is loaded with the `gltf` crate (MIT OR Apache-2.0, built
  without its `import` feature; Vulpes resolves buffers itself: GLB binary
  chunk, base64 data URIs, relative files inside the mesh folder only).
- Stage 2 v0 loads **one merged geometry** per mesh asset: every triangle
  primitive reachable from the default scene (or every node, if there is
  no scene), with node transforms baked in. Positions, normals, first UV
  set and tangents are used; missing normals are generated (flat),
  missing tangents are generated from UVs. Other primitive modes, skins,
  morph targets and animations are ignored and reported.
- glTF materials inside the file are ignored: scenes assign Vulpes
  material assets (UUIDs) to mesh renderers.
- Units and axes follow glTF: metres, +Y up, right-handed.

## Alternatives considered

- **Convert to a Vulpes binary mesh format at import**: faster loading,
  but not human-readable and duplicates data; can be added later as a
  derived cache in `.vulpes/` without changing the asset format.
- **Descriptor next to the source in a shared folder**: simpler paths,
  but `.gltf` files with external buffers collide easily; one folder per
  mesh keeps dependencies together.
- **Sub-meshes with one material slot each**: more faithful to glTF, but
  needs a slot model in scenes and the inspector; deferred.

## Consequences

- A mesh asset has exactly one material slot in Stage 2 v0.
- Large glTF files are re-parsed on load; a derived cache can come later.
- Moving the mesh folder keeps references intact (UUID); renaming the
  source file requires editing `source` (validation reports it).
