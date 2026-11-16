//! Cross-application journeys at the data level (master prompt §0.7):
//! Scenario C/D — the Editor has a project open, Material Studio edits and
//! saves a material through the shared operations, and the Editor's asset
//! model reloads it with the same UUID and the new values.

use std::time::Duration;

use vulpes_core::ops::{create_material, find_material, validate_project};
use vulpes_core::{
    AssetChange, AssetDatabase, AssetLock, LockOutcome, Material, Project, ProjectWatcher,
};

#[test]
fn material_studio_save_is_seen_by_open_editor() {
    let tmp = tempfile::tempdir().unwrap();

    // 1. Hub / CLI: create the project and a material.
    let project = Project::create(&tmp.path().join("Journey"), "Journey").unwrap();
    let (path, original) = create_material(&project, None, "Hull Paint").unwrap();

    // 2. Editor: opens the project, indexes assets, watches the folder,
    //    and the user selects the material.
    let editor_project = Project::open(project.root()).unwrap();
    let mut editor_db = AssetDatabase::scan(&editor_project).unwrap();
    let watcher = ProjectWatcher::new(&editor_project).unwrap();
    assert_eq!(
        editor_db.material(original.id).unwrap().roughness_factor,
        0.5
    );

    // 3. Editor launches Material Studio with --project and --asset <uuid>;
    //    Material Studio resolves the asset by id and locks it.
    let studio_project = Project::open(project.root()).unwrap();
    let (studio_path, mut material) = find_material(&studio_project, original.id).unwrap();
    assert_eq!(studio_path, path);
    let lock =
        match AssetLock::acquire(studio_project.root(), material.id, "Material Studio").unwrap() {
            LockOutcome::Acquired(l) => l,
            LockOutcome::HeldBy(info) => panic!("unexpected lock holder {info:?}"),
        };

    // 4. The Editor trying to edit the same material sees the lock warning.
    match AssetLock::acquire(editor_project.root(), original.id, "Vulpes Editor").unwrap() {
        LockOutcome::HeldBy(info) => assert_eq!(info.application, "Material Studio"),
        LockOutcome::Acquired(_) => panic!("the editor must see Material Studio's lock"),
    }

    // 5. Material Studio edits and saves atomically.
    material.base_color_factor = [0.9, 0.1, 0.1, 1.0];
    material.roughness_factor = 0.25;
    material.metallic_factor = 1.0;
    material
        .save(&studio_path.to_fs(studio_project.root()))
        .unwrap();
    lock.release();

    // 6. The Editor's watcher fires; a rescan reports a modification of the
    //    same asset id, and the model holds the new values.
    let changed = watcher.wait(Duration::from_secs(10), Duration::from_millis(300));
    assert!(!changed.is_empty(), "the watcher must report the save");
    let changes = editor_db.rescan().unwrap();
    assert_eq!(
        changes,
        vec![AssetChange::Modified {
            path: path.clone(),
            id: Some(original.id)
        }]
    );
    let reloaded = editor_db.material(original.id).unwrap();
    assert_eq!(reloaded.id, original.id);
    assert_eq!(reloaded.roughness_factor, 0.25);
    assert_eq!(reloaded.base_color_factor, [0.9, 0.1, 0.1, 1.0]);
    assert_eq!(editor_db.len(), 1, "no copy was created");

    // 7. The lock is gone; the project validates cleanly.
    assert!(
        vulpes_core::lock::current_lock(project.root(), original.id)
            .unwrap()
            .is_none()
    );
    assert!(!validate_project(&project).unwrap().has_errors());
}

#[test]
fn renamed_material_keeps_its_identity() {
    let tmp = tempfile::tempdir().unwrap();
    let project = Project::create(tmp.path(), "Rename").unwrap();
    let (path, m) = create_material(&project, None, "Old Name").unwrap();
    let mut db = AssetDatabase::scan(&project).unwrap();

    let new_path = project
        .assets_dir()
        .join("materials/New Name.material.toml");
    std::fs::rename(path.to_fs(project.root()), &new_path).unwrap();
    let changes = db.rescan().unwrap();
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().all(|c| c.id() == Some(m.id)));
    assert_eq!(db.material(m.id).unwrap(), &m);
    assert_eq!(Material::load(&new_path).unwrap().id, m.id);
}
