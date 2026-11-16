//! Player state without UI types: the project, its assets and the scene
//! being run, kept in sync with the files on disk.

use std::path::Path;
use std::time::SystemTime;

use glam::Vec3;
use vulpes_core::{AssetDatabase, AssetId, InputMap, Project, ProjectWatcher, Scene, ops};
use vulpes_physics::Simulation;
use vulpes_render::{FlyCamera, OrbitCamera};

/// The scene being run.
#[derive(Debug)]
pub struct Player {
    /// The project.
    pub project: Project,
    /// Its assets (meshes and materials are resolved through it).
    pub db: AssetDatabase,
    /// Scene asset id.
    pub scene_id: AssetId,
    /// The scene, or why it cannot be loaded.
    pub scene: Result<Scene, String>,
    /// The project's input actions (the defaults when `input.toml` is
    /// missing or invalid).
    pub input: InputMap,
    /// Why `input.toml` could not be used, if it could not.
    pub input_error: Option<String>,
    input_stamp: Option<SystemTime>,
    watcher: Option<ProjectWatcher>,
    /// The running copy of the scene (moved by physics) and its
    /// simulation; `None` when the scene has no physics components.
    physics: Option<Physics>,
    /// Physics is paused.
    pub physics_paused: bool,
}

/// A running simulation and the scene copy it moves (ADR 0016).
#[derive(Debug)]
struct Physics {
    scene: Scene,
    simulation: Simulation,
}

/// What the overlay shows about physics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicsStatus {
    /// Rigid bodies in the simulation.
    pub bodies: usize,
    /// Colliders in the simulation.
    pub colliders: usize,
    /// Simulated seconds since the last (re)start.
    pub time: f32,
    /// Paused.
    pub paused: bool,
}

impl Player {
    /// Opens `scene` in the project at `project`.
    pub fn open(project: &Path, scene: AssetId) -> Result<Player, String> {
        let project = Project::open(project).map_err(|e| e.to_string())?;
        let db = AssetDatabase::scan(&project).map_err(|e| e.to_string())?;
        let watcher = ProjectWatcher::new(&project)
            .map_err(|e| tracing::warn!("file watching unavailable: {e}"))
            .ok();
        let loaded = ops::find_scene(&project, scene)
            .map(|(_, s)| s)
            .map_err(|e| e.to_string());
        let mut player = Player {
            project,
            db,
            scene_id: scene,
            scene: loaded,
            input: InputMap::default(),
            input_error: None,
            input_stamp: None,
            watcher,
            physics: None,
            physics_paused: false,
        };
        player.load_input();
        player.restart();
        Ok(player)
    }

    /// Restarts the simulation from the scene as saved (also used after a
    /// reload). Pausing is kept.
    pub fn restart(&mut self) {
        self.physics = match &self.scene {
            Ok(scene)
                if scene
                    .entities
                    .iter()
                    .any(|e| e.rigid_body.is_some() || e.collider.is_some()) =>
            {
                Some(Physics {
                    scene: scene.clone(),
                    simulation: Simulation::new(scene),
                })
            }
            _ => None,
        };
    }

    /// Advances physics by `dt` seconds of real time (unless paused).
    /// Returns whether anything moved.
    pub fn advance(&mut self, dt: f32) -> bool {
        if self.physics_paused {
            return false;
        }
        match &mut self.physics {
            Some(p) => p.simulation.advance(dt, &mut p.scene) > 0,
            None => false,
        }
    }

    /// The scene as it is now: the physics copy while simulating,
    /// otherwise the loaded scene.
    pub fn current_scene(&self) -> Option<&Scene> {
        match &self.physics {
            Some(p) => Some(&p.scene),
            None => self.scene.as_ref().ok(),
        }
    }

    /// Physics state for the overlay; `None` without physics components.
    pub fn physics_status(&self) -> Option<PhysicsStatus> {
        self.physics.as_ref().map(|p| PhysicsStatus {
            bodies: p.simulation.body_count(),
            colliders: p.simulation.collider_count(),
            time: p.simulation.time(),
            paused: self.physics_paused,
        })
    }

    fn input_stamp(&self) -> Option<SystemTime> {
        std::fs::metadata(InputMap::path(&self.project))
            .and_then(|m| m.modified())
            .ok()
    }

    fn load_input(&mut self) {
        self.input_stamp = self.input_stamp();
        match InputMap::load(&self.project) {
            Ok(map) => {
                self.input = map;
                self.input_error = None;
            }
            Err(e) => {
                tracing::warn!("using the default controls: {e}");
                self.input = InputMap::default();
                self.input_error = Some(e.to_string());
            }
        }
    }

    /// Reloads `input.toml` if it changed since it was read (checked by
    /// modification time; the file is outside `assets/`, so the watcher
    /// does not see it). Returns whether it was reloaded.
    pub fn poll_input(&mut self) -> bool {
        if self.input_stamp() == self.input_stamp {
            return false;
        }
        self.load_input();
        tracing::info!("input map reloaded");
        true
    }

    /// Reloads the asset index and the scene when files changed (`force`
    /// rechecks without a watcher event). Returns whether anything changed.
    pub fn poll(&mut self, force: bool) -> bool {
        let changed = self.watcher.as_ref().is_some_and(|w| !w.poll().is_empty());
        if !changed && !force {
            return false;
        }
        match self.db.rescan() {
            Ok(changes) if changes.is_empty() && !changed => return false,
            Ok(_) => {}
            Err(e) => tracing::warn!("could not rescan the project: {e}"),
        }
        let reloaded = ops::find_scene(&self.project, self.scene_id)
            .map(|(_, s)| s)
            .map_err(|e| e.to_string());
        let different = match (&reloaded, &self.scene) {
            (Ok(a), Ok(b)) => a != b,
            (Err(a), Err(b)) => a != b,
            _ => true,
        };
        self.scene = reloaded;
        if different {
            tracing::info!("scene reloaded from disk");
            self.restart();
        }
        true
    }

    /// Where the player starts: the scene's first camera, or a view of
    /// `bounds` (world-space box of everything drawn) when it has none.
    pub fn start_camera(&self, bounds: Option<(Vec3, Vec3)>) -> FlyCamera {
        if let Ok(scene) = &self.scene
            && let Some((_, world, cam)) = scene.first_camera()
        {
            let fov = cam.fov_y_degrees.clamp(1.0, 170.0).to_radians();
            return FlyCamera::from_matrix(world, fov);
        }
        let (lo, hi) = bounds.unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
        FlyCamera::from_orbit(&OrbitCamera::framing(
            (lo + hi) * 0.5,
            (hi - lo).length() * 0.5,
        ))
    }

    /// Movement speed in metres per second suited to the scene's size.
    pub fn base_speed(bounds: Option<(Vec3, Vec3)>) -> f32 {
        bounds
            .map(|(lo, hi)| ((hi - lo).length() * 0.25).clamp(1.0, 200.0))
            .unwrap_or(3.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_core::Camera;

    fn project() -> (tempfile::TempDir, Project, AssetId) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("P"), "P").unwrap();
        let (_, scene) = ops::create_scene(&p, None, "Level").unwrap();
        (dir, p, scene.id)
    }

    #[test]
    fn starts_at_the_first_camera_or_frames_the_scene() {
        let (_d, p, id) = project();
        let player = Player::open(p.root(), id).unwrap();
        let framed = player.start_camera(Some((Vec3::splat(-1.0), Vec3::splat(1.0))));
        assert!(framed.position.length() > 2.0, "outside the box");

        let (path, mut scene) = ops::find_scene(&p, id).unwrap();
        let cam = scene.add_entity("Camera", None);
        let e = scene.entity_mut(cam).unwrap();
        e.translation = [0.0, 1.5, 8.0];
        e.camera = Some(Camera {
            fov_y_degrees: 60.0,
        });
        scene.save(&path.to_fs(p.root())).unwrap();
        let player = Player::open(p.root(), id).unwrap();
        let c = player.start_camera(None);
        assert_eq!(c.position, Vec3::new(0.0, 1.5, 8.0));
        assert!((c.fov_y - 60f32.to_radians()).abs() < 1e-6);
        assert!(Player::base_speed(Some((Vec3::ZERO, Vec3::splat(100.0)))) > 10.0);
    }

    #[test]
    fn reloads_when_the_scene_file_changes() {
        let (_d, p, id) = project();
        let mut player = Player::open(p.root(), id).unwrap();
        assert!(!player.poll(true), "nothing changed");
        let (path, mut scene) = ops::find_scene(&p, id).unwrap();
        scene.add_entity("New", None);
        scene.save(&path.to_fs(p.root())).unwrap();
        assert!(player.poll(true));
        assert_eq!(player.scene.as_ref().unwrap().entities.len(), 2);

        std::fs::remove_file(path.to_fs(p.root())).unwrap();
        player.poll(true);
        assert!(player.scene.is_err(), "a deleted scene is reported");
    }

    #[test]
    fn input_map_is_loaded_and_reloaded() {
        use vulpes_core::InputKey;
        use vulpes_core::input::actions;

        let (_d, p, id) = project();
        let mut player = Player::open(p.root(), id).unwrap();
        assert_eq!(player.input, InputMap::default());
        assert!(!player.poll_input());

        let mut map = InputMap::default();
        map.unbind(actions::MOVE_FORWARD, None).unwrap();
        map.bind(actions::MOVE_FORWARD, InputKey::I).unwrap();
        map.save(&p).unwrap();
        assert!(player.poll_input());
        assert_eq!(player.input.keys(actions::MOVE_FORWARD), [InputKey::I]);

        // mtime resolution can be coarse: make sure the next write differs.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(InputMap::path(&p), "format_version = 0\nbroken").unwrap();
        let f = std::fs::File::options()
            .append(true)
            .open(InputMap::path(&p))
            .unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        assert!(player.poll_input());
        assert_eq!(player.input, InputMap::default(), "falls back to defaults");
        assert!(
            player
                .input_error
                .as_deref()
                .unwrap()
                .contains("input.toml")
        );
    }

    #[test]
    fn physics_runs_on_a_copy_pauses_restarts_and_restarts_on_reload() {
        use vulpes_core::{Collider, RigidBody};

        let (_d, p, id) = project();
        let mut player = Player::open(p.root(), id).unwrap();
        assert!(player.physics_status().is_none(), "no physics components");
        assert!(!player.advance(1.0));

        let (path, mut scene) = ops::find_scene(&p, id).unwrap();
        let floor = scene.add_entity("Floor", None);
        let f = scene.entity_mut(floor).unwrap();
        f.translation = [0.0, -0.5, 0.0];
        f.collider = Some(Collider {
            size: Some([10.0, 1.0, 10.0]),
            ..Collider::default()
        });
        let crate_ = scene.add_entity("Crate", None);
        let c = scene.entity_mut(crate_).unwrap();
        c.translation = [0.0, 4.0, 0.0];
        c.rigid_body = Some(RigidBody::default());
        c.collider = Some(Collider::default());
        scene.save(&path.to_fs(p.root())).unwrap();
        assert!(player.poll(true));
        let status = player.physics_status().unwrap();
        assert_eq!((status.bodies, status.colliders, status.time), (1, 2, 0.0));

        let y = |pl: &Player| {
            pl.current_scene()
                .unwrap()
                .entity(crate_)
                .unwrap()
                .translation[1]
        };
        for _ in 0..30 {
            player.advance(1.0 / 60.0);
        }
        let fallen = y(&player);
        assert!(fallen < 4.0, "falls: {fallen}");
        let saved = player.scene.as_ref().unwrap().entity(crate_).unwrap();
        assert_eq!(saved.translation[1], 4.0, "the loaded scene is not changed");

        player.physics_paused = true;
        assert!(!player.advance(1.0));
        assert_eq!(y(&player), fallen, "paused");
        assert!(player.physics_status().unwrap().paused);

        player.restart();
        assert_eq!(y(&player), 4.0, "restart puts it back");
        assert!(player.physics_paused, "pausing is kept");
        player.physics_paused = false;
        player.advance(0.5);
        assert!(y(&player) < 4.0);

        // Editing the scene restarts the simulation from the new file.
        let (path, mut scene) = ops::find_scene(&p, id).unwrap();
        scene.entity_mut(crate_).unwrap().translation = [0.0, 6.0, 0.0];
        scene.save(&path.to_fs(p.root())).unwrap();
        assert!(player.poll(true));
        assert_eq!(y(&player), 6.0);
        assert_eq!(player.physics_status().unwrap().time, 0.0);
    }

    #[test]
    fn unknown_scene_is_an_error_not_a_crash() {
        let (_d, p, _) = project();
        let player = Player::open(p.root(), AssetId::new()).unwrap();
        assert!(player.scene.unwrap_err().contains("no asset"));
        assert!(Player::open(&p.root().join("nope"), AssetId::new()).is_err());
    }
}
