//! A 3D scene view inside egui: renders a `vulpes_core::Scene` with
//! `vulpes-render`'s `SceneRenderer`, with orbit (left drag), pan (middle
//! drag or Shift + left drag) and zoom (scroll), click-to-select and an
//! outline around the selected entity.

use std::path::Path;

use eframe::egui_wgpu::{self, wgpu};
use egui::{Pos2, Rect, Sense, Stroke, TextureId, Ui, Vec2};
use glam::{Mat4, Vec3, Vec4};
use vulpes_core::{AssetDatabase, EntityId, Material, Scene, WorldCollider, WorldShape};
use vulpes_render::{OrbitCamera, PreviewRenderer, PreviewTarget, SceneRenderInfo, SceneRenderer};

use crate::gizmo::{self, Axis, GizmoDrag, GizmoMode, Projector};
use crate::theme::palette;

/// Drag-and-drop payload for assets dragged from an asset list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetPayload {
    /// Asset id.
    pub id: vulpes_core::AssetId,
    /// Asset kind.
    pub kind: vulpes_core::AssetKind,
}

/// What happened in the view this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneViewEvent {
    /// The user clicked: `Some(Some(id))` on an entity, `Some(None)` on
    /// empty space.
    pub clicked: Option<Option<EntityId>>,
    /// A gizmo drag set this entity's new local transform.
    pub transform: Option<(EntityId, Mat4)>,
    /// An asset was dropped on the view, over this entity (if any).
    pub dropped: Option<(AssetPayload, Option<EntityId>)>,
}

/// State of one scene view.
pub struct SceneViewport {
    renderer: PreviewRenderer,
    scenes: SceneRenderer,
    target: Option<(PreviewTarget, TextureId)>,
    info: SceneRenderInfo,
    framed_scene: Option<vulpes_core::AssetId>,
    drag: Option<(EntityId, GizmoDrag, Mat4)>,
    /// Camera (public for "frame" and reset actions).
    pub camera: OrbitCamera,
    /// What the gizmo does.
    pub gizmo_mode: GizmoMode,
}

impl std::fmt::Debug for SceneViewport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneViewport")
            .field("camera", &self.camera)
            .finish_non_exhaustive()
    }
}

/// Ray–box intersection (slab method). Returns the entry distance.
pub fn ray_hits_box(origin: Vec3, dir: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inv = dir.recip();
    let t1 = (lo - origin) * inv;
    let t2 = (hi - origin) * inv;
    let tmin = t1.min(t2).max_element();
    let tmax = t1.max(t2).min_element();
    (tmax >= tmin.max(0.0)).then_some(tmin.max(0.0))
}

impl SceneViewport {
    /// Creates the view on eframe's wgpu device.
    pub fn new(render_state: &egui_wgpu::RenderState) -> Self {
        SceneViewport {
            renderer: PreviewRenderer::new(&render_state.device, &render_state.queue),
            scenes: {
                let mut s = SceneRenderer::default();
                s.show_grid = true;
                s
            },
            target: None,
            info: SceneRenderInfo::default(),
            framed_scene: None,
            drag: None,
            camera: OrbitCamera::default(),
            gizmo_mode: GizmoMode::default(),
        }
    }

    /// What the last render found (bounds, problems, drawn objects).
    pub fn info(&self) -> &SceneRenderInfo {
        &self.info
    }

    /// Re-checks mesh and texture files on the next frame.
    pub fn reload_files(&mut self) {
        self.scenes.reload_files();
    }

    /// Points the camera at `entity` (or at everything when `None`),
    /// keeping the viewing angle.
    pub fn frame(&mut self, entity: Option<EntityId>) {
        let bounds = match entity {
            Some(id) => self
                .info
                .entity_bounds
                .iter()
                .find(|(e, _, _)| *e == id)
                .map(|(_, lo, hi)| (*lo, *hi)),
            None => self.info.bounds,
        };
        let (lo, hi) = bounds.unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
        let mut c = OrbitCamera::framing((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        c.yaw = self.camera.yaw;
        c.pitch = self.camera.pitch;
        // Keep the zoom range wide enough for the whole scene.
        if let Some((a, b)) = self.info.bounds {
            c.max_distance = c
                .max_distance
                .max(OrbitCamera::framing(Vec3::ZERO, (b - a).length() * 0.5).max_distance);
        }
        self.camera = c;
    }

    fn view_proj(&self, rect: Rect) -> Mat4 {
        self.camera.view_proj(rect.width() / rect.height().max(1.0))
    }

    fn pick(&self, rect: Rect, pos: Pos2) -> Option<EntityId> {
        let ndc = Vec3::new(
            (pos.x - rect.left()) / rect.width() * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / rect.height() * 2.0,
            0.0,
        );
        let inv = self.view_proj(rect).inverse();
        let near = inv.project_point3(ndc);
        let far = inv.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
        let dir = (far - near).normalize_or_zero();
        self.info
            .entity_bounds
            .iter()
            .filter_map(|(id, lo, hi)| ray_hits_box(near, dir, *lo, *hi).map(|t| (t, *id)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Draws the scene filling the available space. When `editable`, the
    /// selected entity gets a transform gizmo.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        render_state: &egui_wgpu::RenderState,
        project_root: &Path,
        scene: &Scene,
        db: &AssetDatabase,
        overrides: &[&Material],
        selected: Option<EntityId>,
        editable: bool,
    ) -> SceneViewEvent {
        let size = ui.available_size().max(Vec2::splat(64.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let mut event = SceneViewEvent {
            clicked: None,
            transform: None,
            dropped: None,
        };
        if let Some(payload) = response.dnd_release_payload::<AssetPayload>() {
            let target = response.hover_pos().and_then(|p| self.pick(rect, p));
            event.dropped = Some((*payload, target));
        }
        let dragging_asset = response.dnd_hover_payload::<AssetPayload>().is_some();

        // Gizmo: the selected entity's world transform and handle under the
        // pointer.
        let proj = Projector {
            view_proj: self.view_proj(rect),
            rect,
        };
        let world = scene.world_transforms();
        let target = selected
            .filter(|_| editable)
            .and_then(|id| world.get(&id).map(|w| (id, *w)));
        let length = gizmo::handle_length(self.camera.distance);
        let mode = self.gizmo_mode;
        let hit_at = |p: Pos2| {
            target.and_then(|(_, w)| {
                gizmo::hit(
                    &proj,
                    mode,
                    w.transform_point3(Vec3::ZERO),
                    gizmo::axes_for(mode, w),
                    length,
                    p,
                    7.0,
                )
            })
        };
        let hovered_axis = response.hover_pos().and_then(hit_at);
        let icons = entity_icons(&proj, scene, &world);
        let press = ui.input(|i| i.pointer.press_origin());
        if self.drag.is_none()
            && response.drag_started_by(egui::PointerButton::Primary)
            && let (Some(origin), Some((id, w))) = (press, target)
            && let Some(axis) = hit_at(origin)
        {
            let parents = scene.effective_parents();
            let parent_world = parents
                .get(&id)
                .copied()
                .flatten()
                .and_then(|p| world.get(&p).copied())
                .unwrap_or(Mat4::IDENTITY);
            self.drag = Some((
                id,
                GizmoDrag {
                    mode,
                    axis,
                    start_world: w,
                    length,
                },
                parent_world.inverse(),
            ));
        }
        let gizmo_active = self.drag.is_some();
        if let Some((id, drag, parent_inv)) = &self.drag {
            if let (Some(origin), Some(now)) = (press, response.interact_pointer_pos()) {
                let world_now = drag.apply(&proj, now - origin);
                let local = *parent_inv * world_now;
                if local.is_finite() {
                    event.transform = Some((*id, local));
                }
            }
            if !response.dragged() {
                self.drag = None;
            }
        }

        let shift = ui.input(|i| i.modifiers.shift);
        if gizmo_active {
            // The gizmo owns this drag.
        } else if response.dragged_by(egui::PointerButton::Middle)
            || (shift && response.dragged_by(egui::PointerButton::Primary))
        {
            let d = response.drag_delta();
            self.camera.pan(d.x, d.y, rect.height());
        } else if response.dragged_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta();
            self.camera.orbit(d.x, d.y);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom(scroll);
            }
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            // Light and camera icons take priority over objects' boxes.
            let icon = icons
                .iter()
                .map(|i| (i.pos.distance(pos), i.entity))
                .filter(|(d, _)| *d <= 12.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, e)| e);
            event.clicked = Some(icon.or_else(|| self.pick(rect, pos)));
        }

        let ppp = ui.ctx().pixels_per_point();
        let px = (
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        );
        self.render(render_state, px, project_root, scene, db, overrides);

        if let Some((_, id)) = &self.target {
            ui.painter().image(
                *id,
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        if let Some(sel) = selected
            && let Some((_, lo, hi)) = self.info.entity_bounds.iter().find(|(e, _, _)| *e == sel)
        {
            self.outline(ui, rect, *lo, *hi);
        }
        if let Some(sel) = selected {
            draw_colliders(ui, &proj, scene, &world, sel);
        }
        draw_icons(ui, &proj, &icons, selected, length);
        if let Some((_, w)) = target {
            // Draw at the transform being dragged, so the gizmo follows.
            let w = match (&event.transform, &self.drag) {
                (Some(_), Some((_, d, _))) => press
                    .zip(response.interact_pointer_pos())
                    .map(|(o, n)| d.apply(&proj, n - o))
                    .unwrap_or(w),
                _ => w,
            };
            let active = self.drag.map(|(_, d, _)| d.axis).or(hovered_axis);
            draw_gizmo(ui, &proj, mode, w, length, active);
        }
        if dragging_asset {
            // Show where a dropped material would go.
            if let Some(id) = response.hover_pos().and_then(|p| self.pick(rect, p))
                && let Some((_, lo, hi)) = self.info.entity_bounds.iter().find(|(e, _, _)| *e == id)
            {
                self.outline(ui, rect, *lo, *hi);
            }
        }
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(
                if dragging_asset { 2.0 } else { 1.0 },
                if dragging_asset {
                    palette::ACCENT
                } else {
                    palette::BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
        event
    }

    fn outline(&self, ui: &Ui, rect: Rect, lo: Vec3, hi: Vec3) {
        let vp = self.view_proj(rect);
        let corner = |i: usize| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        };
        let to_screen = |p: Vec3| -> Option<Pos2> {
            let c = vp * Vec4::new(p.x, p.y, p.z, 1.0);
            if c.w <= 1e-5 {
                return None;
            }
            let n = c.truncate() / c.w;
            Some(egui::pos2(
                rect.left() + (n.x + 1.0) * 0.5 * rect.width(),
                rect.top() + (1.0 - n.y) * 0.5 * rect.height(),
            ))
        };
        let stroke = Stroke::new(1.5, palette::ORANGE);
        let painter = ui.painter().with_clip_rect(rect);
        for (a, b) in BOX_EDGES {
            if let (Some(pa), Some(pb)) = (to_screen(corner(a)), to_screen(corner(b))) {
                painter.line_segment([pa, pb], stroke);
            }
        }
    }

    fn render(
        &mut self,
        rs: &egui_wgpu::RenderState,
        px: (u32, u32),
        project_root: &Path,
        scene: &Scene,
        db: &AssetDatabase,
        overrides: &[&Material],
    ) {
        let device = &rs.device;
        let needs_target = self.target.as_ref().is_none_or(|(t, _)| t.size() != px);
        if needs_target {
            let target = PreviewTarget::new(device, px.0, px.1);
            let mut renderer = rs.renderer.write();
            let id = match self.target.take() {
                Some((_, id)) => {
                    renderer.update_egui_texture_from_wgpu_texture(
                        device,
                        &target.display_view,
                        wgpu::FilterMode::Linear,
                        id,
                    );
                    id
                }
                None => renderer.register_native_texture(
                    device,
                    &target.display_view,
                    wgpu::FilterMode::Linear,
                ),
            };
            self.target = Some((target, id));
        }
        let Some((target, _)) = &self.target else {
            return;
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vulpes-scene-view"),
        });
        self.info = self.scenes.render(
            &self.renderer,
            device,
            &rs.queue,
            &mut encoder,
            target,
            project_root,
            scene,
            db,
            overrides,
            &self.camera,
        );
        rs.queue.submit([encoder.finish()]);
        // Frame a newly opened scene once its bounds are known.
        if self.framed_scene != Some(scene.id) {
            self.framed_scene = Some(scene.id);
            self.frame(None);
        }
    }
}

/// Draws the colliders of `selected` and those belonging to its rigid
/// body, as wireframes.
fn draw_colliders(
    ui: &Ui,
    proj: &Projector,
    scene: &Scene,
    world: &std::collections::HashMap<EntityId, Mat4>,
    selected: EntityId,
) {
    let owners = scene.collider_owners();
    let painter = ui.painter().with_clip_rect(proj.rect);
    let stroke = Stroke::new(1.5, palette::SUCCESS);
    for (id, owner) in &owners {
        if *id != selected && *owner != Some(selected) {
            continue;
        }
        let (Some(e), Some(w)) = (scene.entity(*id), world.get(id)) else {
            continue;
        };
        let Some(c) = &e.collider else { continue };
        for (a, b) in collider_lines(&c.in_world(*w)) {
            if let (Some(pa), Some(pb)) = (proj.to_screen(a), proj.to_screen(b)) {
                painter.line_segment([pa, pb], stroke);
            }
        }
    }
}

/// World-space line segments outlining a collider: a box's edges, three
/// great circles of a sphere, a capsule's end rings, sides and caps.
pub fn collider_lines(c: &WorldCollider) -> Vec<(Vec3, Vec3)> {
    const SEGMENTS: usize = 32;
    let at = |p: Vec3| c.center + c.rotation * p;
    // Points on an arc in the plane of `u`, `v` around local `o`.
    let arc =
        |out: &mut Vec<(Vec3, Vec3)>, o: Vec3, u: Vec3, v: Vec3, r: f32, from: f32, to: f32| {
            let n = ((SEGMENTS as f32) * (to - from).abs() / std::f32::consts::TAU)
                .ceil()
                .max(1.0) as usize;
            let point = |i: usize| {
                let t = from + (to - from) * i as f32 / n as f32;
                at(o + (u * t.cos() + v * t.sin()) * r)
            };
            for i in 0..n {
                out.push((point(i), point(i + 1)));
            }
        };
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    let mut out = Vec::new();
    match c.shape {
        WorldShape::Box { half_extents: h } => {
            let corner = |i: usize| {
                at(Vec3::new(
                    if i & 1 == 0 { -h.x } else { h.x },
                    if i & 2 == 0 { -h.y } else { h.y },
                    if i & 4 == 0 { -h.z } else { h.z },
                ))
            };
            for (a, b) in BOX_EDGES {
                out.push((corner(a), corner(b)));
            }
        }
        WorldShape::Sphere { radius } => {
            arc(&mut out, Vec3::ZERO, Vec3::X, Vec3::Y, radius, 0.0, tau);
            arc(&mut out, Vec3::ZERO, Vec3::Y, Vec3::Z, radius, 0.0, tau);
            arc(&mut out, Vec3::ZERO, Vec3::Z, Vec3::X, radius, 0.0, tau);
        }
        WorldShape::Capsule {
            half_height: hh,
            radius: r,
        } => {
            let (top, bottom) = (Vec3::Y * hh, -Vec3::Y * hh);
            arc(&mut out, top, Vec3::Z, Vec3::X, r, 0.0, tau);
            arc(&mut out, bottom, Vec3::Z, Vec3::X, r, 0.0, tau);
            for side in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                out.push((at(top + side * r), at(bottom + side * r)));
            }
            for u in [Vec3::X, Vec3::Z] {
                arc(&mut out, top, u, Vec3::Y, r, 0.0, pi);
                arc(&mut out, bottom, u, Vec3::Y, r, pi, tau);
            }
        }
    }
    out
}

/// Corner index pairs of a box's 12 edges (bit 0 = x, 1 = y, 2 = z).
const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// A light or camera shown as an icon at its origin.
struct EntityIcon {
    entity: EntityId,
    pos: Pos2,
    kind: char,
    world: Mat4,
}

fn entity_icons(
    proj: &Projector,
    scene: &Scene,
    world: &std::collections::HashMap<EntityId, Mat4>,
) -> Vec<EntityIcon> {
    scene
        .entities
        .iter()
        .filter_map(|e| {
            let kind = if let Some(l) = &e.light {
                match l.kind {
                    vulpes_core::LightKind::Directional => 'L',
                    vulpes_core::LightKind::Point => 'P',
                    vulpes_core::LightKind::Spot => 'S',
                }
            } else if e.camera.is_some() {
                'C'
            } else {
                return None;
            };
            let w = *world.get(&e.id)?;
            let origin = w.transform_point3(Vec3::ZERO);
            Some(EntityIcon {
                entity: e.id,
                pos: proj.to_screen(origin)?,
                kind,
                world: w,
            })
        })
        .collect()
}

fn draw_icons(
    ui: &Ui,
    proj: &Projector,
    icons: &[EntityIcon],
    selected: Option<EntityId>,
    length: f32,
) {
    let painter = ui.painter().with_clip_rect(proj.rect);
    for icon in icons {
        let origin = icon.world.transform_point3(Vec3::ZERO);
        let dir = icon
            .world
            .transform_vector3(Vec3::NEG_Z)
            .normalize_or_zero();
        let facing = proj.to_screen(origin + dir * length * 0.8);
        let color = if icon.kind == 'C' {
            palette::ACCENT
        } else {
            palette::ORANGE
        };
        let selected = selected == Some(icon.entity);
        // Point lights shine everywhere: no direction arrow.
        if let Some(f) = facing.filter(|_| icon.kind != 'P') {
            painter.arrow(
                icon.pos,
                f - icon.pos,
                Stroke::new(1.5, color.gamma_multiply(0.8)),
            );
        }
        painter.circle(
            icon.pos,
            9.0,
            palette::BG_APP.gamma_multiply(0.9),
            Stroke::new(
                if selected { 2.5 } else { 1.5 },
                if selected {
                    egui::Color32::WHITE
                } else {
                    color
                },
            ),
        );
        painter.text(
            icon.pos,
            egui::Align2::CENTER_CENTER,
            icon.kind,
            egui::FontId::proportional(11.0),
            color,
        );
    }
}

fn draw_gizmo(
    ui: &Ui,
    proj: &Projector,
    mode: GizmoMode,
    world: Mat4,
    length: f32,
    active: Option<Axis>,
) {
    let painter = ui.painter().with_clip_rect(proj.rect);
    let origin = world.transform_point3(Vec3::ZERO);
    let Some(o) = proj.to_screen(origin) else {
        return;
    };
    let axes = gizmo::axes_for(mode, world);
    for (axis, dir) in Axis::ALL.into_iter().zip(axes) {
        let color = if active == Some(axis) {
            egui::Color32::from_rgb(255, 214, 10)
        } else {
            axis.color()
        };
        let stroke = Stroke::new(if active == Some(axis) { 3.0 } else { 2.0 }, color);
        match mode {
            GizmoMode::Move | GizmoMode::Scale => {
                let Some(end) = proj.to_screen(origin + dir * length) else {
                    continue;
                };
                painter.line_segment([o, end], stroke);
                if mode == GizmoMode::Move {
                    painter.circle_filled(end, 5.0, color);
                } else {
                    painter.rect_filled(Rect::from_center_size(end, Vec2::splat(9.0)), 1.0, color);
                }
            }
            GizmoMode::Rotate => {
                let pts = gizmo::ring(proj, origin, axis, length);
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
    }
    painter.circle_filled(o, 3.0, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_core::{Collider, ColliderShape};

    #[test]
    fn collider_outlines_enclose_the_shape() {
        let world = Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0));
        let extent = |c: &Collider| {
            let lines = collider_lines(&c.in_world(world));
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for (a, b) in &lines {
                lo = lo.min(a.min(*b));
                hi = hi.max(a.max(*b));
            }
            (lines.len(), lo, hi)
        };
        let (n, lo, hi) = extent(&Collider::default());
        assert_eq!(n, 12);
        assert_eq!(
            (lo, hi),
            (Vec3::new(-0.5, 1.5, -0.5), Vec3::new(0.5, 2.5, 0.5))
        );
        let sphere = Collider {
            shape: ColliderShape::Sphere,
            ..Collider::default()
        };
        let (_, lo, hi) = extent(&sphere);
        assert!((hi.y - 2.5).abs() < 1e-4 && (lo.x + 0.5).abs() < 1e-4);
        let capsule = Collider {
            shape: ColliderShape::Capsule,
            ..Collider::default()
        };
        // Height 1 between the end-sphere centres plus radius 0.5 each end.
        let (_, lo, hi) = extent(&capsule);
        assert!(
            (hi.y - 3.0).abs() < 1e-4 && (lo.y - 1.0).abs() < 1e-4,
            "{lo} {hi}"
        );
    }

    #[test]
    fn rays_hit_the_nearest_face_of_boxes() {
        let lo = Vec3::splat(-1.0);
        let hi = Vec3::splat(1.0);
        let t = ray_hits_box(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, lo, hi).unwrap();
        assert!((t - 4.0).abs() < 1e-5);
        assert!(ray_hits_box(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z, lo, hi).is_none());
        assert!(
            ray_hits_box(Vec3::new(0.0, 0.0, 5.0), Vec3::Z, lo, hi).is_none(),
            "behind"
        );
        assert_eq!(
            ray_hits_box(Vec3::ZERO, Vec3::X, lo, hi),
            Some(0.0),
            "inside"
        );
    }
}
