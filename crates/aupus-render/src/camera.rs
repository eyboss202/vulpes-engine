//! Cameras: the orbit camera of previews and scene views, and the fly
//! camera of the player. Renderers accept either through [`Camera`].

use glam::{Mat4, Vec3};

/// What a renderer needs from a camera.
pub trait Camera {
    /// Combined view-projection matrix (wgpu clip space, depth 0..1) for an
    /// aspect ratio (width / height).
    fn view_proj(&self, aspect: f32) -> Mat4;
    /// Camera position in world space.
    fn eye(&self) -> Vec3;
}

impl Camera for OrbitCamera {
    fn view_proj(&self, aspect: f32) -> Mat4 {
        OrbitCamera::view_proj(self, aspect)
    }
    fn eye(&self) -> Vec3 {
        OrbitCamera::eye(self)
    }
}

/// A first-person camera: a position and a viewing direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyCamera {
    /// Position in world space.
    pub position: Vec3,
    /// Heading in radians (0 looks along -Z; positive turns left).
    pub yaw: f32,
    /// Elevation in radians (positive looks up), clamped below ±90°.
    pub pitch: f32,
    /// Vertical field of view in radians.
    pub fov_y: f32,
    /// Near clip distance.
    pub near: f32,
    /// Far clip distance.
    pub far: f32,
}

impl FlyCamera {
    /// A camera placed like the entity transform `world` (looking along its
    /// -Z axis) with the given vertical field of view.
    pub fn from_matrix(world: Mat4, fov_y: f32) -> Self {
        let position = world.transform_point3(Vec3::ZERO);
        let f = world
            .transform_vector3(Vec3::NEG_Z)
            .normalize_or(Vec3::NEG_Z);
        FlyCamera {
            position,
            yaw: (-f.x).atan2(-f.z),
            pitch: f.y.clamp(-1.0, 1.0).asin(),
            fov_y,
            near: 0.05,
            far: 2000.0,
        }
    }

    /// A camera at the orbit camera's eye, looking at its target.
    pub fn from_orbit(c: &OrbitCamera) -> Self {
        let eye = c.eye();
        let f = (c.target - eye).normalize_or(Vec3::NEG_Z);
        FlyCamera {
            position: eye,
            yaw: (-f.x).atan2(-f.z),
            pitch: f.y.clamp(-1.0, 1.0).asin(),
            fov_y: c.fov_y,
            near: (c.distance * 0.01).max(1e-3),
            far: c.max_distance.max(c.distance) * 4.0,
        }
    }

    /// Unit viewing direction.
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(-sy * cp, sp, -cy * cp)
    }

    /// Turns by a mouse movement of (`dx`, `dy`) pixels.
    pub fn look(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.004;
        self.pitch = (self.pitch - dy * 0.004).clamp(-1.5, 1.5);
    }

    /// Moves relative to the view: forward, right and world-up amounts.
    pub fn travel(&mut self, forward: f32, right: f32, up: f32) {
        let f = self.forward();
        let r = f.cross(Vec3::Y).normalize_or(Vec3::X);
        self.position += f * forward + r * right + Vec3::Y * up;
    }
}

impl Camera for FlyCamera {
    fn view_proj(&self, aspect: f32) -> Mat4 {
        use glam::camera::rh::{proj::directx, view};
        let view = view::look_at_mat4(self.position, self.position + self.forward(), Vec3::Y);
        let proj = directx::perspective(self.fov_y, aspect.max(0.01), self.near, self.far);
        proj * view
    }
    fn eye(&self) -> Vec3 {
        self.position
    }
}

/// A camera orbiting a target point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    /// Point looked at.
    pub target: Vec3,
    /// Horizontal angle (radians).
    pub yaw: f32,
    /// Vertical angle (radians), clamped to avoid flipping over the poles.
    pub pitch: f32,
    /// Distance from the target.
    pub distance: f32,
    /// Vertical field of view (radians).
    pub fov_y: f32,
    /// Closest zoom.
    pub min_distance: f32,
    /// Farthest zoom.
    pub max_distance: f32,
}

impl Default for OrbitCamera {
    /// The material-preview camera (objects of about 1 m radius).
    fn default() -> Self {
        OrbitCamera {
            target: Vec3::ZERO,
            yaw: 0.6,
            pitch: 0.35,
            distance: 3.6,
            fov_y: 40f32.to_radians(),
            min_distance: 1.6,
            max_distance: 12.0,
        }
    }
}

impl OrbitCamera {
    /// Pitch limit (just under ±90°).
    pub const MAX_PITCH: f32 = 1.5;

    /// A camera looking at a sphere of `radius` around `center` so that it
    /// fills most of the view, with zoom limits suited to that size.
    pub fn framing(center: Vec3, radius: f32) -> OrbitCamera {
        let radius = if radius.is_finite() && radius > 1e-3 {
            radius
        } else {
            1.0
        };
        let base = OrbitCamera::default();
        let distance = radius / (base.fov_y * 0.5).sin() * 1.15;
        OrbitCamera {
            target: if center.is_finite() {
                center
            } else {
                Vec3::ZERO
            },
            distance,
            min_distance: radius * 0.05,
            max_distance: distance * 20.0,
            ..base
        }
    }

    /// Camera position in world space.
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * sy, sp, cp * cy) * self.distance
    }

    /// Combined view-projection matrix (wgpu clip space, depth 0..1).
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        use glam::camera::rh::{proj::directx, view};
        let view = view::look_at_mat4(self.eye(), self.target, Vec3::Y);
        // Near/far follow the zoom range so both previews and large scenes
        // keep depth precision.
        let near = (self.distance * 0.01).max(1e-3);
        let far = self.max_distance.max(self.distance) * 4.0;
        // WebGPU clip space: depth 0..1, Y up (glam's "directx" convention).
        let proj = directx::perspective(self.fov_y, aspect.max(0.01), near, far);
        proj * view
    }

    /// Rotates by a drag of (`dx`, `dy`) logical pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-Self::MAX_PITCH, Self::MAX_PITCH);
    }

    /// Zooms by a scroll amount (positive = closer).
    pub fn zoom(&mut self, scroll: f32) {
        self.distance =
            (self.distance * (-scroll * 0.002).exp()).clamp(self.min_distance, self.max_distance);
    }

    /// Moves the target in the view plane by a drag of (`dx`, `dy`) logical
    /// pixels in a view `height` pixels tall, so the scene follows the
    /// pointer.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let forward = (self.target - self.eye()).normalize_or(Vec3::NEG_Z);
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(forward);
        let world_per_px = 2.0 * self.distance * (self.fov_y * 0.5).tan() / height.max(1.0);
        self.target += (-right * dx + up * dy) * world_per_px;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eye_is_at_distance() {
        let c = OrbitCamera::default();
        assert!((c.eye().distance(c.target) - c.distance).abs() < 1e-4);
    }

    #[test]
    fn pitch_and_distance_are_clamped() {
        let mut c = OrbitCamera::default();
        c.orbit(0.0, 1e6);
        assert_eq!(c.pitch, OrbitCamera::MAX_PITCH);
        c.zoom(1e6);
        assert_eq!(c.distance, c.min_distance);
        c.zoom(-1e6);
        assert_eq!(c.distance, c.max_distance);
    }

    #[test]
    fn target_projects_to_center() {
        let c = OrbitCamera::default();
        let p = c.view_proj(1.5).project_point3(c.target);
        assert!(p.x.abs() < 1e-4 && p.y.abs() < 1e-4);
        assert!((0.0..1.0).contains(&p.z));
    }

    #[test]
    fn framing_shows_the_whole_sphere() {
        let c = OrbitCamera::framing(Vec3::new(100.0, 0.0, 0.0), 50.0);
        let vp = c.view_proj(1.0);
        for dir in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y] {
            let p = vp.project_point3(c.target + dir * 50.0);
            assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0, "{dir}: {p}");
            assert!((0.0..1.0).contains(&p.z));
        }
    }

    #[test]
    fn pan_moves_the_target_with_the_pointer() {
        let mut c = OrbitCamera::default();
        let vp = c.view_proj(1.0);
        let before = c.target;
        c.pan(100.0, 0.0, 500.0);
        // Dragging right moves the target left in the view.
        let p = vp.project_point3(c.target);
        assert!(p.x < 0.0, "{p}");
        assert!((c.target - before).length() > 0.0);
    }

    #[test]
    fn fly_camera_matches_the_entity_it_starts_from() {
        // An entity at +Z looking along its -Z axis sees the origin centred.
        let world = Mat4::from_translation(Vec3::new(0.0, 0.0, 5.0));
        let c = FlyCamera::from_matrix(world, 50f32.to_radians());
        assert!((c.forward() - Vec3::NEG_Z).length() < 1e-5);
        let p = Camera::view_proj(&c, 1.0).project_point3(Vec3::ZERO);
        assert!(p.x.abs() < 1e-4 && p.y.abs() < 1e-4 && (0.0..1.0).contains(&p.z));

        // Turned 90° to the left it looks along -X.
        let turned = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let c = FlyCamera::from_matrix(turned, 1.0);
        assert!(
            (c.forward() - Vec3::NEG_X).length() < 1e-5,
            "{}",
            c.forward()
        );

        let mut c = FlyCamera::from_orbit(&OrbitCamera::default());
        let target = OrbitCamera::default().target;
        let p = Camera::view_proj(&c, 1.0).project_point3(target);
        assert!(p.x.abs() < 1e-3 && p.y.abs() < 1e-3);
        let before = c.position;
        c.travel(1.0, 0.0, 0.0);
        assert!((c.position - before - c.forward()).length() < 1e-5);
        c.look(0.0, 1e6);
        assert_eq!(c.pitch, -1.5);
    }
}
