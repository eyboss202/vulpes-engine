# ADR 0002 — wgpu, eframe/egui and egui_dock

Status: Accepted (fixed by the owner, master prompt §0.2)

## Context

The Hub, Editor and focused Studios need a native UI with dockable panels
and an embedded 3D viewport, on integrated GPUs as well as discrete ones.
Automated tests must not require a physical GPU.

## Decision

- Rendering: `wgpu` (Vulkan / Metal / DX12, GL fallback where wgpu
  supports it) with WGSL shaders.
- App shell: `eframe` with the wgpu backend (`winit` underneath).
- UI: `egui`, with `egui_dock` for dockable workspaces.
- 3D viewports render with wgpu into an offscreen texture that egui
  displays through `egui-wgpu`'s texture registration, sharing the same
  `wgpu::Device` as the UI.

### Versions (November 2026)

| Crate | Version | Why |
|---|---|---|
| `egui_dock` | 0.21 | latest; depends on egui 0.36 |
| `eframe` / `egui` / `egui-wgpu` | 0.36 | matches `egui_dock` (0.37 exists but no dock release for it yet) |
| `wgpu` | 30 | what `egui-wgpu` 0.36 uses; the render crate must use the same major version to share the device |

When `egui_dock` supports a newer egui, upgrade all of them together.

## Alternatives considered

- `egui_tiles` instead of `egui_dock`: also maintained, but `egui_dock`
  provides tab-style docking closer to professional editors.
- Separate window for the viewport: simpler, but breaks the integrated
  workspace requirement.

## Consequences

- One GPU device per process, owned by eframe; the render crate accepts a
  `wgpu::Device`/`Queue` from the caller, so it can also be driven by a
  headless test device (software adapter such as lavapipe).
