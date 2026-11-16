# ADR 0004 — Separate executables over shared crates; filesystem as shared data

Status: Accepted (fixed by the owner, master prompt §0.3)

## Decision

- Each application is its own binary: `vulpes-hub`, `vulpes-editor`,
  `vulpes-material-studio`, and the `vulpes` CLI.
- Every operation (create project, load/save material, validate, lock,
  …) is implemented once in shared library crates. GUIs and the CLI call
  the same functions; UI code stays thin.
- Applications launch each other by spawning the sibling executable next
  to the current executable (override for development: environment
  variable `VULPES_BIN_DIR`), passing `--project <path>` and optionally
  `--asset <uuid>`. The exact contract is in `docs/ARCHITECTURE.md`.
- There is no background service in Stage 1. Tools communicate through
  project files:
  - **Atomic saves**: write a temp file in the same directory, flush and
    sync, keep the previous version as `*.bak` until the rename succeeds,
    then atomically rename over the target.
  - **Advisory locks** in `<project>/.vulpes/locks/<asset-uuid>.lock`
    (TOML: pid, application, timestamp). Another tool shows a warning and
    offers read-only mode. Locks whose process is dead are stale and are
    removed.
  - **Change propagation**: the Editor watches the project directory
    (`notify`) and reloads changed assets; if it has unsaved changes to an
    asset that changed on disk, it shows a conflict prompt.

## Alternatives considered

- Single process with all tools as windows/tabs: simpler data sharing but
  contradicts "independent applications" and makes a crash in one tool
  take down all of them.
- A local daemon / IPC bus: faster propagation and real locks, but adds a
  service to install, start and debug. Can be added later behind the same
  shared operations.

## Consequences

- Change detection is eventually consistent (file watcher latency).
- Advisory locks can be ignored by external programs; this is documented
  in `KNOWN_LIMITATIONS.md`.
