//! `vulpes` — the Vulpes Engine command-line interface.
//!
//! Every command calls the same shared operations as the GUI applications
//! (`vulpes-core`). See `docs/CLI.md` for the command reference, output
//! formats and exit codes.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use serde::Serialize;
use serde_json::json;
use vulpes_core::ops::{self, ProjectReport};
use vulpes_core::{AssetDatabase, AssetId, CoreError, Issue, Project, ProjectPath, Severity};

/// Exit code: the command ran but validation found errors.
const EXIT_VALIDATION_FAILED: u8 = 1;
/// Exit code: the operation failed (I/O error, not a project, invalid input).
const EXIT_FAILURE: u8 = 3;
// Exit code 2 is used by the argument parser for usage errors.

#[derive(Debug, Parser)]
#[command(
    name = "vulpes",
    version,
    about = "Vulpes Engine command-line tools (pre-alpha)",
    long_about = "Vulpes Engine command-line tools (pre-alpha).\n\n\
                  Commands that work on a project use --project, or the project \
                  containing the current directory."
)]
struct Cli {
    /// Print machine-readable JSON on stdout instead of text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, clap::Args)]
struct ProjectArg {
    /// Project folder (default: the project containing the current directory).
    #[arg(long, short = 'p', value_name = "PATH")]
    project: Option<PathBuf>,
}

impl ProjectArg {
    fn open(&self) -> Result<Project, CoreError> {
        match &self.project {
            Some(p) => Project::open(p),
            None => Project::discover(Path::new(".")),
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a new project in PATH (which must not exist or be empty).
    New {
        /// Folder to create.
        path: PathBuf,
        /// Display name (default: the folder name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Show project information.
    Info(ProjectArg),
    /// List the project's assets.
    Assets(ProjectArg),
    /// Validate the project and its assets; exits with 1 if errors are found.
    Validate(ProjectArg),
    /// Material operations.
    #[command(subcommand)]
    Material(MaterialCommand),
    /// Mesh operations (glTF 2.0 import).
    #[command(subcommand)]
    Mesh(MeshCommand),
    /// Scene operations.
    #[command(subcommand)]
    Scene(SceneCommand),
    /// Generic asset operations.
    #[command(subcommand)]
    Asset(AssetCommand),
    /// Input actions and their key bindings (input.toml).
    #[command(subcommand)]
    Input(InputCommand),
}

#[derive(Debug, Subcommand)]
enum InputCommand {
    /// Show the project's input actions and their bindings.
    Show(ProjectArg),
    /// List the key and mouse button names that can be bound.
    Keys,
    /// Bind keys to an action (the action is created if it does not exist).
    Bind {
        /// Action name (lowercase letters, digits and '_').
        action: String,
        /// Key names, e.g. W, Space, ArrowUp, Shift, MouseLeft.
        #[arg(required = true)]
        keys: Vec<String>,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Remove keys from an action (all of its keys when none are given).
    Unbind {
        /// Action name.
        action: String,
        /// Key names to remove.
        keys: Vec<String>,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Remove a project action (built-in actions can only be unbound).
    Remove {
        /// Action name.
        action: String,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Restore the default bindings of the built-in actions (project actions are kept).
    Reset(ProjectArg),
}

#[derive(Debug, Subcommand)]
enum SceneCommand {
    /// Create a new scene (with a sun light).
    New {
        /// Scene name (also the file name).
        name: String,
        /// Folder inside the project (default: assets/scenes).
        #[arg(long, value_name = "PROJECT_PATH")]
        folder: Option<String>,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Show a scene (by UUID) as an entity tree, or as JSON with --json.
    Show {
        /// Scene UUID.
        id: String,
        #[command(flatten)]
        project: ProjectArg,
    },
}

#[derive(Debug, Subcommand)]
enum MeshCommand {
    /// Import a .glb or .gltf file as a mesh asset (copied into assets/meshes/<NAME>/).
    Import {
        /// The glTF file to import.
        file: PathBuf,
        /// Asset name (default: the file name without extension).
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Show a mesh (by UUID): its descriptor and geometry statistics.
    Show {
        /// Mesh UUID.
        id: String,
        #[command(flatten)]
        project: ProjectArg,
    },
}

#[derive(Debug, Subcommand)]
enum MaterialCommand {
    /// Create a new material asset.
    New {
        /// Material name (also the file name).
        name: String,
        /// Folder inside the project (default: assets/materials).
        #[arg(long, value_name = "PROJECT_PATH")]
        folder: Option<String>,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Print a material (by UUID) as TOML, or as JSON with --json.
    Show {
        /// Material UUID.
        id: String,
        #[command(flatten)]
        project: ProjectArg,
    },
}

#[derive(Debug, Subcommand)]
enum AssetCommand {
    /// Rename an asset (file and name; the UUID and references stay valid).
    Rename {
        /// Asset file, relative to the project folder.
        file: String,
        /// New name.
        name: String,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Delete an asset: it is moved to .vulpes/trash/ and can be restored from there.
    Delete {
        /// Asset file, relative to the project folder.
        file: String,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// List the scenes and entities that use an asset (by UUID).
    Refs {
        /// Asset UUID.
        id: String,
        #[command(flatten)]
        project: ProjectArg,
    },
    /// Give an asset file a new UUID (fixes duplicated/copied files).
    NewId {
        /// Asset file, relative to the project folder (e.g. assets/materials/Copy.material.toml).
        file: String,
        #[command(flatten)]
        project: ProjectArg,
    },
}

/// What a command produced: text for humans and JSON for machines.
struct Output {
    text: String,
    json: serde_json::Value,
    code: u8,
}

impl Output {
    fn ok(text: String, json: serde_json::Value) -> Self {
        Output {
            text,
            json,
            code: 0,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli.command) {
        Ok(out) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out.json).unwrap_or_default()
                );
            } else if !out.text.is_empty() {
                println!("{}", out.text.trim_end());
            }
            ExitCode::from(out.code)
        }
        Err(err) => {
            if json {
                let v = json!({ "ok": false, "error": { "message": err.to_string() } });
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                eprintln!("error: {err}");
            }
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn run(command: Command) -> Result<Output, CoreError> {
    match command {
        Command::New { path, name } => cmd_new(&path, name.as_deref()),
        Command::Info(p) => cmd_info(&p.open()?),
        Command::Assets(p) => cmd_assets(&p.open()?),
        Command::Validate(p) => cmd_validate(&p.open()?),
        Command::Material(MaterialCommand::New {
            name,
            folder,
            project,
        }) => {
            let project = project.open()?;
            let folder = folder.as_deref().map(ProjectPath::new).transpose()?;
            let (path, m) = ops::create_material(&project, folder.as_ref(), &name)?;
            Ok(Output::ok(
                format!("Created material '{}' ({}) at {path}", m.name, m.id),
                json!({ "ok": true, "id": m.id, "name": m.name, "path": path }),
            ))
        }
        Command::Material(MaterialCommand::Show { id, project }) => {
            let project = project.open()?;
            let id: AssetId = id.parse()?;
            let (path, m) = ops::find_material(&project, id)?;
            Ok(Output::ok(
                m.to_toml()?,
                json!({ "ok": true, "path": path, "material": m }),
            ))
        }
        Command::Mesh(MeshCommand::Import {
            file,
            name,
            project,
        }) => {
            let project = project.open()?;
            let (path, m) = ops::import_mesh(&project, &file, name.as_deref())?;
            Ok(Output::ok(
                format!("Imported mesh '{}' ({}) at {path}", m.name, m.id),
                json!({ "ok": true, "id": m.id, "name": m.name, "path": path }),
            ))
        }
        Command::Mesh(MeshCommand::Show { id, project }) => {
            let project = project.open()?;
            let id: AssetId = id.parse()?;
            let db = AssetDatabase::scan(&project)?;
            let entry = db
                .mesh(id)
                .ok_or(CoreError::AssetNotFound { id: id.to_string() })?;
            let mesh = entry.mesh().expect("filtered to meshes");
            let source = mesh
                .source_path(project.root(), &entry.path)
                .map_err(|message| CoreError::InvalidMesh {
                    path: entry.path.to_fs(project.root()),
                    message,
                })?;
            let g = vulpes_core::mesh::load_geometry(&source).map_err(|message| {
                CoreError::InvalidMesh {
                    path: source.clone(),
                    message,
                }
            })?;
            let (min, max) = g.bounds;
            let mut text = format!(
                "{}\nvertices:  {}\ntriangles: {}\nbounds:    {min:?} .. {max:?}\n",
                mesh.to_toml()?,
                g.vertex_count(),
                g.triangle_count()
            );
            for note in &g.notes {
                text.push_str(&format!("note: {note}\n"));
            }
            Ok(Output::ok(
                text,
                json!({
                    "ok": true,
                    "path": entry.path,
                    "mesh": mesh,
                    "vertices": g.vertex_count(),
                    "triangles": g.triangle_count(),
                    "bounds": { "min": min, "max": max },
                    "notes": g.notes,
                }),
            ))
        }
        Command::Scene(SceneCommand::New {
            name,
            folder,
            project,
        }) => {
            let project = project.open()?;
            let folder = folder.as_deref().map(ProjectPath::new).transpose()?;
            let (path, sc) = ops::create_scene(&project, folder.as_ref(), &name)?;
            Ok(Output::ok(
                format!("Created scene '{}' ({}) at {path}", sc.name, sc.id),
                json!({ "ok": true, "id": sc.id, "name": sc.name, "path": path }),
            ))
        }
        Command::Scene(SceneCommand::Show { id, project }) => {
            let project = project.open()?;
            let id: AssetId = id.parse()?;
            let (path, scene) = ops::find_scene(&project, id)?;
            let db = AssetDatabase::scan(&project)?;
            let mut text = format!("{} ({}) — {path}\n", scene.name, scene.id);
            if let Some(env) = &scene.environment {
                text.push_str(&format!("  environment: sky light ×{}", env.intensity));
                if env.exposure != 0.0 {
                    text.push_str(&format!(", exposure {:+} EV", env.exposure));
                }
                text.push('\n');
            }
            fn walk(
                scene: &vulpes_core::Scene,
                db: &AssetDatabase,
                parent: Option<vulpes_core::EntityId>,
                depth: usize,
                out: &mut String,
            ) {
                for e in scene.children(parent) {
                    let mut parts = Vec::new();
                    if let Some(r) = &e.mesh_renderer {
                        let mesh = db
                            .by_id(r.mesh)
                            .map(|m| m.display_name())
                            .unwrap_or_else(|| format!("missing {}", r.mesh));
                        let material = match r.material {
                            Some(m) => db
                                .by_id(m)
                                .map(|x| x.display_name())
                                .unwrap_or_else(|| format!("missing {m}")),
                            None => "default".to_string(),
                        };
                        parts.push(format!("mesh: {mesh}, material: {material}"));
                    }
                    if let Some(l) = &e.light {
                        parts.push(format!("light: {:?} ×{}", l.kind, l.intensity));
                    }
                    if let Some(c) = &e.camera {
                        parts.push(format!("camera: {}°", c.fov_y_degrees));
                    }
                    if let Some(b) = &e.rigid_body {
                        parts.push(match b.kind {
                            vulpes_core::BodyKind::Dynamic => {
                                format!("dynamic body: {} kg", b.mass)
                            }
                            k => format!("{} body", k.label().to_lowercase()),
                        });
                    }
                    if let Some(c) = &e.collider {
                        parts.push(format!("collider: {}", c.shape.label().to_lowercase()));
                    }
                    let [x, y, z] = e.translation;
                    out.push_str(&format!(
                        "{}- {} @ ({x}, {y}, {z}){}\n",
                        "  ".repeat(depth + 1),
                        e.name,
                        if parts.is_empty() {
                            String::new()
                        } else {
                            format!(" [{}]", parts.join("; "))
                        }
                    ));
                    if depth < 64 {
                        walk(scene, db, Some(e.id), depth + 1, out);
                    }
                }
            }
            walk(&scene, &db, None, 0, &mut text);
            Ok(Output::ok(
                text,
                json!({ "ok": true, "path": path, "scene": scene }),
            ))
        }
        Command::Asset(AssetCommand::Rename {
            file,
            name,
            project,
        }) => {
            let project = project.open()?;
            let path = ProjectPath::new(&file)?;
            let new_path = ops::rename_asset(&project, &path, &name)?;
            Ok(Output::ok(
                format!("Renamed {path} to {new_path}"),
                json!({ "ok": true, "from": path, "path": new_path }),
            ))
        }
        Command::Asset(AssetCommand::Delete { file, project }) => {
            let project = project.open()?;
            let path = ProjectPath::new(&file)?;
            let db = AssetDatabase::scan(&project)?;
            let refs = db
                .get(&path)
                .and_then(|e| e.id())
                .map(|id| ops::references_to(&db, id))
                .unwrap_or_default();
            let trash = ops::delete_asset(&project, &path)?;
            let mut text = format!("Moved {path} to {}", trash.display());
            if !refs.is_empty() {
                text.push_str(&format!(
                    "\nwarning: {} scene reference(s) now point to a missing asset (see `vulpes validate`)",
                    refs.len()
                ));
            }
            Ok(Output::ok(
                text,
                json!({ "ok": true, "path": path, "trash": trash, "broken_references": refs }),
            ))
        }
        Command::Asset(AssetCommand::Refs { id, project }) => {
            let project = project.open()?;
            let id: AssetId = id.parse()?;
            let db = AssetDatabase::scan(&project)?;
            let refs = ops::references_to(&db, id);
            let text = if refs.is_empty() {
                "No scene uses this asset.".to_string()
            } else {
                refs.iter()
                    .map(|r| {
                        format!(
                            "{} ({}): entity '{}' as {}",
                            r.scene_name, r.scene, r.entity, r.role
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Output::ok(text, json!({ "ok": true, "references": refs })))
        }
        Command::Input(cmd) => cmd_input(cmd),
        Command::Asset(AssetCommand::NewId { file, project }) => {
            let project = project.open()?;
            let path = ProjectPath::new(&file)?;
            let id = ops::assign_new_id(&project, &path)?;
            Ok(Output::ok(
                format!("{path} now has id {id}"),
                json!({ "ok": true, "path": path, "id": id }),
            ))
        }
    }
}

fn cmd_input(cmd: InputCommand) -> Result<Output, CoreError> {
    use vulpes_core::input::builtin;
    use vulpes_core::{InputKey, InputMap};

    let parse_keys = |names: &[String]| -> Result<Vec<InputKey>, CoreError> {
        names.iter().map(|n| InputKey::from_name(n)).collect()
    };
    let (project, map, changed) = match cmd {
        InputCommand::Keys => {
            let names: Vec<&str> = InputKey::ALL.iter().map(|k| k.name()).collect();
            return Ok(Output::ok(
                names.join(" "),
                json!({ "ok": true, "keys": names }),
            ));
        }
        InputCommand::Show(p) => {
            let project = p.open()?;
            let map = InputMap::load(&project)?;
            (project, map, None)
        }
        InputCommand::Bind {
            action,
            keys,
            project,
        } => {
            let project = project.open()?;
            let keys = parse_keys(&keys)?;
            let mut map = InputMap::load(&project)?;
            for key in keys {
                map.bind(&action, key)?;
            }
            (project, map, Some(format!("Bound keys to '{action}'.")))
        }
        InputCommand::Unbind {
            action,
            keys,
            project,
        } => {
            let project = project.open()?;
            let keys = parse_keys(&keys)?;
            let mut map = InputMap::load(&project)?;
            if keys.is_empty() {
                map.unbind(&action, None)?;
            }
            for key in keys {
                map.unbind(&action, Some(key))?;
            }
            (project, map, Some(format!("Updated '{action}'.")))
        }
        InputCommand::Remove { action, project } => {
            let project = project.open()?;
            let mut map = InputMap::load(&project)?;
            map.remove_action(&action)?;
            (project, map, Some(format!("Removed action '{action}'.")))
        }
        InputCommand::Reset(p) => {
            let project = p.open()?;
            let mut map = InputMap::load(&project)?;
            map.reset_builtins();
            (
                project,
                map,
                Some("Restored the default bindings of the built-in actions.".to_string()),
            )
        }
    };
    if changed.is_some() {
        map.save(&project)?;
    }
    let width = map.actions.iter().map(|a| a.name.len()).max().unwrap_or(0);
    let mut text = changed.map(|m| m + "\n").unwrap_or_default();
    for action in &map.actions {
        let keys: Vec<&str> = action.keys.iter().map(|k| k.name()).collect();
        let keys = if keys.is_empty() {
            "(unbound)".to_string()
        } else {
            keys.join(", ")
        };
        let kind = if builtin(&action.name).is_some() {
            "built-in"
        } else {
            "project"
        };
        text.push_str(&format!("{:width$}  {kind:8}  {keys}\n", action.name));
    }
    for (key, names) in map.conflicts() {
        text.push_str(&format!(
            "warning: {key} triggers several actions: {}\n",
            names.join(", ")
        ));
    }
    let actions: Vec<_> = map
        .actions
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "keys": a.keys,
                "builtin": builtin(&a.name).is_some(),
                "description": builtin(&a.name).map(|b| b.description),
            })
        })
        .collect();
    Ok(Output::ok(
        text,
        json!({ "ok": true, "file": vulpes_core::input::INPUT_FILE_NAME, "actions": actions }),
    ))
}

fn cmd_new(path: &Path, name: Option<&str>) -> Result<Output, CoreError> {
    let default_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "New Project".to_string());
    let project = Project::create(path, name.unwrap_or(&default_name))?;
    Ok(Output::ok(
        format!(
            "Created project '{}' ({}) in {}",
            project.name(),
            project.id(),
            project.root().display()
        ),
        json!({
            "ok": true,
            "id": project.id(),
            "name": project.name(),
            "path": project.root(),
        }),
    ))
}

#[derive(Serialize)]
struct InfoJson<'a> {
    ok: bool,
    name: &'a str,
    id: String,
    path: &'a Path,
    format_version: u32,
    engine_version: &'a str,
    asset_count: usize,
    default_scene: Option<String>,
}

fn cmd_info(project: &Project) -> Result<Output, CoreError> {
    let db = AssetDatabase::scan(project)?;
    let m = project.manifest();
    let default_scene = m.default_scene.map(|id| {
        db.by_id(id)
            .filter(|e| e.scene().is_some())
            .map(|e| format!("{} ({id})", e.display_name()))
            .unwrap_or_else(|| format!("{id} (missing)"))
    });
    let text = format!(
        "Name:            {}\nId:              {}\nPath:            {}\nFormat version:  {} (unstable)\nCreated with:    Vulpes {}\nAssets:          {}\nDefault scene:   {}",
        m.name,
        m.id,
        project.root().display(),
        m.format_version,
        m.engine_version,
        db.len(),
        default_scene.as_deref().unwrap_or("none")
    );
    let json = serde_json::to_value(InfoJson {
        ok: true,
        name: &m.name,
        id: m.id.to_string(),
        path: project.root(),
        format_version: m.format_version,
        engine_version: &m.engine_version,
        asset_count: db.len(),
        default_scene: m.default_scene.map(|id| id.to_string()),
    })
    .unwrap_or_default();
    Ok(Output::ok(text, json))
}

fn cmd_assets(project: &Project) -> Result<Output, CoreError> {
    let db = AssetDatabase::scan(project)?;
    let mut text = String::new();
    let mut rows = Vec::new();
    for e in db.entries() {
        let id = e.id().map(|i| i.to_string());
        let status = match &e.content {
            Ok(_) => "ok".to_string(),
            Err(msg) => format!("error: {msg}"),
        };
        text.push_str(&format!(
            "{:<36}  {:<8}  {}{}\n",
            id.as_deref().unwrap_or("-"),
            e.kind,
            e.path,
            if e.content.is_err() {
                "  (unreadable)"
            } else {
                ""
            }
        ));
        rows.push(json!({
            "id": id,
            "kind": e.kind,
            "name": e.display_name(),
            "path": e.path,
            "status": status,
        }));
    }
    if db.is_empty() {
        text = "No assets yet. Create one with `vulpes material new <name>` or `vulpes mesh import <file>`."
            .to_string();
    }
    Ok(Output::ok(text, json!({ "ok": true, "assets": rows })))
}

fn cmd_validate(project: &Project) -> Result<Output, CoreError> {
    let report: ProjectReport = ops::validate_project(project)?;
    let mut text = String::new();
    for issue in &report.issues {
        text.push_str(&format_issue(issue));
        text.push('\n');
    }
    let errors = report
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    let warnings = report.issues.len() - errors;
    text.push_str(&format!(
        "{}: {} asset(s), {errors} error(s), {warnings} warning(s)",
        report.name, report.asset_count
    ));
    let code = if report.has_errors() {
        EXIT_VALIDATION_FAILED
    } else {
        0
    };
    Ok(Output {
        text,
        json: json!({
            "ok": !report.has_errors(),
            "name": report.name,
            "asset_count": report.asset_count,
            "issues": report.issues,
        }),
        code,
    })
}

fn format_issue(issue: &Issue) -> String {
    let sev = match issue.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    match &issue.file {
        Some(f) => format!("{sev}[{}] {f}: {}", issue.code, issue.message),
        None => format!("{sev}[{}] {}", issue.code, issue.message),
    }
}
