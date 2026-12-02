# Third-Party Notices

Vulpes Engine's own code is licensed under MIT OR Apache-2.0.

## Bundled third-party content

| Item | Source | Author | License | Used in |
|---|---|---|---|---|
| Contributor Covenant 3.0 (text of `CODE_OF_CONDUCT.md`, reporting section adapted) | https://www.contributor-covenant.org/version/3/0/ | Organization for Ethical Source | CC BY-SA 4.0 | `CODE_OF_CONDUCT.md` |
| Inter 4.1 (Regular, SemiBold) | https://github.com/rsms/inter (release v4.1) | The Inter Project Authors | SIL OFL 1.1 (`crates/vulpes-ui/assets/fonts/Inter-LICENSE.txt`) | `crates/vulpes-ui/assets/fonts/Inter-*.ttf` — UI typeface |
| JetBrains Mono 2.304 (Regular) | https://github.com/JetBrains/JetBrainsMono (release v2.304) | The JetBrains Mono Project Authors | SIL OFL 1.1 (`crates/vulpes-ui/assets/fonts/JetBrainsMono-OFL.txt`) | `crates/vulpes-ui/assets/fonts/JetBrainsMono-Regular.ttf` — monospace typeface |
| Apache License 2.0 text | https://www.apache.org/licenses/LICENSE-2.0 | The Apache Software Foundation | — (license text) | `LICENSE-APACHE` |

No other third-party fonts, icons, textures, meshes or assets are
bundled. Every asset added to the repository must be listed here with its
source, author and license (CC0, CC-BY, MIT, Apache-2.0 or SIL OFL only).

## Project assets

| Item | Source | Author | License | Used in |
|---|---|---|---|---|
| Vulpes logo (master `Logo/Vulpes-Engine-logo.png`; derived `crates/vulpes-ui/assets/logo/vulpes-logo-{256,64}.png`, made by `make_icons.py` in that folder) | Created for the project | Project owner (eyboss202) | Not covered by the code license: MIT OR Apache-2.0 grants no rights to the Vulpes name or logo (ADR 0003) | Window icons and the Hub navigation (`vulpes-ui::branding`), README |

## Rust dependencies

Rust crate dependencies are not vendored; they are downloaded by Cargo
and their licenses are checked by `cargo deny check` against the allow
list in `deny.toml` (permissive licenses only). To list them:

```sh
cargo deny list
```
