//! Scene assets (ADR 0012): a flat list of entities with parent ids, a TRS
//! transform and optional components, stored as `*.scene.toml`.
//!
//! Edit operations live here so every tool (Editor, CLI) shares them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::asset::{AssetId, AssetKind, CURRENT_FORMAT_VERSION};
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::project::check_format_version;

/// Entity identifier (a UUID, unique within a scene).
pub type EntityId = AssetId;

fn scene_kind() -> AssetKind {
    AssetKind::Scene
}
fn zero3() -> [f32; 3] {
    [0.0; 3]
}
fn one3() -> [f32; 3] {
    [1.0; 3]
}
fn identity_quat() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}
fn default_intensity() -> f32 {
    3.0
}
fn default_fov() -> f32 {
    50.0
}

/// A viewpoint: the player starts at the first camera in the scene. It
/// looks along the entity's -Z axis with +Y up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    /// Vertical field of view in degrees.
    #[serde(default = "default_fov")]
    pub fov_y_degrees: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            fov_y_degrees: default_fov(),
        }
    }
}

fn default_sky() -> [f32; 3] {
    [0.32, 0.45, 0.70]
}
fn default_horizon() -> [f32; 3] {
    [0.70, 0.74, 0.78]
}
fn default_ground() -> [f32; 3] {
    [0.22, 0.20, 0.18]
}
fn default_ambient() -> f32 {
    0.6
}
/// Largest exposure, in EV, either way (2^16 is far beyond any useful
/// brightness change).
pub const MAX_EXPOSURE: f32 = 16.0;

/// The scene's surroundings: a sky gradient seen in the background and
/// lighting everything softly (ambient light and reflections).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// Colour straight up (linear RGB).
    #[serde(default = "default_sky")]
    pub sky_color: [f32; 3],
    /// Colour at the horizon.
    #[serde(default = "default_horizon")]
    pub horizon_color: [f32; 3],
    /// Colour straight down.
    #[serde(default = "default_ground")]
    pub ground_color: [f32; 3],
    /// How strongly the environment lights the scene.
    #[serde(default = "default_ambient")]
    pub intensity: f32,
    /// Exposure in EV (photographic stops): +1 doubles the brightness of
    /// the rendered image before tone mapping, -1 halves it. Written only
    /// when not 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exposure: f32,
}

impl Default for Environment {
    fn default() -> Self {
        Environment {
            sky_color: default_sky(),
            horizon_color: default_horizon(),
            ground_color: default_ground(),
            intensity: default_ambient(),
            exposure: 0.0,
        }
    }
}

/// Draws a mesh asset with a material asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshRenderer {
    /// Mesh asset id.
    pub mesh: AssetId,
    /// Material asset id (`None`: a default grey material).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<AssetId>,
}

/// Kinds of light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    /// Parallel light shining along the entity's -Z axis (like the sun).
    #[default]
    Directional,
    /// Light from the entity's origin in every direction.
    Point,
    /// A cone of light from the entity's origin along its -Z axis.
    Spot,
}

impl LightKind {
    /// All kinds, for pickers.
    pub const ALL: [LightKind; 3] = [LightKind::Directional, LightKind::Point, LightKind::Spot];

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            LightKind::Directional => "Directional",
            LightKind::Point => "Point",
            LightKind::Spot => "Spot",
        }
    }
}

/// Default reach of point and spot lights, in metres.
pub const DEFAULT_LIGHT_RANGE: f32 = 10.0;
/// Default spot cone (inner, outer) half-angles in degrees.
pub const DEFAULT_SPOT_CONE: (f32, f32) = (20.0, 30.0);

/// A light component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// Light type.
    #[serde(rename = "type", default)]
    pub kind: LightKind,
    /// Linear RGB color.
    #[serde(default = "one3")]
    pub color: [f32; 3],
    /// Intensity multiplier (point and spot lights fall off with the
    /// square of the distance).
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    /// Point/spot: distance at which the light reaches zero, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<f32>,
    /// Spot: half-angle of the fully lit inner cone, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_cone_degrees: Option<f32>,
    /// Spot: half-angle where the light reaches zero, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outer_cone_degrees: Option<f32>,
}

impl Light {
    /// A point light with a range.
    pub fn point() -> Self {
        Light {
            kind: LightKind::Point,
            intensity: 10.0,
            range: Some(DEFAULT_LIGHT_RANGE),
            ..Light::default()
        }
    }

    /// A spot light with a range and a cone.
    pub fn spot() -> Self {
        Light {
            kind: LightKind::Spot,
            intensity: 20.0,
            range: Some(DEFAULT_LIGHT_RANGE),
            inner_cone_degrees: Some(DEFAULT_SPOT_CONE.0),
            outer_cone_degrees: Some(DEFAULT_SPOT_CONE.1),
            ..Light::default()
        }
    }

    /// Reach in metres (point/spot).
    pub fn range(&self) -> f32 {
        self.range.unwrap_or(DEFAULT_LIGHT_RANGE)
    }

    /// (inner, outer) cone half-angles in degrees (spot).
    pub fn cone_degrees(&self) -> (f32, f32) {
        (
            self.inner_cone_degrees.unwrap_or(DEFAULT_SPOT_CONE.0),
            self.outer_cone_degrees.unwrap_or(DEFAULT_SPOT_CONE.1),
        )
    }

    /// Changes the kind, filling in or dropping the fields that kind uses.
    pub fn set_kind(&mut self, kind: LightKind) {
        self.kind = kind;
        match kind {
            LightKind::Directional => {
                self.range = None;
                self.inner_cone_degrees = None;
                self.outer_cone_degrees = None;
            }
            LightKind::Point => {
                self.range.get_or_insert(DEFAULT_LIGHT_RANGE);
                self.inner_cone_degrees = None;
                self.outer_cone_degrees = None;
            }
            LightKind::Spot => {
                self.range.get_or_insert(DEFAULT_LIGHT_RANGE);
                self.inner_cone_degrees.get_or_insert(DEFAULT_SPOT_CONE.0);
                self.outer_cone_degrees.get_or_insert(DEFAULT_SPOT_CONE.1);
            }
        }
    }
}

impl Default for Light {
    fn default() -> Self {
        Light {
            kind: LightKind::Directional,
            color: one3(),
            intensity: default_intensity(),
            range: None,
            inner_cone_degrees: None,
            outer_cone_degrees: None,
        }
    }
}

/// How a rigid body moves (ADR 0016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind {
    /// Moved by gravity, collisions and forces.
    #[default]
    Dynamic,
    /// Never moves (walls, floors); same as a collider without a body.
    Static,
    /// Moved only by game logic or animation; pushes dynamic bodies.
    Kinematic,
}

impl BodyKind {
    /// Every kind, for menus.
    pub const ALL: [BodyKind; 3] = [BodyKind::Dynamic, BodyKind::Static, BodyKind::Kinematic];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            BodyKind::Dynamic => "Dynamic",
            BodyKind::Static => "Static",
            BodyKind::Kinematic => "Kinematic",
        }
    }
}

fn default_mass() -> f32 {
    1.0
}
fn is_default_mass(m: &f32) -> bool {
    *m == default_mass()
}

/// Rigid body component: the entity (with its children) is moved by the
/// physics simulation in Vulpes Player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigidBody {
    /// How the body moves.
    #[serde(rename = "type", default)]
    pub kind: BodyKind,
    /// Mass in kilograms (dynamic bodies), spread over its colliders.
    #[serde(default = "default_mass", skip_serializing_if = "is_default_mass")]
    pub mass: f32,
}

impl Default for RigidBody {
    fn default() -> Self {
        RigidBody {
            kind: BodyKind::Dynamic,
            mass: default_mass(),
        }
    }
}

/// Shape of a collider, in the entity's local space (scaled with it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColliderShape {
    /// A box of `size`.
    #[default]
    Box,
    /// A sphere of `radius`.
    Sphere,
    /// A capsule along local Y: `height` between the centres of its end
    /// spheres of `radius`.
    Capsule,
}

impl ColliderShape {
    /// Every shape, for menus.
    pub const ALL: [ColliderShape; 3] = [
        ColliderShape::Box,
        ColliderShape::Sphere,
        ColliderShape::Capsule,
    ];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            ColliderShape::Box => "Box",
            ColliderShape::Sphere => "Sphere",
            ColliderShape::Capsule => "Capsule",
        }
    }
}

fn default_friction() -> f32 {
    0.5
}
fn is_default_friction(f: &f32) -> bool {
    *f == default_friction()
}
fn is_zero(f: &f32) -> bool {
    *f == 0.0
}
fn is_zero3(v: &[f32; 3]) -> bool {
    *v == [0.0; 3]
}

/// Collider component: the solid shape used by physics. It belongs to the
/// nearest rigid body on the entity or its ancestors; without one it is
/// static.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collider {
    /// Shape.
    #[serde(default)]
    pub shape: ColliderShape,
    /// Box size (full extents), local units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 3]>,
    /// Sphere or capsule radius, local units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// Capsule height between its end-sphere centres, local units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// Centre of the shape relative to the entity, local units.
    #[serde(default = "zero3", skip_serializing_if = "is_zero3")]
    pub center: [f32; 3],
    /// Friction coefficient (0 = ice).
    #[serde(
        default = "default_friction",
        skip_serializing_if = "is_default_friction"
    )]
    pub friction: f32,
    /// Bounciness (0 = none, 1 = keeps all speed).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub restitution: f32,
}

impl Default for Collider {
    /// A 1 m box.
    fn default() -> Self {
        Collider {
            shape: ColliderShape::Box,
            size: None,
            radius: None,
            height: None,
            center: zero3(),
            friction: default_friction(),
            restitution: 0.0,
        }
    }
}

impl Collider {
    /// Box size (default 1 m cube).
    pub fn size(&self) -> [f32; 3] {
        self.size.unwrap_or([1.0; 3])
    }

    /// Sphere/capsule radius (default 0.5 m).
    pub fn radius(&self) -> f32 {
        self.radius.unwrap_or(0.5)
    }

    /// Capsule height (default 1 m).
    pub fn height(&self) -> f32 {
        self.height.unwrap_or(1.0)
    }

    /// A collider of `shape` that encloses the local box `min..max`
    /// (e.g. a mesh's bounds).
    pub fn fitted(shape: ColliderShape, min: [f32; 3], max: [f32; 3]) -> Collider {
        let (min, max) = (Vec3::from(min), Vec3::from(max));
        let size = (max - min).max(Vec3::splat(0.001));
        let mut c = Collider {
            shape,
            center: ((min + max) * 0.5).to_array(),
            ..Collider::default()
        };
        match shape {
            ColliderShape::Box => c.size = Some(size.to_array()),
            ColliderShape::Sphere => c.radius = Some(size.max_element() * 0.5),
            ColliderShape::Capsule => {
                let radius = size.x.max(size.z) * 0.5;
                c.radius = Some(radius);
                c.height = Some((size.y - 2.0 * radius).max(0.0));
            }
        }
        c
    }

    /// Changes the shape, keeping a similar extent.
    pub fn set_shape(&mut self, shape: ColliderShape) {
        if shape == self.shape {
            return;
        }
        let (min, max) = self.local_bounds();
        let (friction, restitution) = (self.friction, self.restitution);
        *self = Collider::fitted(shape, min, max);
        self.friction = friction;
        self.restitution = restitution;
    }

    /// The collider placed in the world by its entity's world transform
    /// `world`, with the scale folded into the shape's dimensions (the
    /// way physics uses it): a sphere grows with the largest scale axis, a
    /// capsule's radius with the larger of X and Z.
    pub fn in_world(&self, world: Mat4) -> WorldCollider {
        let (scale, rotation, translation) = world.to_scale_rotation_translation();
        let rotation = if rotation.is_finite() && rotation.length_squared() > 0.0 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        let s = scale.abs();
        let shape = match self.shape {
            ColliderShape::Box => WorldShape::Box {
                half_extents: Vec3::from(self.size()).abs() * s * 0.5,
            },
            ColliderShape::Sphere => WorldShape::Sphere {
                radius: self.radius().abs() * s.max_element(),
            },
            ColliderShape::Capsule => WorldShape::Capsule {
                half_height: self.height().abs() * s.y * 0.5,
                radius: self.radius().abs() * s.x.max(s.z),
            },
        };
        WorldCollider {
            center: translation + rotation * (Vec3::from(self.center) * scale),
            rotation,
            shape,
        }
    }

    /// The shape's local bounding box.
    pub fn local_bounds(&self) -> ([f32; 3], [f32; 3]) {
        let half = match self.shape {
            ColliderShape::Box => Vec3::from(self.size()) * 0.5,
            ColliderShape::Sphere => Vec3::splat(self.radius()),
            ColliderShape::Capsule => {
                let r = self.radius();
                Vec3::new(r, r + self.height() * 0.5, r)
            }
        };
        let c = Vec3::from(self.center);
        ((c - half).to_array(), (c + half).to_array())
    }
}

/// A collider's shape in world units (see [`Collider::in_world`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldShape {
    /// Box with these half extents.
    Box {
        /// Half the size along each local axis.
        half_extents: Vec3,
    },
    /// Sphere.
    Sphere {
        /// Radius.
        radius: f32,
    },
    /// Capsule along the local Y axis.
    Capsule {
        /// Half the distance between the end-sphere centres.
        half_height: f32,
        /// Radius.
        radius: f32,
    },
}

/// A collider in world space: where its centre is, how it is turned, and
/// its scaled shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldCollider {
    /// World position of the shape's centre.
    pub center: Vec3,
    /// World rotation.
    pub rotation: Quat,
    /// Shape in world units.
    pub shape: WorldShape,
}

/// An object in a scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    /// Stable id.
    pub id: EntityId,
    /// Display name.
    pub name: String,
    /// Parent entity (`None`: a root entity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<EntityId>,
    /// Position relative to the parent, in metres.
    #[serde(default = "zero3")]
    pub translation: [f32; 3],
    /// Rotation relative to the parent (unit quaternion x, y, z, w).
    #[serde(default = "identity_quat")]
    pub rotation: [f32; 4],
    /// Scale relative to the parent.
    #[serde(default = "one3")]
    pub scale: [f32; 3],
    /// Mesh renderer component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_renderer: Option<MeshRenderer>,
    /// Light component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Light>,
    /// Camera component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    /// Rigid body component (ADR 0016).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body: Option<RigidBody>,
    /// Collider component (ADR 0016).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<Collider>,
}

impl Entity {
    /// A new entity at the origin.
    pub fn new(name: impl Into<String>) -> Self {
        Entity {
            id: EntityId::new(),
            name: name.into(),
            parent: None,
            translation: zero3(),
            rotation: identity_quat(),
            scale: one3(),
            mesh_renderer: None,
            light: None,
            camera: None,
            rigid_body: None,
            collider: None,
        }
    }

    /// The local transform as a matrix (rotation is normalized; an invalid
    /// rotation counts as identity).
    pub fn local_matrix(&self) -> Mat4 {
        let q = Quat::from_array(self.rotation);
        let q = if q.length_squared() > 1e-12 && q.is_finite() {
            q.normalize()
        } else {
            Quat::IDENTITY
        };
        Mat4::from_scale_rotation_translation(
            Vec3::from(self.scale),
            q,
            Vec3::from(self.translation),
        )
    }

    /// Sets the local transform from a matrix.
    pub fn set_local_matrix(&mut self, m: Mat4) {
        let (s, r, t) = m.to_scale_rotation_translation();
        self.scale = s.to_array();
        self.rotation = r.normalize().to_array();
        self.translation = t.to_array();
    }
}

/// A scene asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// Asset format version.
    pub format_version: u32,
    /// Stable asset id.
    pub id: AssetId,
    /// Asset kind; always `scene`.
    #[serde(default = "scene_kind")]
    pub kind: AssetKind,
    /// Display name.
    pub name: String,
    /// Sky and ambient lighting (`None`: the editor's neutral lighting and
    /// background).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<Environment>,
    /// Entities; hierarchy via `parent`, list order is sibling order.
    #[serde(default)]
    pub entities: Vec<Entity>,
}

impl Scene {
    /// A new scene with a fresh id containing a sun light.
    pub fn new(name: impl Into<String>) -> Self {
        let mut sun = Entity::new("Sun");
        // Pointing down and forward, from the upper left.
        let rot = Quat::from_euler(glam::EulerRot::YXZ, -0.6, -0.9, 0.0);
        sun.rotation = rot.to_array();
        sun.translation = [0.0, 4.0, 0.0];
        sun.light = Some(Light::default());
        Scene {
            format_version: CURRENT_FORMAT_VERSION,
            id: AssetId::new(),
            kind: AssetKind::Scene,
            name: name.into(),
            environment: Some(Environment::default()),
            entities: vec![sun],
        }
    }

    /// Parses a scene from TOML text. `path` is used for messages.
    pub fn from_toml(path: &Path, text: &str) -> Result<Scene> {
        check_format_version(path, text)?;
        let scene: Scene = toml::from_str(text).map_err(|e| CoreError::Parse {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if scene.kind != AssetKind::Scene {
            return Err(CoreError::WrongAssetKind {
                path: path.to_path_buf(),
                expected: "scene",
                found: scene.kind.to_string(),
            });
        }
        Ok(scene)
    }

    /// Serializes to TOML.
    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| CoreError::Serialize {
            what: "scene",
            message: e.to_string(),
        })
    }

    /// Loads a scene file.
    pub fn load(path: &Path) -> Result<Scene> {
        let text = fs::read_to_string(path).map_err(|e| CoreError::io("read", path, e))?;
        Scene::from_toml(path, &text)
    }

    /// Saves atomically.
    pub fn save(&self, path: &Path) -> Result<()> {
        atomic_write(path, self.to_toml()?.as_bytes())?;
        tracing::info!(path = %path.display(), id = %self.id, "saved scene");
        Ok(())
    }

    /// The entity with `id`.
    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    /// Mutable access to the entity with `id`.
    pub fn entity_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id)
    }

    /// The effective parent of each entity: `None` for roots and for
    /// entities whose parent is missing or part of a cycle.
    pub fn effective_parents(&self) -> HashMap<EntityId, Option<EntityId>> {
        let ids: HashSet<EntityId> = self.entities.iter().map(|e| e.id).collect();
        let declared: HashMap<EntityId, Option<EntityId>> = self
            .entities
            .iter()
            .map(|e| (e.id, e.parent.filter(|p| ids.contains(p))))
            .collect();
        let mut out = HashMap::new();
        for e in &self.entities {
            // Walk up; if we come back to `e` (or exceed the entity count),
            // the chain is cyclic and `e` is treated as a root.
            let mut seen = 0;
            let mut cur = declared.get(&e.id).copied().flatten();
            let mut cyclic = false;
            while let Some(p) = cur {
                if p == e.id || seen > self.entities.len() {
                    cyclic = true;
                    break;
                }
                seen += 1;
                cur = declared.get(&p).copied().flatten();
            }
            out.insert(e.id, if cyclic { None } else { declared[&e.id] });
        }
        out
    }

    /// Children of `parent` (`None`: root entities), in list order.
    pub fn children(&self, parent: Option<EntityId>) -> Vec<&Entity> {
        let parents = self.effective_parents();
        self.entities
            .iter()
            .filter(|e| parents.get(&e.id).copied().flatten() == parent)
            .collect()
    }

    /// World transform of every entity.
    pub fn world_transforms(&self) -> HashMap<EntityId, Mat4> {
        let parents = self.effective_parents();
        let local: HashMap<EntityId, Mat4> = self
            .entities
            .iter()
            .map(|e| (e.id, e.local_matrix()))
            .collect();
        let mut world: HashMap<EntityId, Mat4> = HashMap::new();
        fn resolve(
            id: EntityId,
            parents: &HashMap<EntityId, Option<EntityId>>,
            local: &HashMap<EntityId, Mat4>,
            world: &mut HashMap<EntityId, Mat4>,
        ) -> Mat4 {
            if let Some(m) = world.get(&id) {
                return *m;
            }
            let m = match parents.get(&id).copied().flatten() {
                Some(p) => resolve(p, parents, local, world) * local[&id],
                None => local[&id],
            };
            world.insert(id, m);
            m
        }
        for e in &self.entities {
            resolve(e.id, &parents, &local, &mut world);
        }
        world
    }

    /// For every entity with a collider: the entity whose rigid body it
    /// belongs to (itself or its nearest ancestor with a rigid body), or
    /// `None` for a static collider.
    pub fn collider_owners(&self) -> HashMap<EntityId, Option<EntityId>> {
        let parents = self.effective_parents();
        self.entities
            .iter()
            .filter(|e| e.collider.is_some())
            .map(|e| {
                let mut current = Some(e.id);
                while let Some(c) = current {
                    if self.entity(c).is_some_and(|x| x.rigid_body.is_some()) {
                        return (e.id, Some(c));
                    }
                    current = parents.get(&c).copied().flatten();
                }
                (e.id, None)
            })
            .collect()
    }

    /// The first camera entity (in list order): its id, world transform
    /// and component.
    pub fn first_camera(&self) -> Option<(EntityId, Mat4, &Camera)> {
        let world = self.world_transforms();
        self.entities.iter().find_map(|e| {
            let c = e.camera.as_ref()?;
            Some((e.id, *world.get(&e.id)?, c))
        })
    }

    /// Whether `id` is `ancestor` or one of its descendants.
    pub fn is_in_subtree(&self, id: EntityId, ancestor: EntityId) -> bool {
        let parents = self.effective_parents();
        let mut cur = Some(id);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = parents.get(&c).copied().flatten();
        }
        false
    }

    /// `id` and all its descendants, in list order.
    pub fn subtree(&self, id: EntityId) -> Vec<EntityId> {
        self.entities
            .iter()
            .filter(|e| self.is_in_subtree(e.id, id))
            .map(|e| e.id)
            .collect()
    }

    /// Adds a new entity under `parent` (appended after its last
    /// descendant) and returns its id.
    pub fn add_entity(&mut self, name: impl Into<String>, parent: Option<EntityId>) -> EntityId {
        let mut e = Entity::new(name);
        e.parent = parent.filter(|p| self.entity(*p).is_some());
        let id = e.id;
        let at = match e.parent {
            Some(p) => self.insert_position_after_subtree(p),
            None => self.entities.len(),
        };
        self.entities.insert(at, e);
        id
    }

    fn insert_position_after_subtree(&self, id: EntityId) -> usize {
        self.entities
            .iter()
            .rposition(|e| self.is_in_subtree(e.id, id))
            .map(|i| i + 1)
            .unwrap_or(self.entities.len())
    }

    /// Removes `id` and its descendants. Returns how many were removed.
    pub fn remove_entity(&mut self, id: EntityId) -> usize {
        let doomed: HashSet<EntityId> = self.subtree(id).into_iter().collect();
        let before = self.entities.len();
        self.entities.retain(|e| !doomed.contains(&e.id));
        before - self.entities.len()
    }

    /// Moves `id` under `new_parent` (`None`: make it a root), keeping its
    /// world transform. Fails if that would create a cycle.
    pub fn reparent(
        &mut self,
        id: EntityId,
        new_parent: Option<EntityId>,
    ) -> std::result::Result<(), String> {
        if self.entity(id).is_none() {
            return Err("the entity does not exist".to_string());
        }
        if let Some(p) = new_parent {
            if self.entity(p).is_none() {
                return Err("the new parent does not exist".to_string());
            }
            if self.is_in_subtree(p, id) {
                return Err("an entity cannot be moved under itself or its children".to_string());
            }
        }
        let world = self.world_transforms();
        let target = world[&id];
        let parent_world = new_parent.map(|p| world[&p]).unwrap_or(Mat4::IDENTITY);
        let local = parent_world.inverse() * target;
        let subtree = self.subtree(id);
        let e = self.entity_mut(id).expect("checked above");
        e.parent = new_parent;
        if local.is_finite() {
            e.set_local_matrix(local);
        }
        // Move the subtree after the new parent's subtree (or to the end).
        let moved: Vec<Entity> = self
            .entities
            .iter()
            .filter(|e| subtree.contains(&e.id))
            .cloned()
            .collect();
        self.entities.retain(|e| !subtree.contains(&e.id));
        let at = match new_parent {
            Some(p) => self.insert_position_after_subtree(p),
            None => self.entities.len(),
        };
        self.entities.splice(at..at, moved);
        Ok(())
    }

    /// Duplicates `id` and its descendants with fresh ids, placed right
    /// after the original subtree under the same parent. Returns the new
    /// root's id.
    pub fn duplicate(&mut self, id: EntityId) -> Option<EntityId> {
        let subtree = self.subtree(id);
        if subtree.is_empty() {
            return None;
        }
        let map: HashMap<EntityId, EntityId> =
            subtree.iter().map(|old| (*old, EntityId::new())).collect();
        let copies: Vec<Entity> = self
            .entities
            .iter()
            .filter(|e| map.contains_key(&e.id))
            .map(|e| {
                let mut c = e.clone();
                c.id = map[&e.id];
                if e.id == id {
                    c.name = format!("{} copy", e.name);
                } else {
                    c.parent = e.parent.map(|p| map.get(&p).copied().unwrap_or(p));
                }
                c
            })
            .collect();
        let at = self.insert_position_after_subtree(id);
        self.entities.splice(at..at, copies);
        Some(map[&id])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn new_scene_round_trips_through_toml() {
        let mut s = Scene::new("Main");
        let cube = s.add_entity("Cube", None);
        s.entity_mut(cube).unwrap().mesh_renderer = Some(MeshRenderer {
            mesh: AssetId::new(),
            material: None,
        });
        let text = s.to_toml().unwrap();
        assert!(text.contains("[entities.light]"), "{text}");
        assert!(text.contains("[entities.mesh_renderer]"), "{text}");
        assert!(!text.contains("parent"), "roots have no parent field");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);
    }

    #[test]
    fn minimal_hand_written_scene_uses_defaults() {
        let text = r#"
format_version = 0
id = "3f1c2b6e-0d0f-4b62-9a3b-6a4b1e2f3c4d"
kind = "scene"
name = "Tiny"

[[entities]]
id = "8a1c2b6e-0d0f-4b62-9a3b-6a4b1e2f3c4d"
name = "Lamp"
[entities.light]
"#;
        let s = Scene::from_toml(Path::new("x"), text).unwrap();
        let e = &s.entities[0];
        assert_eq!(e.scale, [1.0; 3]);
        assert_eq!(e.light.as_ref().unwrap().intensity, 3.0);
        assert!(
            Scene::from_toml(
                Path::new("x"),
                &text.replace("name = \"Lamp\"", "name = \"Lamp\"\nspeed = 3")
            )
            .is_err()
        );
    }

    #[test]
    fn world_transforms_follow_the_hierarchy() {
        let mut s = Scene::new("T");
        let a = s.add_entity("A", None);
        let b = s.add_entity("B", Some(a));
        s.entity_mut(a).unwrap().translation = [1.0, 0.0, 0.0];
        s.entity_mut(a).unwrap().scale = [2.0; 3];
        s.entity_mut(b).unwrap().translation = [0.0, 1.0, 0.0];
        let w = s.world_transforms();
        assert!(approx(
            w[&b].transform_point3(Vec3::ZERO),
            Vec3::new(1.0, 2.0, 0.0)
        ));
        assert_eq!(s.children(Some(a)).len(), 1);
    }

    #[test]
    fn cycles_and_missing_parents_become_roots() {
        let mut s = Scene::new("T");
        let a = s.add_entity("A", None);
        let b = s.add_entity("B", Some(a));
        s.entity_mut(a).unwrap().parent = Some(b); // a <-> b
        let c = s.add_entity("C", None);
        s.entity_mut(c).unwrap().parent = Some(EntityId::new());
        let parents = s.effective_parents();
        assert_eq!(parents[&a], None);
        assert_eq!(parents[&b], None);
        assert_eq!(parents[&c], None);
        assert_eq!(s.world_transforms().len(), s.entities.len());
    }

    #[test]
    fn remove_takes_descendants() {
        let mut s = Scene::new("T");
        let a = s.add_entity("A", None);
        let b = s.add_entity("B", Some(a));
        s.add_entity("C", Some(b));
        let keep = s.add_entity("D", None);
        assert_eq!(s.remove_entity(a), 3);
        assert!(s.entity(keep).is_some());
        assert_eq!(s.entities.len(), 2); // Sun + D
    }

    #[test]
    fn reparent_keeps_world_position_and_refuses_cycles() {
        let mut s = Scene::new("T");
        let a = s.add_entity("A", None);
        let b = s.add_entity("B", None);
        s.entity_mut(a).unwrap().translation = [5.0, 0.0, 0.0];
        s.entity_mut(a).unwrap().rotation = Quat::from_rotation_y(1.0).to_array();
        s.entity_mut(b).unwrap().translation = [1.0, 2.0, 3.0];
        let before = s.world_transforms()[&b].transform_point3(Vec3::ZERO);
        s.reparent(b, Some(a)).unwrap();
        assert_eq!(s.entity(b).unwrap().parent, Some(a));
        let after = s.world_transforms()[&b].transform_point3(Vec3::ZERO);
        assert!(approx(before, after), "{before} vs {after}");
        assert!(s.reparent(a, Some(b)).is_err(), "cycle");
        assert!(s.reparent(a, Some(a)).is_err(), "self");
        s.reparent(b, None).unwrap();
        assert!(approx(
            s.world_transforms()[&b].transform_point3(Vec3::ZERO),
            before
        ));
    }

    #[test]
    fn duplicate_copies_the_subtree_with_new_ids() {
        let mut s = Scene::new("T");
        let a = s.add_entity("A", None);
        let b = s.add_entity("B", Some(a));
        let copy = s.duplicate(a).unwrap();
        assert_ne!(copy, a);
        assert_eq!(s.entity(copy).unwrap().name, "A copy");
        let kids = s.children(Some(copy));
        assert_eq!(kids.len(), 1);
        assert_ne!(kids[0].id, b);
        assert_eq!(kids[0].name, "B");
        // Placed right after the original subtree.
        let pos = |id| s.entities.iter().position(|e| e.id == id).unwrap();
        assert_eq!(pos(copy), pos(b) + 1);
        let ids: HashSet<_> = s.entities.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), s.entities.len(), "ids stay unique");
    }

    #[test]
    fn first_camera_is_found_with_its_world_transform() {
        let mut s = Scene::new("C");
        assert!(s.first_camera().is_none());
        let rig = s.add_entity("Rig", None);
        s.entity_mut(rig).unwrap().translation = [0.0, 2.0, 0.0];
        let cam = s.add_entity("Camera", Some(rig));
        s.entity_mut(cam).unwrap().translation = [0.0, 0.0, 5.0];
        s.entity_mut(cam).unwrap().camera = Some(Camera::default());
        let (id, world, c) = s.first_camera().unwrap();
        assert_eq!(id, cam);
        assert_eq!(c.fov_y_degrees, 50.0);
        assert!(approx(
            world.transform_point3(Vec3::ZERO),
            Vec3::new(0.0, 2.0, 5.0)
        ));
        let text = s.to_toml().unwrap();
        assert!(text.contains("[entities.camera]"), "{text}");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);
    }

    #[test]
    fn light_kinds_serialize_only_their_fields() {
        let mut s = Scene::new("L");
        let p = s.add_entity("Lamp", None);
        s.entity_mut(p).unwrap().light = Some(Light::point());
        let sp = s.add_entity("Spot", None);
        s.entity_mut(sp).unwrap().light = Some(Light::spot());
        let text = s.to_toml().unwrap();
        assert_eq!(text.matches("range").count(), 2, "{text}");
        assert_eq!(text.matches("outer_cone_degrees").count(), 1, "{text}");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);

        let mut l = Light::spot();
        l.set_kind(LightKind::Directional);
        assert_eq!(l.range, None);
        assert_eq!(l.inner_cone_degrees, None);
        l.set_kind(LightKind::Point);
        assert_eq!(l.range(), DEFAULT_LIGHT_RANGE);
        assert_eq!(l.cone_degrees(), DEFAULT_SPOT_CONE, "defaults when absent");
    }

    #[test]
    fn physics_components_round_trip_and_find_their_body() {
        let mut s = Scene::new("P");
        let crate_ = s.add_entity("Crate", None);
        let lid = s.add_entity("Lid", Some(crate_));
        let floor = s.add_entity("Floor", None);
        s.entity_mut(crate_).unwrap().rigid_body = Some(RigidBody::default());
        s.entity_mut(lid).unwrap().collider = Some(Collider::default());
        s.entity_mut(floor).unwrap().collider = Some(Collider {
            size: Some([10.0, 0.2, 10.0]),
            friction: 0.8,
            ..Collider::default()
        });
        let text = s.to_toml().unwrap();
        assert!(text.contains("[entities.rigid_body]"), "{text}");
        assert!(
            !text.contains("mass"),
            "default mass is not written: {text}"
        );
        assert!(!text.contains("restitution"), "{text}");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);

        let owners = s.collider_owners();
        assert_eq!(
            owners[&lid],
            Some(crate_),
            "a child collider belongs to the body"
        );
        assert_eq!(owners[&floor], None, "static");
        assert_eq!(owners.len(), 2);
    }

    #[test]
    fn colliders_are_placed_and_scaled_in_the_world() {
        let world = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 3.0, 1.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(1.0, 0.0, 0.0),
        );
        let c = Collider {
            center: [1.0, 0.0, 0.0],
            ..Collider::default()
        };
        let w = c.in_world(world);
        // Local +X (scaled ×2) points along world −Z after a 90° turn.
        assert!(
            (w.center - Vec3::new(1.0, 0.0, -2.0)).length() < 1e-5,
            "{w:?}"
        );
        let WorldShape::Box { half_extents } = w.shape else {
            panic!("{w:?}")
        };
        assert!((half_extents - Vec3::new(1.0, 1.5, 0.5)).length() < 1e-5);
        let sphere = Collider {
            shape: ColliderShape::Sphere,
            ..Collider::default()
        };
        let WorldShape::Sphere { radius } = sphere.in_world(world).shape else {
            panic!()
        };
        assert!((radius - 1.5).abs() < 1e-5);
        let capsule = Collider {
            shape: ColliderShape::Capsule,
            ..Collider::default()
        };
        let WorldShape::Capsule {
            half_height,
            radius,
        } = capsule.in_world(world).shape
        else {
            panic!()
        };
        assert!((half_height - 1.5).abs() < 1e-5 && (radius - 1.0).abs() < 1e-5);
    }

    #[test]
    fn colliders_fit_bounds_and_keep_extent_when_reshaped() {
        let c = Collider::fitted(ColliderShape::Box, [-1.0, 0.0, -0.5], [1.0, 2.0, 0.5]);
        assert_eq!(c.size, Some([2.0, 2.0, 1.0]));
        assert_eq!(c.center, [0.0, 1.0, 0.0]);
        let s = Collider::fitted(ColliderShape::Sphere, [-1.0; 3], [1.0; 3]);
        assert_eq!(s.radius, Some(1.0));
        let cap = Collider::fitted(ColliderShape::Capsule, [-0.5, -1.0, -0.5], [0.5, 1.0, 0.5]);
        assert_eq!((cap.radius(), cap.height()), (0.5, 1.0));
        assert_eq!(cap.local_bounds(), ([-0.5, -1.0, -0.5], [0.5, 1.0, 0.5]));

        let mut c = Collider { friction: 0.1, ..c };
        c.set_shape(ColliderShape::Sphere);
        assert_eq!(c.radius(), 1.0);
        assert_eq!(c.size, None, "box fields dropped");
        assert_eq!(c.friction, 0.1, "material kept");
    }

    #[test]
    fn environment_is_optional_and_round_trips() {
        let s = Scene::new("Sky");
        let text = s.to_toml().unwrap();
        assert!(text.contains("[environment]"), "{text}");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);
        let without = text.replace("[environment]", "[unused_table]");
        assert!(
            Scene::from_toml(Path::new("x"), &without).is_err(),
            "unknown tables are refused"
        );
        let mut bare = s.clone();
        bare.environment = None;
        let t = bare.to_toml().unwrap();
        assert!(!t.contains("environment"));
        assert_eq!(
            Scene::from_toml(Path::new("x"), &t).unwrap().environment,
            None
        );
    }

    #[test]
    fn exposure_is_written_only_when_set() {
        let mut s = Scene::new("Sky");
        let text = s.to_toml().unwrap();
        assert!(!text.contains("exposure"), "files without it stay the same");
        assert_eq!(s.environment.as_ref().unwrap().exposure, 0.0);
        s.environment.as_mut().unwrap().exposure = -1.5;
        let text = s.to_toml().unwrap();
        assert!(text.contains("exposure = -1.5"), "{text}");
        assert_eq!(Scene::from_toml(Path::new("x"), &text).unwrap(), s);
    }
}
