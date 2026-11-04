# ADR 0006 — Crate layout and boundaries

Status: Accepted

## Decision

| Crate | Kind | Responsibility |
|---|---|---|
| `aupus-core` | lib | Project manifest, asset identity (UUIDs), material model and validation, atomic save, advisory locks, change detection, asset database. No GUI, no GPU. |
| `aupus-app` | lib | Application-shell services shared by every binary: OS directories, logging setup (`tracing` to stderr and a log file), the launch contract (argument parsing, locating and spawning sibling executables), Hub registry and settings. No GUI. |
| `aupus-render` | lib | wgpu renderer: material preview (sphere/cube/plane, orbit camera, directional + ambient light), offscreen render targets, headless rendering for tests. No egui. |
| `aupus-ui` | lib | Technical Studio theme (colors, typography, spacing) and shared egui widgets (dialogs, empty/error states, viewport widget glue). |
| `aupus-cli` | bin `aupus` | CLI over `aupus-core`/`aupus-app`. |
| `aupus-hub` | bin `aupus-hub` | Launcher. |
| `aupus-editor` | bin `aupus-editor` | Full editor. |
| `aupus-material-studio` | bin `aupus-material-studio` | Focused material tool. |

Dependency direction: binaries → (`aupus-ui`, `aupus-render`,
`aupus-app`) → `aupus-core`. `aupus-core` depends on no other Aupus crate.

## Alternatives considered

- Putting the launch contract and logging in `aupus-core`: keeps fewer
  crates, but mixes process/OS concerns into the data model.
- One crate per subsystem from day one (assets, materials, fs, …):
  premature; modules inside `aupus-core` can be split later without
  changing the binaries much.

## Consequences

- Testable logic lives in `aupus-core`, `aupus-app` and `aupus-render`
  (headless); GUI crates are thin and covered by `docs/MANUAL_TESTS.md`.
