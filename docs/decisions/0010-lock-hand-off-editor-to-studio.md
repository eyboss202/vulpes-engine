# ADR 0010 — Lock hand-off when the Editor opens a material in Material Studio

Status: Accepted

## Context

The Editor's inspector edits the selected material, so the Editor holds
that material's advisory lock (ADR 0004). Scenario C requires that the
user can open the selected material in Material Studio directly from the
Editor. If the Editor kept its lock, Material Studio would find the
material locked and could only offer read-only mode — the focused tool
would be useless exactly when it was asked for.

Locks live in files and are checked by process id; there is no
background service or IPC channel between the two processes.

## Decision

- "Open in Material Studio" first requires the material to have no
  unsaved changes in the Editor (the user is asked to save or discard),
  and refuses if another tool already holds the lock or a hand-off is
  in progress.
- The Editor then **releases its lock**, starts Material Studio with
  `--project <path> --asset <uuid>`, and keeps showing the material
  read-only with an explanation. If the launch fails, it takes the lock
  back at once.
- While the material is read-only, the Editor's periodic poll (every
  2 s, plus watcher events) reloads it whenever Material Studio saves.
- The Editor takes the lock back only when nobody holds it **and**
  either it has seen another process hold it since the hand-off, or
  20 seconds have passed (Material Studio never started or never took
  the lock). This avoids racing Material Studio while it is starting.
- The same rule without a hand-off applies to any material that was
  opened read-only because another tool was editing it: once the lock
  is free, the Editor makes it editable again and tells the user.
- The logic lives in `MaterialDocument::{release_lock, try_acquire_lock,
  lock_holder}` (core) and `EditorModel` (Editor); it is unit-tested
  with a fake launcher.

## Alternatives considered

- **Keep the lock, let Material Studio open read-only**: breaks
  Scenario C.
- **Do not lock in the Editor at all**: two tools could then edit the
  same material without any warning, contradicting the acceptance
  checklist ("opening the same material in two tools shows a lock
  warning").
- **Lock transfer by rewriting the lock file with the child's pid**:
  the child pid is known after spawn, but the child would still have to
  recognise a lock "given" to it, and a crash between steps leaves a
  lock owned by nobody useful. Releasing and re-acquiring keeps one
  simple rule: whoever creates the lock file owns it.

## Consequences

- There is a short window between release and Material Studio's
  acquisition in which a third tool could take the lock; Material Studio
  then shows its normal lock warning. Acceptable for Stage 1.
- The Editor needs up to ~2 s to notice saves and lock changes (poll
  interval); lock files are outside the watched `assets/` folder.
