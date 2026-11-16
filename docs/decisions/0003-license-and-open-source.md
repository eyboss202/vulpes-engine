# ADR 0003 — MIT OR Apache-2.0, public repository

Status: Accepted (fixed by the owner, master prompt §0.10)

## Decision

- Code is dual-licensed **MIT OR Apache-2.0** (`LICENSE-MIT`,
  `LICENSE-APACHE`), copyright holder `eyboss202` (owner's choice,
  2026-11-03). `license = "MIT OR Apache-2.0"` in the workspace manifest.
- Contributions are inbound = outbound, using the standard Apache-2.0
  §5 wording (see `CONTRIBUTING.md`).
- The license does not grant rights to the "Vulpes" name or logos.
- Dependencies: permissive licenses only (MIT, Apache-2.0, BSD, zlib, ISC,
  Unicode, BSL-1.0, CC0 and similar). No GPL/LGPL/AGPL. Enforced by
  `cargo deny check` (`deny.toml`) locally and in CI.
- Bundled assets only if original or CC0 / CC-BY / MIT / Apache / OFL,
  each recorded in `THIRD_PARTY_NOTICES.md`.
- Code of conduct: Contributor Covenant 3.0; reports go privately to the
  maintainer via their GitHub profile (owner's choice; no email address
  is published).
- No telemetry.

## Alternatives considered

- MIT only or Apache-2.0 only: the dual license is the Rust ecosystem
  convention (wgpu, egui, Bevy) and maximizes compatibility.
- Copyleft (GPL/MPL): rejected by the owner; would complicate use in
  commercial games.

## Consequences

- Any new dependency with a license outside the allow list fails CI and
  requires the owner's decision.
