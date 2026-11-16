# Stage 1 Report — Ecosystem foundation

Status: **implemented, awaiting owner verification.** Stage 1 is complete
only when every item of the acceptance checklist (master prompt §10) is
true. Two kinds of evidence are still missing and cannot be produced by
the implementer: a CI run on all three platforms (there is no remote
repository yet) and the owner's manual run of `docs/MANUAL_TESTS.md` on
Linux.

## What exists

| Program | What it does |
|---|---|
| `vulpes-hub` | Launcher and project manager: list, create, import, rename, remove from list (files kept), open in the Editor or Material Studio, launch applications, recent work, settings, log folder, recovery from a corrupt project list. |
| `vulpes-editor` | Dockable workspace: Assets, Viewport (real wgpu PBR preview), Inspector (every material property), Problems (project validation), Log. Opens the selected material in Material Studio and takes it back afterwards (ADR 0010). |
| `vulpes-material-studio` | Focused material tool: project picker or `--project/--asset`, live preview on sphere/cube/plane with orbit camera, all glTF metallic-roughness properties, textures (assign/import), undo/redo, save/save-as, lock warning with read-only mode, reload/conflict handling. |
| `vulpes` | CLI: `new`, `info`, `assets`, `validate`, `material new/show`, `asset new-id`, with `--json` and exit codes 0/1/2/3. |

All operations live once in the shared crates (`vulpes-core`, `vulpes-app`,
`vulpes-render`, `vulpes-ui`); the binaries are thin. Applications share
data only through project files: UUID-identified TOML assets, atomic
saves, advisory locks and file watching (ADR 0004, 0005).

## How to run

See `README.md` (Building, Running). For the manual checks:
`docs/MANUAL_TESTS.md` → Setup.

## Acceptance checklist — evidence

| # | Item (§10) | Status | Evidence |
|---|---|---|---|
| 1 | `cargo build --workspace` on a clean checkout using only the README; fmt, clippy, tests pass | ✔ locally (Linux) | Clean copy of the tree (no `target/`) built and tested with `--locked` following the README; `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` green. |
| 2 | CI builds and tests on Linux, Windows, macOS incl. `cargo deny check` | ✘ not run | `.github/workflows/ci.yml` exists (build+test matrix, fmt/clippy, cargo-deny). Needs the GitHub repository. `cargo deny check` passes locally. |
| 3 | License files, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, THIRD_PARTY_NOTICES, GitHub templates; every bundled asset licensed | ✔ | Files at the repository root and `.github/`; fonts (OFL) and Contributor Covenant text recorded in `THIRD_PARTY_NOTICES.md`. |
| 4 | Hub lists, creates, imports, removes (no deletion), launches Editor and Material Studio | ✔ automated, manual pending | `crates/vulpes-hub/src/model.rs` tests (fake launcher), screenshots `hub-*.png`; MANUAL_TESTS H1–H14, A1–A2, B1–B2. |
| 5 | Editor opens a project with a dockable workspace (assets, inspector, viewport, log) and launches Material Studio for the selected material | ✔ automated, manual pending | `crates/vulpes-editor/src/model.rs` tests (hand-off with fake launcher), screenshots `editor-*.png`; MANUAL_TESTS A3–A9, C1–C5. |
| 6 | Material Studio opens standalone (Hub, or no arguments with a picker) and with `--project/--asset` | ✔ automated, manual pending | Screenshot test opens the picker and `--asset`; MANUAL_TESTS B1–B3, B16. |
| 7 | Material Studio renders a real wgpu preview, edits every §0.5 property, assigns textures, undo/redo, atomic saves | ✔ automated, manual pending | `crates/vulpes-render/tests/render.rs` (pixel checks: base color, texture, metal/rough, alpha mask/blend, emissive, double-sided); `vulpes-ui::material_editor` test renders every field; `vulpes-core` atomic-save tests; MANUAL_TESTS B4–B13. |
| 8 | A material saved in Material Studio appears updated in an open Editor (same UUID, no import); conflicts with unsaved Editor changes are prompted | ✔ automated, manual pending | `vulpes-core/tests/journey.rs`; Editor tests `hand_off_to_material_studio_and_back`, `external_change_with_unsaved_edits_is_a_conflict`; MANUAL_TESTS D1, D4, D5. |
| 9 | Opening the same material in two tools shows a lock warning | ✔ automated, manual pending | Studio test `locked_material_offers_read_only`; Editor test `material_locked_elsewhere_opens_read_only_then_becomes_editable`; core lock tests; MANUAL_TESTS B14, D3. |
| 10 | Corrupt/missing project files and missing textures give actionable errors, not crashes | ✔ automated, manual pending | Core manifest/material/texture validation tests; Editor test `corrupt_and_missing_files_give_actionable_errors`; texture cache tests; MANUAL_TESTS H9, H13, A7, B10. |
| 11 | CLI creates a project, shows info, lists assets, validates, with `--json` and non-zero exit codes | ✔ | End-to-end tests in `crates/vulpes-cli/tests/`; `docs/CLI.md`. |
| 12 | Integration tests cover Scenario C/D at the data level; MANUAL_TESTS covers A–D and the owner confirmed them on Linux | ◐ | Tests: yes (see 8). MANUAL_TESTS: Scenarios A–D written. Owner confirmation: pending. |
| 13 | README, ARCHITECTURE, ROADMAP, KNOWN_LIMITATIONS, STATUS and ADRs reflect the actual state | ✔ | Updated with every increment; ADRs 0001–0010. |

## What the owner needs to do

1. Commit the pending increments (`docs/STATUS.md` → Ready to commit).
2. Create the GitHub repository, push, and let CI run; then set the
   README platform table from the results and add the `repository` URL to
   `Cargo.toml`.
3. Run `docs/MANUAL_TESTS.md` on Linux and record the result in its
   verification log. Report anything that fails; it will be fixed before
   Stage 1 is declared complete.

## Known limitations

See `docs/KNOWN_LIMITATIONS.md`. The most visible ones: materials are
the only asset kind; preview lighting is one directional light plus
ambient (no image-based lighting or shadows); texture references are
paths; locks are advisory; the Editor layout is not saved.

## Next

Stage 2 — core editor workflows (`docs/ROADMAP.md`): scenes and
entities, glTF mesh import, material assignment, play/test workflow,
project settings.
