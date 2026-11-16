//! Rigid-body physics for Vulpes scenes (ADR 0016), using Rapier.
//!
//! [`Simulation::new`] builds a physics world from a [`Scene`]'s rigid body
//! and collider components; [`Simulation::advance`] steps it at a fixed
//! rate and writes the new poses of dynamic bodies back into a scene (the
//! player's running copy, never the saved file).

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use rapier3d::prelude as r;
use vulpes_core::{BodyKind, EntityId, Scene, WorldShape};

/// Simulation rate in steps per second.
pub const STEPS_PER_SECOND: f32 = 60.0;
/// At most this many steps run per [`Simulation::advance`] call; a slower
/// frame rate slows the simulation down instead of piling up work.
pub const MAX_STEPS_PER_ADVANCE: u32 = 4;

/// Smallest collider half-extent (metres), so that flat shapes still
/// collide.
const MIN_HALF_EXTENT: f32 = 0.0005;

fn v(x: Vec3) -> r::Vector {
    r::Vector::new(x.x, x.y, x.z)
}
fn q(x: Quat) -> r::Rotation {
    r::Rotation::from_xyzw(x.x, x.y, x.z, x.w)
}
fn pose(t: Vec3, rot: Quat) -> r::Pose {
    r::Pose::from_parts(v(t), q(rot))
}
fn unpose(p: &r::Pose) -> (Vec3, Quat) {
    let t = p.translation;
    let rot = p.rotation;
    (
        Vec3::new(t.x, t.y, t.z),
        Quat::from_xyzw(rot.x, rot.y, rot.z, rot.w).normalize(),
    )
}

struct Body {
    entity: EntityId,
    handle: r::RigidBodyHandle,
    kind: BodyKind,
    /// World scale of the body entity (physics moves only position and
    /// rotation).
    scale: Vec3,
    /// Number of ancestors, so parents are written back first.
    depth: usize,
}

/// A running physics simulation of one scene.
pub struct Simulation {
    world: r::PhysicsWorld,
    bodies: Vec<Body>,
    colliders: usize,
    accumulator: f32,
    steps: u64,
}

impl std::fmt::Debug for Simulation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Simulation")
            .field("bodies", &self.bodies.len())
            .field("colliders", &self.colliders)
            .field("steps", &self.steps)
            .finish()
    }
}

impl Simulation {
    /// Builds the physics world for `scene`, from the entities' current
    /// world transforms.
    pub fn new(scene: &Scene) -> Simulation {
        let mut world = r::PhysicsWorld::new();
        world.integration_parameters.dt = 1.0 / STEPS_PER_SECOND;
        let worlds = scene.world_transforms();
        let parents = scene.effective_parents();
        let owners = scene.collider_owners();
        let depth = |mut id: EntityId| {
            let mut d = 0;
            while let Some(Some(p)) = parents.get(&id) {
                d += 1;
                id = *p;
                if d > scene.entities.len() {
                    break;
                }
            }
            d
        };

        let mut bodies = Vec::new();
        let mut handles: HashMap<EntityId, (r::RigidBodyHandle, Vec3, Quat)> = HashMap::new();
        for e in &scene.entities {
            let Some(body) = &e.rigid_body else { continue };
            let (scale, rot, t) = decompose(worlds.get(&e.id).copied().unwrap_or_default());
            let builder = match body.kind {
                BodyKind::Dynamic => r::RigidBodyBuilder::dynamic(),
                BodyKind::Static => r::RigidBodyBuilder::fixed(),
                BodyKind::Kinematic => r::RigidBodyBuilder::kinematic_position_based(),
            };
            let colliders = owners.values().filter(|o| **o == Some(e.id)).count();
            let builder = if body.kind == BodyKind::Dynamic && colliders == 0 {
                builder.additional_mass(body.mass.max(0.001))
            } else {
                builder
            };
            let handle = world.insert_body(builder.pose(pose(t, rot)));
            handles.insert(e.id, (handle, t, rot));
            bodies.push(Body {
                entity: e.id,
                handle,
                kind: body.kind,
                scale,
                depth: depth(e.id),
            });
        }
        bodies.sort_by_key(|b| b.depth);

        let mut count = 0;
        for e in &scene.entities {
            let Some(c) = &e.collider else { continue };
            let w = c.in_world(worlds.get(&e.id).copied().unwrap_or_default());
            let (center, rot) = (w.center, w.rotation);
            let shape = match w.shape {
                WorldShape::Box { half_extents } => {
                    let h = half_extents.max(Vec3::splat(MIN_HALF_EXTENT));
                    r::ColliderBuilder::cuboid(h.x, h.y, h.z)
                }
                WorldShape::Sphere { radius } => {
                    r::ColliderBuilder::ball(radius.max(MIN_HALF_EXTENT))
                }
                WorldShape::Capsule {
                    half_height,
                    radius,
                } => r::ColliderBuilder::capsule_y(half_height, radius.max(MIN_HALF_EXTENT)),
            };
            let mut builder = shape.friction(c.friction).restitution(c.restitution);
            let owner = owners.get(&e.id).copied().flatten();
            match owner.and_then(|o| handles.get(&o).map(|h| (o, *h))) {
                Some((o, (handle, bt, brot))) => {
                    let mass = scene
                        .entity(o)
                        .and_then(|b| b.rigid_body.as_ref())
                        .map_or(1.0, |b| b.mass.max(0.001));
                    let n = owners.values().filter(|x| **x == Some(o)).count().max(1);
                    let inv = brot.inverse();
                    builder = builder
                        .position(pose(inv * (center - bt), inv * rot))
                        .mass(mass / n as f32);
                    let (bodies_set, colliders) = (&mut world.bodies, &mut world.colliders);
                    colliders.insert_with_parent(builder, handle, bodies_set);
                }
                None => {
                    world.insert_collider(builder.position(pose(center, rot)), None);
                }
            }
            count += 1;
        }
        Simulation {
            world,
            bodies,
            colliders: count,
            accumulator: 0.0,
            steps: 0,
        }
    }

    /// Number of rigid bodies.
    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }

    /// Number of colliders.
    pub fn collider_count(&self) -> usize {
        self.colliders
    }

    /// Steps run so far.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Simulated time so far, in seconds.
    pub fn time(&self) -> f32 {
        self.steps as f32 / STEPS_PER_SECOND
    }

    /// Runs one fixed step.
    pub fn step(&mut self) {
        self.world.step();
        self.steps += 1;
    }

    /// Advances by `dt` seconds of real time in fixed steps (at most
    /// [`MAX_STEPS_PER_ADVANCE`]) and writes the new poses into `scene`.
    /// Returns the number of steps run.
    pub fn advance(&mut self, dt: f32, scene: &mut Scene) -> u32 {
        let step = 1.0 / STEPS_PER_SECOND;
        self.accumulator =
            (self.accumulator + dt.max(0.0)).min(step * MAX_STEPS_PER_ADVANCE as f32);
        let mut n = 0;
        while self.accumulator >= step {
            self.accumulator -= step;
            self.step();
            n += 1;
        }
        if n > 0 {
            self.write_back(scene);
        }
        n
    }

    /// Writes the poses of dynamic bodies into `scene` (keeping each
    /// entity's scale and parent).
    pub fn write_back(&self, scene: &mut Scene) {
        let parents = scene.effective_parents();
        for b in &self.bodies {
            if b.kind != BodyKind::Dynamic {
                continue;
            }
            let Some(rb) = self.world.bodies.get(b.handle) else {
                continue;
            };
            let (t, rot) = unpose(rb.position());
            let world = Mat4::from_scale_rotation_translation(b.scale, rot, t);
            let parent_world = parents
                .get(&b.entity)
                .copied()
                .flatten()
                .map_or(Mat4::IDENTITY, |p| world_of(scene, &parents, p));
            if let Some(e) = scene.entity_mut(b.entity) {
                e.set_local_matrix(parent_world.inverse() * world);
            }
        }
    }

    /// World position of the body on `entity`, if it has one.
    pub fn body_position(&self, entity: EntityId) -> Option<Vec3> {
        let b = self.bodies.iter().find(|b| b.entity == entity)?;
        let rb = self.world.bodies.get(b.handle)?;
        Some(unpose(rb.position()).0)
    }
}

fn decompose(m: Mat4) -> (Vec3, Quat, Vec3) {
    let (s, rot, t) = m.to_scale_rotation_translation();
    let rot = if rot.is_finite() && rot.length_squared() > 0.0 {
        rot.normalize()
    } else {
        Quat::IDENTITY
    };
    (s, rot, t)
}

/// World transform of one entity, walking its parents.
fn world_of(scene: &Scene, parents: &HashMap<EntityId, Option<EntityId>>, id: EntityId) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    let mut current = Some(id);
    let mut guard = 0;
    while let Some(c) = current {
        let Some(e) = scene.entity(c) else { break };
        m = e.local_matrix() * m;
        current = parents.get(&c).copied().flatten();
        guard += 1;
        if guard > scene.entities.len() {
            break;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_core::{Collider, ColliderShape, RigidBody};

    /// A scene with a 10 m static floor whose top is at y = 0.
    fn floor_scene() -> Scene {
        let mut s = Scene::new("Test");
        s.entities.clear();
        let floor = s.add_entity("Floor", None);
        let f = s.entity_mut(floor).unwrap();
        f.translation = [0.0, -0.5, 0.0];
        f.collider = Some(Collider {
            size: Some([10.0, 1.0, 10.0]),
            ..Collider::default()
        });
        s
    }

    fn run(sim: &mut Simulation, scene: &mut Scene, seconds: f32) {
        for _ in 0..(seconds * STEPS_PER_SECOND) as usize {
            sim.step();
        }
        sim.write_back(scene);
    }

    #[test]
    fn a_box_falls_and_rests_on_the_floor() {
        let mut s = floor_scene();
        let id = s.add_entity("Crate", None);
        let e = s.entity_mut(id).unwrap();
        e.translation = [0.0, 3.0, 0.0];
        e.scale = [2.0, 2.0, 2.0];
        e.rigid_body = Some(RigidBody::default());
        e.collider = Some(Collider::default());
        let mut sim = Simulation::new(&s);
        assert_eq!((sim.body_count(), sim.collider_count()), (1, 2));

        run(&mut sim, &mut s, 0.3);
        let y = s.entity(id).unwrap().translation[1];
        assert!(y < 3.0 && y > 1.0, "falling: {y}");
        run(&mut sim, &mut s, 3.0);
        let e = s.entity(id).unwrap();
        // A 1 m box scaled ×2 rests with its centre 1 m above the floor.
        assert!(
            (e.translation[1] - 1.0).abs() < 0.05,
            "resting: {:?}",
            e.translation
        );
        assert_eq!(e.scale, [2.0, 2.0, 2.0], "scale is kept");
    }

    #[test]
    fn child_colliders_move_with_their_body_and_static_bodies_stay() {
        let mut s = floor_scene();
        let body = s.add_entity("Cart", None);
        s.entity_mut(body).unwrap().translation = [0.0, 2.0, 0.0];
        s.entity_mut(body).unwrap().rigid_body = Some(RigidBody {
            mass: 5.0,
            ..RigidBody::default()
        });
        let wheel = s.add_entity("Wheel", Some(body));
        let w = s.entity_mut(wheel).unwrap();
        w.translation = [0.0, -0.5, 0.0];
        w.collider = Some(Collider {
            shape: ColliderShape::Sphere,
            radius: Some(0.25),
            ..Collider::default()
        });
        let post = s.add_entity("Post", None);
        let p = s.entity_mut(post).unwrap();
        p.translation = [3.0, 1.0, 0.0];
        p.rigid_body = Some(RigidBody {
            kind: BodyKind::Static,
            ..RigidBody::default()
        });
        p.collider = Some(Collider::default());

        let mut sim = Simulation::new(&s);
        run(&mut sim, &mut s, 3.0);
        // The wheel (radius 0.25, 0.5 below the cart) rests on the floor.
        let cart_y = s.entity(body).unwrap().translation[1];
        assert!((cart_y - 0.75).abs() < 0.05, "cart at {cart_y}");
        assert_eq!(
            s.entity(wheel).unwrap().translation,
            [0.0, -0.5, 0.0],
            "child local unchanged"
        );
        assert_eq!(s.entity(post).unwrap().translation, [3.0, 1.0, 0.0]);
        assert!((sim.body_position(body).unwrap().y - cart_y).abs() < 1e-4);
    }

    #[test]
    fn bouncy_spheres_bounce_and_bodies_under_parents_keep_local_space() {
        let mut s = floor_scene();
        let group = s.add_entity("Group", None);
        s.entity_mut(group).unwrap().translation = [5.0, 0.0, 0.0];
        let ball = s.add_entity("Ball", Some(group));
        let b = s.entity_mut(ball).unwrap();
        b.translation = [-5.0, 2.0, 0.0];
        b.rigid_body = Some(RigidBody::default());
        b.collider = Some(Collider {
            shape: ColliderShape::Sphere,
            radius: Some(0.5),
            restitution: 0.9,
            ..Collider::default()
        });
        let mut sim = Simulation::new(&s);
        let mut lowest = f32::MAX;
        let mut after_bounce = f32::MIN;
        for _ in 0..120 {
            sim.step();
            let y = sim.body_position(ball).unwrap().y;
            if y < lowest {
                lowest = y;
            } else {
                after_bounce = after_bounce.max(y);
            }
        }
        assert!(lowest > 0.4, "did not sink through the floor: {lowest}");
        // Bounciness is averaged with the floor's (0): 0.45 → a clear hop.
        assert!(after_bounce > 0.7, "bounced up again: {after_bounce}");
        sim.write_back(&mut s);
        let local = s.entity(ball).unwrap().translation;
        assert!(
            (local[0] + 5.0).abs() < 0.01,
            "local to the group: {local:?}"
        );
    }

    #[test]
    fn advance_uses_fixed_steps_and_caps_slow_frames() {
        let mut s = floor_scene();
        let mut sim = Simulation::new(&s);
        assert_eq!(sim.advance(0.5 / STEPS_PER_SECOND, &mut s), 0);
        assert_eq!(sim.advance(0.6 / STEPS_PER_SECOND, &mut s), 1);
        assert_eq!(sim.advance(10.0, &mut s), MAX_STEPS_PER_ADVANCE);
        assert_eq!(sim.steps(), 1 + u64::from(MAX_STEPS_PER_ADVANCE));
        assert!(sim.time() > 0.0);
    }
}
