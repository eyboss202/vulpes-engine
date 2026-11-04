# ADR 0014 — Point and spot lights in scenes

Status: Accepted (extends ADR 0012; format v0, unstable)

## Decision

- `[entities.light]` gains `type = "point" | "spot"` besides
  `"directional"`. Point and spot lights add `range` (metres, where the
  light reaches zero); spot lights add `inner_cone_degrees` and
  `outer_cone_degrees` (half-angles). These fields are written only for
  the kinds that use them, so existing directional lights are unchanged.
- Attenuation follows glTF `KHR_lights_punctual`: intensity / distance²
  times a smooth window that reaches zero at `range`; spot lights fade
  between the inner and outer cone. Spot and directional lights shine
  along the entity's −Z axis.
- The renderer uses the scene's first directional light (with shadows)
  plus up to 8 point/spot lights (in entity order); more are ignored.
  Point and spot lights do not cast shadows yet.

## Alternatives considered

- A light list outside entities: lights would lose transforms, hierarchy
  and the editor tooling entities already have.
- Clustered/forward+ lighting for many lights: unnecessary for Stage 3's
  scene sizes; can replace the fixed array later without format changes.
