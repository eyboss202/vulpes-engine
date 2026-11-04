# ADR 0008 — OS directories without the `directories` crate

Status: Accepted (agent decision, 2026-11-03; owner may review)

## Context

The master prompt suggests `directories` "(or equivalent)" for OS
config/data/cache locations. `directories` 6 depends on `dirs-sys`, which
depends on `option-ext` (MPL-2.0). MPL-2.0 is a weak copyleft license; the
dependency policy allows only permissive licenses without the owner's
approval, and `cargo deny` rejects it.

## Decision

Implement the few locations Aupus needs in `aupus-app::dirs` (~60 lines),
following each platform's convention:

| OS | config | data | logs | cache |
|---|---|---|---|---|
| Linux/BSD | `$XDG_CONFIG_HOME/aupus` | `$XDG_DATA_HOME/aupus` | `$XDG_STATE_HOME/aupus/logs` | `$XDG_CACHE_HOME/aupus` |
| macOS | `~/Library/Application Support/aupus/config` | `…/aupus/data` | `~/Library/Logs/aupus` | `~/Library/Caches/aupus` |
| Windows | `%APPDATA%\aupus\config` | `%APPDATA%\aupus\data` | `%LOCALAPPDATA%\aupus\logs` | `%LOCALAPPDATA%\aupus\cache` |

`AUPUS_HOME` relocates everything under one folder (tests, portable use).

## Alternatives considered

- Allow MPL-2.0 in `deny.toml`: the owner's decision (§0.9); not needed
  for something this small.
- `etcetera` or `home` crates: possible, but the logic is trivial and
  avoiding a dependency is simpler.

## Consequences

- Windows uses environment variables rather than the Known Folder API;
  redirected folders are still honored because `%APPDATA%` reflects them.
