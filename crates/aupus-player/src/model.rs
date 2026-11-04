//! Player state without UI types: the project, its assets and the scene
//! being run, kept in sync with the files on disk.

use std::path::Path;

use aupus_core::{AssetDatabase, AssetId, Project, ProjectWatcher, Scene, ops};
use aupus_render::{FlyCamera, OrbitCamera};
use glam::Vec3;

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
    watcher: Option<ProjectWatcher>,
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
        Ok(Player {
            project,
            db,
            scene_id: scene,
            scene: loaded,
            watcher,
        })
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
        if different {
            tracing::info!("scene reloaded from disk");
        }
        self.scene = reloaded;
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
    use aupus_core::Camera;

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
    fn unknown_scene_is_an_error_not_a_crash() {
        let (_d, p, _) = project();
        let player = Player::open(p.root(), AssetId::new()).unwrap();
        assert!(player.scene.unwrap_err().contains("no asset"));
        assert!(Player::open(&p.root().join("nope"), AssetId::new()).is_err());
    }
}
