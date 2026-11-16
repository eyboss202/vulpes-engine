# ADR 0005 — Project and asset format v0 (TOML)

Status: Accepted. **Format v0 is unstable**: no backwards-compatibility
promise until a v1 format is designed.

## Decision

- A project is a directory containing `vulpes-project.toml` (the
  manifest) and an `assets/` directory.
- Manifest fields: `format_version`, `id` (UUID v4), `name`,
  `engine_version` (informational, the version that created it).
- Every asset is a human-readable **TOML** file with `format_version`,
  `id` (UUID v4, generated at creation, never changed) and `kind`.
  Asset file extension encodes the kind: `*.material.toml`.
- References between assets use UUIDs. Texture references point at
  image files inside the project by **project-relative path** in Stage 1
  (images are plain PNG/JPEG files and carry no UUID); see
  Consequences.
- Derived data (caches, thumbnails, locks, backups during a save) lives
  in `<project>/.vulpes/` and is git-ignored.
- Hub data (known projects, settings) lives in the OS config directory
  (`directories::ProjectDirs`), never inside projects.
- Readers reject files whose `format_version` is newer than they
  understand, with an actionable message.

## Why TOML (not JSON) for assets

- Same format as the manifest and settings: one parser, one mental model.
- Comments and diff-friendly structure suit hand-editing and code review.
- Material assets are small and flat-ish; TOML's weakness with deep
  nesting does not matter yet. If scenes become deeply nested, a later ADR
  may choose JSON (or RON) for those asset kinds only.

## Alternatives considered

- JSON: ubiquitous, but no comments and noisier diffs.
- RON: expressive and Rust-native, less familiar to non-Rust tools.
- Binary formats: rejected for v0 (not human-readable).

## Consequences

- Moving a texture image breaks the material's reference in Stage 1. A
  later increment can give images UUID sidecar metadata (`*.meta.toml`)
  and switch references to UUIDs; documented in `KNOWN_LIMITATIONS.md`.
