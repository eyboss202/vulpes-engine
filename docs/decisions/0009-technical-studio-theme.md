# ADR 0009 — Technical Studio theme and bundled fonts

Status: Accepted

## Context

The owner chose the **Technical Studio** visual direction (master prompt
§3.1): dark navy/graphite, blue accent, restrained orange, high legibility.
All applications must look like one ecosystem.

egui's built-in fonts (`epaint_default_fonts`) are licensed
`(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`; the Ubuntu Font
License is outside the asset policy (CC0/CC-BY/MIT/Apache/OFL), so
`cargo deny` rejects it.

## Decision

- `vulpes-ui::theme` defines the palette, spacing scale, text styles and an
  `egui::Style`; `theme::install(ctx, ui_scale)` is called by every app.
- egui/eframe are built **without** `default_fonts`. Vulpes bundles:
  - **Inter** 4.1 Regular and SemiBold (UI text, headings), SIL OFL 1.1.
  - **JetBrains Mono** 2.304 Regular (ids, paths, logs), SIL OFL 1.1.
  License texts live next to the files in `crates/vulpes-ui/assets/fonts/`
  and are listed in `THIRD_PARTY_NOTICES.md`.
- Palette contrast is unit-tested against WCAG 2.x: primary text ≥ 7:1,
  secondary and status colors ≥ 4.5:1 on panel surfaces, white on accent
  fills ≥ 4.5:1.
- Icons: no icon font. Status is shown with drawn dots/badges and text, so
  every control has a readable label. An OFL/MIT icon set can be added
  later via a new ADR.
- Shared widgets (section headers, badges, primary/danger buttons, empty
  states, banners, confirm dialogs, notifications) live in
  `vulpes-ui::widgets`.

## Alternatives considered

- Allow `Ubuntu-font-1.0` in `deny.toml`: reserved for the owner; bundling
  OFL fonts is policy-compliant and gives better typography anyway.
- Light theme: not requested; can be added because all colors go through
  the palette.

## Consequences

- ~1.1 MB of font data is embedded in each GUI binary.
- Characters outside Inter/JetBrains Mono coverage (e.g. emoji, CJK)
  render as replacement boxes. Documented in `KNOWN_LIMITATIONS.md`.
