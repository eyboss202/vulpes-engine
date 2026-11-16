# Contributing to Vulpes Engine

Thank you for your interest! Vulpes is **pre-alpha** and developed in the
open. Please read this before opening an issue or pull request.

## Ground rules

- **Features must be real.** No placeholder buttons, disabled menu
  entries for future features, empty panels or fake progress. If
  something does not work yet, leave it out and (if relevant) add it to
  `docs/ROADMAP.md`.
- Keep UI code thin: operations belong in the shared crates
  (`vulpes-core`, `vulpes-app`, `vulpes-render`) so the GUI and the CLI share
  one implementation and it can be tested without a window.
- Follow the [Code of Conduct](CODE_OF_CONDUCT.md).
- Significant technical decisions are recorded as ADRs in
  `docs/decisions/`.

## Building and testing

Prerequisites: a stable Rust toolchain (install via <https://rustup.rs>).
On Linux, GUI apps also need the usual X11/Wayland development
libraries (see the README).

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check        # cargo install cargo-deny --locked
```

All five must pass before a pull request is merged. GPU rendering tests
use a software adapter when available and skip with an explicit message
when no adapter exists.

## Branches and commits

- One branch per change: `feat/<short-name>`, `fix/<short-name>`,
  `docs/<short-name>`, `chore/<short-name>`.
- Conventional commit messages: `feat:`, `fix:`, `docs:`, `test:`,
  `refactor:`, `chore:`.
- Outside contributors work in their own forks and open pull requests;
  only the maintainer merges into the Vulpes repository.

## Dependencies and assets

- Only permissively licensed dependencies (MIT, Apache-2.0, BSD, zlib,
  ISC, Unicode, …). No GPL, LGPL or AGPL. `cargo deny check` enforces this.
- Assets must be original or CC0 / CC-BY / MIT / Apache / SIL OFL, and
  each must be recorded in `THIRD_PARTY_NOTICES.md`.
- Never commit secrets, tokens, `.env` files, personal data or absolute
  paths from your machine.

## License of contributions

Vulpes Engine is dual-licensed under the MIT license and the Apache
License, Version 2.0, at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms
or conditions.
