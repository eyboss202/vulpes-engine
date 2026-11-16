# Vulpes Engine — Product Vision (PRD summary)

This is a concise summary of `docs/MASTER_PROMPT.md`, which remains the
source of truth.

## Identity

Vulpes Engine is a professional, open-source, cross-platform 3D
game-development ecosystem. Its central experience:

**Vulpes Hub → Vulpes Editor for complete project development, or
independent focused applications (starting with Material Studio) for
specific tasks.**

## Principles

1. Professional quality — coherent UX, predictable behavior.
2. Creator control — users choose complexity, fidelity and performance.
3. Adaptable graphics — high-end and lightweight rendering alike.
4. Modularity with cohesion — independent tools, one project model.
5. One ecosystem, multiple entry points.
6. GUI and automation are peers — CLI exposes the same operations.
7. AI is optional — never required, never the brand.
8. Cross-platform intent — Windows, Linux, macOS editors.
9. Honest delivery — no fake buttons or invented capabilities.

## Applications

| Application | Role |
|---|---|
| Vulpes Hub | Discover, create, import and open projects; launch the Editor and focused tools; settings and diagnostics. Not a second editor. |
| Vulpes Editor | Integrated workspace for whole projects (Stage 1: asset browser, inspector, viewport, log). Launches focused tools for the selected asset. |
| Material Studio | Focused tool for glTF 2.0 metallic-roughness materials with a real wgpu preview. Opens standalone or from the Hub/Editor. |
| `vulpes` CLI | Create, inspect, list and validate projects; machine-readable output. |

## Key user journeys (acceptance scenarios, master prompt §15)

- **A** Hub → Open Project → Editor.
- **B** Hub → Material Studio → pick project/material → edit and save,
  without the Editor.
- **C** Editor → select material → open it in Material Studio directly.
- **D** A material saved in Material Studio shows up updated in an open
  Editor as the same asset (same UUID), no import step.
- **E** Everything works without AI; CLI automation uses the same
  project model.
- **F** No forced visual style or fixed quality preset.

## Visual direction: Technical Studio

Dark navy and graphite foundations, blue primary accent, restrained
orange for highlights/warnings, high legibility, dense but uncluttered
panels, restrained motion. No neon, glassmorphism or ornamental effects.

## Non-goals (unless the owner approves)

AI as a requirement, paid services, AAA or console claims, empty
placeholder Studios, forcing the Editor for focused work, deleting user
projects without confirmation.
