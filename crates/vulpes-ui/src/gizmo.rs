//! Transform gizmos for the scene view: move and rotate along/around world
//! axes, scale along local axes. Everything here is plain math on a
//! projection, so it is unit-tested without a window.

use egui::{Color32, Pos2, Rect, Vec2};
use glam::{Mat4, Quat, Vec3, Vec4};

/// What dragging a handle does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoMode {
    /// Translate along a world axis.
    #[default]
    Move,
    /// Rotate around a world axis through the entity's origin.
    Rotate,
    /// Scale along one of the entity's local axes.
    Scale,
}

impl GizmoMode {
    /// All modes with their keyboard shortcut.
    pub const ALL: [(GizmoMode, &'static str, &'static str); 3] = [
        (GizmoMode::Move, "Move", "W"),
        (GizmoMode::Rotate, "Rotate", "E"),
        (GizmoMode::Scale, "Scale", "R"),
    ];
}

/// A gizmo axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// All axes.
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// Unit vector.
    pub fn vec(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }

    /// Conventional colour (X red, Y green, Z blue), bright enough on the
    /// dark theme.
    pub fn color(self) -> Color32 {
        match self {
            Axis::X => Color32::from_rgb(235, 87, 87),
            Axis::Y => Color32::from_rgb(111, 207, 105),
            Axis::Z => Color32::from_rgb(86, 152, 255),
        }
    }
}

/// Maps world points to screen points for one view.
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    /// View-projection matrix.
    pub view_proj: Mat4,
    /// Screen rectangle of the view.
    pub rect: Rect,
}

impl Projector {
    /// Screen position of `p`, or `None` if it is behind the camera.
    pub fn to_screen(&self, p: Vec3) -> Option<Pos2> {
        let c = self.view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if c.w <= 1e-5 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(egui::pos2(
            self.rect.left() + (n.x + 1.0) * 0.5 * self.rect.width(),
            self.rect.top() + (1.0 - n.y) * 0.5 * self.rect.height(),
        ))
    }
}

/// World length of the handles: a constant fraction of the camera distance,
/// so the gizmo keeps the same size on screen.
pub fn handle_length(camera_distance: f32) -> f32 {
    camera_distance * 0.18
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}

/// Points of the ring around `axis` (for drawing and hit-testing rotation).
pub fn ring(proj: &Projector, origin: Vec3, axis: Axis, radius: f32) -> Vec<Pos2> {
    let a = axis.vec();
    let u = a.any_orthonormal_vector();
    let v = a.cross(u);
    (0..=48)
        .filter_map(|i| {
            let t = i as f32 / 48.0 * std::f32::consts::TAU;
            proj.to_screen(origin + (u * t.cos() + v * t.sin()) * radius)
        })
        .collect()
}

/// The axis handle under `pointer` (within `tolerance` pixels), if any.
pub fn hit(
    proj: &Projector,
    mode: GizmoMode,
    origin: Vec3,
    axes: [Vec3; 3],
    length: f32,
    pointer: Pos2,
    tolerance: f32,
) -> Option<Axis> {
    let o = proj.to_screen(origin)?;
    Axis::ALL
        .into_iter()
        .zip(axes)
        .filter_map(|(axis, dir)| {
            let d = match mode {
                GizmoMode::Move | GizmoMode::Scale => {
                    let end = proj.to_screen(origin + dir * length)?;
                    dist_to_segment(pointer, o, end)
                }
                GizmoMode::Rotate => ring(proj, origin, axis, length)
                    .windows(2)
                    .map(|w| dist_to_segment(pointer, w[0], w[1]))
                    .fold(f32::INFINITY, f32::min),
            };
            (d <= tolerance).then_some((d, axis))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, a)| a)
}

/// Screen direction (pixels per world unit) of `dir` at `origin`.
fn screen_axis(proj: &Projector, origin: Vec3, dir: Vec3, length: f32) -> Option<Vec2> {
    let a = proj.to_screen(origin)?;
    let b = proj.to_screen(origin + dir * length)?;
    let v = (b - a) / length;
    (v.length() > 1e-4).then_some(v)
}

/// A drag in progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GizmoDrag {
    /// What is being changed.
    pub mode: GizmoMode,
    /// Along/around which axis.
    pub axis: Axis,
    /// The entity's world transform when the drag started.
    pub start_world: Mat4,
    /// Handle length when the drag started.
    pub length: f32,
}

impl GizmoDrag {
    /// The entity's new world transform after the pointer moved by `delta`
    /// pixels since the drag started.
    pub fn apply(&self, proj: &Projector, delta: Vec2) -> Mat4 {
        let (_, rot, pos) = self.start_world.to_scale_rotation_translation();
        match self.mode {
            GizmoMode::Move => {
                let axis = self.axis.vec();
                let Some(s) = screen_axis(proj, pos, axis, self.length) else {
                    return self.start_world;
                };
                let along = delta.dot(s) / s.length_sq();
                Mat4::from_translation(axis * along) * self.start_world
            }
            GizmoMode::Rotate => {
                // Horizontal and vertical motion both turn the object; the
                // sign follows the direction the axis points on screen.
                let axis = self.axis.vec();
                let angle = (delta.x - delta.y) * 0.01;
                let r = Mat4::from_quat(Quat::from_axis_angle(axis, angle));
                Mat4::from_translation(pos) * r * Mat4::from_translation(-pos) * self.start_world
            }
            GizmoMode::Scale => {
                let local = rot * self.axis.vec();
                let Some(s) = screen_axis(proj, pos, local, self.length) else {
                    return self.start_world;
                };
                let along = delta.dot(s) / s.length_sq() / self.length;
                let factor = (1.0 + along).max(0.01);
                let mut f = Vec3::ONE;
                match self.axis {
                    Axis::X => f.x = factor,
                    Axis::Y => f.y = factor,
                    Axis::Z => f.z = factor,
                }
                self.start_world * Mat4::from_scale(f)
            }
        }
    }
}

/// Handle directions for `mode`: world axes for move/rotate, the entity's
/// local axes for scale.
pub fn axes_for(mode: GizmoMode, world: Mat4) -> [Vec3; 3] {
    match mode {
        GizmoMode::Move | GizmoMode::Rotate => [Vec3::X, Vec3::Y, Vec3::Z],
        GizmoMode::Scale => {
            let (_, rot, _) = world.to_scale_rotation_translation();
            [rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projector() -> Projector {
        // Camera at +Z looking at the origin: X right, Y up on screen.
        let camera = vulpes_render::OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
            ..Default::default()
        };
        Projector {
            view_proj: camera.view_proj(1.0),
            rect: Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0)),
        }
    }

    #[test]
    fn origin_projects_to_the_centre_and_behind_is_none() {
        let p = projector();
        let c = p.to_screen(Vec3::ZERO).unwrap();
        assert!((c.x - 200.0).abs() < 1e-3 && (c.y - 200.0).abs() < 1e-3);
        assert!(p.to_screen(Vec3::new(0.0, 0.0, 20.0)).is_none());
    }

    #[test]
    fn hits_the_axis_under_the_pointer() {
        let p = projector();
        let axes = axes_for(GizmoMode::Move, Mat4::IDENTITY);
        let x_end = p.to_screen(Vec3::X).unwrap();
        let mid = egui::pos2((200.0 + x_end.x) / 2.0, 200.0);
        assert_eq!(
            hit(&p, GizmoMode::Move, Vec3::ZERO, axes, 1.0, mid, 6.0),
            Some(Axis::X)
        );
        let y_end = p.to_screen(Vec3::Y).unwrap();
        assert_eq!(
            hit(&p, GizmoMode::Move, Vec3::ZERO, axes, 1.0, y_end, 6.0),
            Some(Axis::Y)
        );
        assert_eq!(
            hit(
                &p,
                GizmoMode::Move,
                Vec3::ZERO,
                axes,
                1.0,
                egui::pos2(380.0, 20.0),
                6.0
            ),
            None
        );
        // Rotation rings: a point only on the Z ring (circle in the XY plane).
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let on_ring = p.to_screen(Vec3::new(d, d, 0.0)).unwrap();
        assert_eq!(
            hit(&p, GizmoMode::Rotate, Vec3::ZERO, axes, 1.0, on_ring, 4.0),
            Some(Axis::Z)
        );
    }

    #[test]
    fn dragging_moves_along_the_axis_by_the_pointer_distance() {
        let p = projector();
        let start = Mat4::from_translation(Vec3::new(0.0, 0.0, 0.0));
        let drag = GizmoDrag {
            mode: GizmoMode::Move,
            axis: Axis::X,
            start_world: start,
            length: 1.0,
        };
        let px_per_unit = p.to_screen(Vec3::X).unwrap().x - 200.0;
        let moved = drag.apply(&p, egui::vec2(px_per_unit * 2.0, 37.0));
        let pos = moved.transform_point3(Vec3::ZERO);
        assert!((pos - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-3, "{pos}");
    }

    #[test]
    fn rotation_keeps_the_position_and_scale_only_changes_one_axis() {
        let p = projector();
        let start = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let rot = GizmoDrag {
            mode: GizmoMode::Rotate,
            axis: Axis::Y,
            start_world: start,
            length: 1.0,
        }
        .apply(&p, egui::vec2(100.0, 0.0));
        assert!((rot.transform_point3(Vec3::ZERO) - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-4);
        let (_, q, _) = rot.to_scale_rotation_translation();
        assert!((q.to_axis_angle().1 - 1.0).abs() < 1e-3);

        let scaled = GizmoDrag {
            mode: GizmoMode::Scale,
            axis: Axis::Y,
            start_world: Mat4::IDENTITY,
            length: 1.0,
        }
        .apply(
            &p,
            egui::vec2(
                0.0,
                -(p.to_screen(Vec3::ZERO).unwrap().y - p.to_screen(Vec3::Y).unwrap().y),
            ),
        );
        let (s, _, _) = scaled.to_scale_rotation_translation();
        assert!((s - Vec3::new(1.0, 2.0, 1.0)).length() < 1e-3, "{s}");
        // Never collapses to zero or negative.
        let tiny = GizmoDrag {
            mode: GizmoMode::Scale,
            axis: Axis::X,
            start_world: Mat4::IDENTITY,
            length: 1.0,
        }
        .apply(&p, egui::vec2(-10_000.0, 0.0));
        assert!(tiny.to_scale_rotation_translation().0.x >= 0.0099);
    }
}
