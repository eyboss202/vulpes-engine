//! End-to-end tests of the `vulpes` binary.

use std::path::Path;
use std::process::{Command, Output};

fn vulpes(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vulpes"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run vulpes")
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn create_inspect_list_validate() {
    let tmp = tempfile::tempdir().unwrap();
    let out = vulpes(tmp.path(), &["--json", "new", "My Game"]);
    assert!(out.status.success(), "{out:?}");
    let created = json(&out);
    assert_eq!(created["name"], "My Game");
    let project = tmp.path().join("My Game");

    // info via --project
    let out = vulpes(tmp.path(), &["info", "--json", "--project", "My Game"]);
    assert!(out.status.success());
    let info = json(&out);
    assert_eq!(info["id"], created["id"]);
    assert_eq!(info["asset_count"], 0);

    // material new, discovered from a subdirectory
    let out = vulpes(
        &project.join("assets"),
        &["--json", "material", "new", "Steel"],
    );
    assert!(out.status.success(), "{out:?}");
    let material = json(&out);
    assert_eq!(material["path"], "assets/materials/Steel.material.toml");

    let out = vulpes(&project, &["--json", "assets"]);
    let assets = json(&out);
    assert_eq!(assets["assets"].as_array().unwrap().len(), 1);
    assert_eq!(assets["assets"][0]["id"], material["id"]);

    let out = vulpes(
        &project,
        &["material", "show", material["id"].as_str().unwrap()],
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("name = \"Steel\""));

    let out = vulpes(&project, &["validate"]);
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("0 error(s)"));
}

#[test]
fn validation_errors_exit_with_1_and_can_be_fixed() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("p");
    assert!(vulpes(tmp.path(), &["new", "p"]).status.success());
    assert!(vulpes(&project, &["material", "new", "A"]).status.success());
    std::fs::copy(
        project.join("assets/materials/A.material.toml"),
        project.join("assets/materials/B.material.toml"),
    )
    .unwrap();

    let out = vulpes(&project, &["--json", "validate"]);
    assert_eq!(out.status.code(), Some(1));
    let report = json(&out);
    assert_eq!(report["ok"], false);
    assert_eq!(report["issues"][0]["code"], "duplicate-id");

    let out = vulpes(
        &project,
        &["asset", "new-id", "assets/materials/B.material.toml"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(vulpes(&project, &["validate"]).status.code(), Some(0));
}

#[test]
fn failures_are_reported_with_exit_code_3() {
    let tmp = tempfile::tempdir().unwrap();
    let out = vulpes(tmp.path(), &["info"]);
    assert_eq!(out.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a Vulpes project"), "{stderr}");

    let out = vulpes(tmp.path(), &["--json", "info"]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(json(&out)["ok"], false);

    std::fs::write(tmp.path().join("vulpes-project.toml"), "garbage = [").unwrap();
    let out = vulpes(tmp.path(), &["validate"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not valid TOML"));
}

#[test]
fn usage_errors_exit_with_2() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(vulpes(tmp.path(), &["frobnicate"]).status.code(), Some(2));
    assert_eq!(
        vulpes(tmp.path(), &["material", "show", "not-a-uuid", "-p", "."])
            .status
            .code(),
        Some(3)
    );
}

/// A GLB file with one triangle (positions only).
fn triangle_glb() -> Vec<u8> {
    let bin: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let mut json = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}]}"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut out = Vec::new();
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend(((12 + 8 + json.len() + 8 + bin.len()) as u32).to_le_bytes());
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(&json);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(&bin);
    out
}

#[test]
fn import_and_show_a_mesh() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(vulpes(tmp.path(), &["new", "Game"]).status.success());
    let project = tmp.path().join("Game");
    std::fs::write(tmp.path().join("Rock.glb"), triangle_glb()).unwrap();

    let out = vulpes(&project, &["--json", "mesh", "import", "../Rock.glb"]);
    assert!(out.status.success(), "{out:?}");
    let imported = json(&out);
    assert_eq!(imported["path"], "assets/meshes/Rock/Rock.mesh.toml");
    let id = imported["id"].as_str().unwrap().to_string();

    let out = vulpes(&project, &["--json", "mesh", "show", &id]);
    assert!(out.status.success(), "{out:?}");
    let shown = json(&out);
    assert_eq!(shown["triangles"], 1);
    assert_eq!(shown["mesh"]["name"], "Rock");

    let assets = json(&vulpes(&project, &["--json", "assets"]));
    assert_eq!(assets["assets"][0]["kind"], "mesh");
    assert!(vulpes(&project, &["validate"]).status.success());

    std::fs::write(tmp.path().join("bad.glb"), b"nope").unwrap();
    let out = vulpes(&project, &["mesh", "import", "../bad.glb"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot be imported as a mesh"));
}

#[test]
fn create_and_show_a_scene() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(vulpes(tmp.path(), &["new", "Game"]).status.success());
    let project = tmp.path().join("Game");
    let out = vulpes(&project, &["--json", "scene", "new", "Level 1"]);
    assert!(out.status.success(), "{out:?}");
    let created = json(&out);
    assert_eq!(created["path"], "assets/scenes/Level 1.scene.toml");
    let id = created["id"].as_str().unwrap().to_string();

    let out = vulpes(&project, &["scene", "show", &id]);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("- Sun"), "{text}");
    assert!(text.contains("light: Directional"), "{text}");
    assert!(text.contains("environment: sky light ×0.6\n"), "{text}");

    let shown = json(&vulpes(&project, &["--json", "scene", "show", &id]));
    assert_eq!(shown["scene"]["entities"][0]["name"], "Sun");
    assert!(vulpes(&project, &["validate"]).status.success());

    // Physics components (written by the Editor) are listed and validated.
    let file = project.join("assets/scenes/Level 1.scene.toml");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(
        "\n[[entities]]\nid = \"6f1d1c1e-5b1a-4c55-9a51-0d7c2a9f0b11\"\nname = \"Ball\"\n\
         [entities.rigid_body]\ntype = \"dynamic\"\nmass = 2.0\n\
         [entities.collider]\nshape = \"sphere\"\nradius = 0.25\n",
    );
    std::fs::write(&file, text).unwrap();
    let out = vulpes(&project, &["scene", "show", &id]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("dynamic body: 2 kg; collider: sphere"),
        "{text}"
    );
    assert!(vulpes(&project, &["validate"]).status.success());

    // Exposure (written by the Editor) is shown and validated.
    let saved = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        saved.replacen("[environment]\n", "[environment]\nexposure = -1.5\n", 1),
    )
    .unwrap();
    let out = vulpes(&project, &["scene", "show", &id]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("exposure -1.5 EV"), "{text}");
    let shown = json(&vulpes(&project, &["--json", "scene", "show", &id]));
    assert_eq!(shown["scene"]["environment"]["exposure"], -1.5);
    std::fs::write(
        &file,
        saved.replacen("[environment]\n", "[environment]\nexposure = 40.0\n", 1),
    )
    .unwrap();
    let out = vulpes(&project, &["validate"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("exposure"));
    std::fs::write(&file, saved).unwrap();

    // Asking for a material id as a scene fails clearly.
    let mat = json(&vulpes(&project, &["--json", "material", "new", "Paint"]));
    let out = vulpes(&project, &["scene", "show", mat["id"].as_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn rename_refs_and_delete_assets() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(vulpes(tmp.path(), &["new", "Game"]).status.success());
    let project = tmp.path().join("Game");
    let mat = json(&vulpes(&project, &["--json", "material", "new", "Paint"]));
    let mat_id = mat["id"].as_str().unwrap().to_string();

    let out = vulpes(
        &project,
        &[
            "--json",
            "asset",
            "rename",
            "assets/materials/Paint.material.toml",
            "Gloss",
        ],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(json(&out)["path"], "assets/materials/Gloss.material.toml");

    let refs = json(&vulpes(&project, &["--json", "asset", "refs", &mat_id]));
    assert_eq!(refs["references"].as_array().unwrap().len(), 0);

    let out = vulpes(
        &project,
        &["asset", "delete", "assets/materials/Gloss.material.toml"],
    );
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains(".vulpes"));
    let assets = json(&vulpes(&project, &["--json", "assets"]));
    assert_eq!(assets["assets"].as_array().unwrap().len(), 0);
}

#[test]
fn input_bindings_can_be_shown_and_edited() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("p");
    assert!(vulpes(tmp.path(), &["new", "p"]).status.success());

    let out = vulpes(&project, &["--json", "input", "show"]);
    assert!(out.status.success(), "{out:?}");
    let shown = json(&out);
    assert_eq!(shown["actions"][0]["name"], "move_forward");
    assert_eq!(
        shown["actions"][0]["keys"],
        serde_json::json!(["W", "ArrowUp"])
    );
    assert!(!project.join("input.toml").exists(), "show does not write");

    let out = vulpes(&project, &["input", "bind", "jump", "space", "MouseLeft"]);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("jump") && text.contains("Space, MouseLeft"),
        "{text}"
    );
    assert!(project.join("input.toml").exists());

    assert!(
        vulpes(&project, &["input", "unbind", "move_forward", "ArrowUp"])
            .status
            .success()
    );
    assert!(
        vulpes(&project, &["input", "bind", "toggle_help", "W"])
            .status
            .success()
    );
    let out = vulpes(&project, &["input", "show"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("warning: W triggers"));
    let out = vulpes(&project, &["--json", "validate"]);
    assert_eq!(out.status.code(), Some(0), "conflicts are warnings");
    assert_eq!(json(&out)["issues"][0]["code"], "input-key-conflict");

    let out = vulpes(&project, &["input", "bind", "jump", "Hyper"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("vulpes input keys"));
    assert_eq!(
        vulpes(&project, &["input", "remove", "sprint"])
            .status
            .code(),
        Some(3)
    );

    assert!(vulpes(&project, &["input", "reset"]).status.success());
    assert!(
        vulpes(&project, &["input", "remove", "jump"])
            .status
            .success()
    );
    let shown = json(&vulpes(&project, &["--json", "input", "show"]));
    assert_eq!(
        shown["actions"][0]["keys"],
        serde_json::json!(["W", "ArrowUp"])
    );
    assert_eq!(
        shown["actions"].as_array().unwrap().len(),
        vulpes_core::input::BUILTIN_ACTIONS.len()
    );

    let keys = json(&vulpes(&project, &["--json", "input", "keys"]));
    assert!(keys["keys"].as_array().unwrap().contains(&"ArrowUp".into()));
}
