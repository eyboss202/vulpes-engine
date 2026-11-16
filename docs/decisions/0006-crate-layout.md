# ADR 0006 — Crate layout and boundaries

Status: Accepted

## Decision

| Crate | Kind | Responsibility |
|---|---|---|
| `vulpes-core` | lib | Project manifest, asset identity (UUIDs), material model and validation, atomic save, advisory locks, change detection, asset database. No GUI, no GPU. |
| `vulpes-app` | lib | Application-shell services shared by every binary: OS directories, logging setup (`tracing` to stderr and a log file), the launch contract (argument parsing, locating and spawning sibling executables), Hub registry and settings. No GUI. |
| `vulpes-render` | lib | wgpu renderer: material preview (sphere/cube/plane, orbit camera, directional + ambient light), offscreen render targets, headless rendering for tests. No egui. |
| `vulpes-ui` | lib | Technical Studio theme (colors, typography, spacing) and shared egui widgets (dialogs, empty/error states, viewport widget glue). |
| `vulpes-cli` | bin `vulpes` | CLI over `vulpes-core`/`vulpes-app`. |
| `vulpes-hub` | bin `vulpes-hub` | Launcher. |
| `vulpes-editor` | bin `vulpes-editor` | Full editor. |
| `vulpes-material-studio` | bin `vulpes-material-studio` | Focused material tool. |

Dependency direction: binaries → (`vulpes-ui`, `vulpes-render`,
`vulpes-app`) → `vulpes-core`. `vulpes-core` depends on no other Vulpes crate.

## Alternatives considered

- Putting the launch contract and logging in `vulpes-core`: keeps fewer
  crates, but mixes process/OS concerns into the data model.
- One crate per subsystem from day one (assets, materials, fs, …):
  premature; modules inside `vulpes-core` can be split later without
  changing the binaries much.

## Consequences

- Testable logic lives in `vulpes-core`, `vulpes-app` and `vulpes-render`
  (headless); GUI crates are thin and covered by `docs/MANUAL_TESTS.md`.
