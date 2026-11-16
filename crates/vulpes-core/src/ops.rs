//! High-level operations shared by every Vulpes tool (GUI and CLI alike).

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::asset::{AssetId, AssetKind};
use crate::assetdb::AssetDatabase;
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::material::Material;
use crate::mesh::{MeshAsset, SUPPORTED_MESH_EXTENSIONS, external_files, geometry_from_slice};
use crate::names::{ProjectPath, validate_file_stem};
use crate::project::{ASSETS_DIR, Project};
use crate::scene::Scene;
use crate::validate::{
    Issue, Severity, check_texture_file, validate_material, validate_mesh, validate_scene,
};

/// Default folder for new materials.
pub const MATERIALS_DIR: &str = "assets/materials";
/// Default folder for imported textures.
pub const TEXTURES_DIR: &str = "assets/textures";
/// Folder for imported meshes (one sub-folder per mesh).
pub const MESHES_DIR: &str = "assets/meshes";

/// Creates a new material asset named `name` in `folder` (default:
/// `assets/materials`). Fails if a file with that name already exists.
pub fn create_material(
    project: &Project,
    folder: Option<&ProjectPath>,
    name: &str,
) -> Result<(ProjectPath, Material)> {
    let (path, stem) = new_asset_path(project, folder, MATERIALS_DIR, name, AssetKind::Material)?;
    let material = Material::new(stem);
    material.save(&path.to_fs(project.root()))?;
    Ok((path, material))
}

/// Saves `material` to a new file in the project (Save As). The copy gets a
/// new id so that both files remain distinct assets.
pub fn save_material_as(
    project: &Project,
    material: &Material,
    folder: Option<&ProjectPath>,
    name: &str,
) -> Result<(ProjectPath, Material)> {
    let (path, created) = create_material(project, folder, name)?;
    let mut copy = material.clone();
    copy.id = created.id;
    copy.name = created.name;
    copy.save(&path.to_fs(project.root()))?;
    Ok((path, copy))
}

/// Gives the asset at `path` a fresh id (used to fix duplicated files).
pub fn assign_new_id(project: &Project, path: &ProjectPath) -> Result<AssetId> {
    let fs_path = path.to_fs(project.root());
    let kind = AssetKind::from_path(&fs_path).ok_or_else(|| CoreError::InvalidProjectPath {
        path: path.to_string(),
        reason: "not an asset file (expected *.material.toml, *.mesh.toml or *.scene.toml)"
            .to_string(),
    })?;
    let id = AssetId::new();
    match kind {
        AssetKind::Material => {
            let mut a = Material::load(&fs_path)?;
            a.id = id;
            a.save(&fs_path)?;
        }
        AssetKind::Mesh => {
            let mut a = MeshAsset::load(&fs_path)?;
            a.id = id;
            a.save(&fs_path)?;
        }
        AssetKind::Scene => {
            let mut a = Scene::load(&fs_path)?;
            a.id = id;
            a.save(&fs_path)?;
        }
    }
    Ok(id)
}

/// Default folder for new scenes.
pub const SCENES_DIR: &str = "assets/scenes";

/// The project path for a new asset file named `name` of `kind` in
/// `folder` (default `default_dir`), checking it is inside `assets/` and
/// does not exist yet. Returns the path and the validated file stem.
fn new_asset_path(
    project: &Project,
    folder: Option<&ProjectPath>,
    default_dir: &str,
    name: &str,
    kind: AssetKind,
) -> Result<(ProjectPath, String)> {
    let stem = validate_file_stem(name)?;
    let folder = match folder {
        Some(f) => f.clone(),
        None => ProjectPath::new(default_dir)?,
    };
    if !folder.as_str().starts_with(ASSETS_DIR) {
        return Err(CoreError::InvalidProjectPath {
            path: folder.to_string(),
            reason: format!("assets must be inside the '{ASSETS_DIR}' folder"),
        });
    }
    let path = ProjectPath::new(&format!("{folder}/{stem}{}", kind.file_suffix()))?;
    if path.to_fs(project.root()).exists() {
        return Err(CoreError::InvalidName {
            name: name.to_string(),
            reason: format!("'{path}' already exists; choose another name"),
        });
    }
    Ok((path, stem))
}

/// Creates a new scene (containing a sun light) named `name` in `folder`
/// (default: `assets/scenes`).
pub fn create_scene(
    project: &Project,
    folder: Option<&ProjectPath>,
    name: &str,
) -> Result<(ProjectPath, Scene)> {
    let (path, stem) = new_asset_path(project, folder, SCENES_DIR, name, AssetKind::Scene)?;
    let scene = Scene::new(stem);
    scene.save(&path.to_fs(project.root()))?;
    Ok((path, scene))
}

/// Saves `scene` to a new file (Save As) with a new asset id. Entity ids
/// are kept: they only need to be unique within a scene.
pub fn save_scene_as(
    project: &Project,
    scene: &Scene,
    folder: Option<&ProjectPath>,
    name: &str,
) -> Result<(ProjectPath, Scene)> {
    let (path, stem) = new_asset_path(project, folder, SCENES_DIR, name, AssetKind::Scene)?;
    let mut copy = scene.clone();
    copy.id = AssetId::new();
    copy.name = stem;
    copy.save(&path.to_fs(project.root()))?;
    Ok((path, copy))
}

/// Finds the file of the scene with `id`.
pub fn find_scene(project: &Project, id: AssetId) -> Result<(ProjectPath, Scene)> {
    let db = AssetDatabase::scan(project)?;
    let entry = db
        .by_id(id)
        .ok_or(CoreError::AssetNotFound { id: id.to_string() })?;
    let scene = entry
        .scene()
        .cloned()
        .ok_or_else(|| CoreError::WrongAssetKind {
            path: entry.path.to_fs(project.root()),
            expected: "scene",
            found: entry.kind.to_string(),
        })?;
    Ok((entry.path.clone(), scene))
}

/// Finds the file of the material with `id`.
pub fn find_material(project: &Project, id: AssetId) -> Result<(ProjectPath, Material)> {
    let db = AssetDatabase::scan(project)?;
    let entry = db
        .by_id(id)
        .ok_or(CoreError::AssetNotFound { id: id.to_string() })?;
    let material = entry
        .material()
        .cloned()
        .ok_or_else(|| CoreError::WrongAssetKind {
            path: entry.path.to_fs(project.root()),
            expected: "material",
            found: entry.kind.to_string(),
        })?;
    Ok((entry.path.clone(), material))
}

/// Brings an image into the project so it can be used as a texture.
///
/// If `source` is already inside the project, its project path is returned
/// unchanged. Otherwise it is copied into `assets/textures/` (with a numeric
/// suffix if the name is taken). The image must be a decodable PNG or JPEG.
pub fn import_texture(project: &Project, source: &Path) -> Result<ProjectPath> {
    let root = project
        .root()
        .canonicalize()
        .unwrap_or(project.root().to_path_buf());
    let source_abs = source
        .canonicalize()
        .map_err(|e| CoreError::io("open", source, e))?;
    if let Ok(inside) = ProjectPath::from_fs(&root, &source_abs) {
        check_texture_file(&root, &inside).map_err(|message| CoreError::InvalidImage {
            path: source.to_path_buf(),
            message,
        })?;
        return Ok(inside);
    }

    let file_name = source_abs
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "texture.png".to_string());
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), e.to_string()),
        None => (file_name.clone(), String::new()),
    };
    let bytes = fs::read(&source_abs).map_err(|e| CoreError::io("read", source, e))?;
    let format = image::guess_format(&bytes).map_err(|e| CoreError::InvalidImage {
        path: source.to_path_buf(),
        message: e.to_string(),
    })?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err(CoreError::InvalidImage {
            path: source.to_path_buf(),
            message: format!("the file is {format:?}"),
        });
    }
    image::load_from_memory(&bytes).map_err(|e| CoreError::InvalidImage {
        path: source.to_path_buf(),
        message: e.to_string(),
    })?;

    let safe_stem = validate_file_stem(&stem).unwrap_or_else(|_| "texture".to_string());
    let ext = if ext.is_empty() {
        match format {
            image::ImageFormat::Jpeg => "jpg".to_string(),
            _ => "png".to_string(),
        }
    } else {
        ext.to_ascii_lowercase()
    };
    for n in 0.. {
        let name = if n == 0 {
            format!("{safe_stem}.{ext}")
        } else {
            format!("{safe_stem}-{n}.{ext}")
        };
        let dest = ProjectPath::new(&format!("{TEXTURES_DIR}/{name}"))?;
        let dest_fs = dest.to_fs(project.root());
        if !dest_fs.exists() {
            atomic_write(&dest_fs, &bytes)?;
            tracing::info!(%dest, "imported texture");
            return Ok(dest);
        }
    }
    unreachable!("the loop above always returns")
}

/// Imports a glTF 2.0 file (`.glb` or `.gltf`) as a mesh asset (ADR 0011):
/// copies it (and the buffer files a `.gltf` references) into
/// `assets/meshes/<Name>/` and writes `<Name>.mesh.toml` there. The file is
/// loaded first, so broken files are rejected before anything is copied.
/// `name` defaults to the file name without extension.
pub fn import_mesh(
    project: &Project,
    source: &Path,
    name: Option<&str>,
) -> Result<(ProjectPath, MeshAsset)> {
    let invalid = |message: String| CoreError::InvalidMesh {
        path: source.to_path_buf(),
        message,
    };
    let ext = source
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !SUPPORTED_MESH_EXTENSIONS.contains(&ext.as_str()) {
        return Err(invalid(
            "only glTF 2.0 files (.glb, .gltf) are supported".to_string(),
        ));
    }
    let bytes = fs::read(source).map_err(|e| CoreError::io("read", source, e))?;
    let base = source.parent().unwrap_or(Path::new("."));
    geometry_from_slice(&bytes, base).map_err(invalid)?;
    let extra = external_files(&bytes).map_err(invalid)?;

    let file_stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Mesh".to_string());
    let mut files = Vec::new();
    for rel in extra {
        let from = base.join(&rel);
        let data = fs::read(&from).map_err(|e| CoreError::io("read", &from, e))?;
        files.push((rel, data));
    }
    write_mesh_asset(
        project,
        name.map(str::trim).unwrap_or(&file_stem),
        &ext,
        &bytes,
        &files,
    )
}

/// Local bounding box (min, max) of mesh `id`, read from its glTF source.
pub fn mesh_bounds(
    project_root: &Path,
    db: &AssetDatabase,
    id: AssetId,
) -> std::result::Result<([f32; 3], [f32; 3]), String> {
    let entry = db
        .mesh(id)
        .ok_or_else(|| format!("mesh {id} is not in the project"))?;
    let mesh = entry.mesh().expect("filtered to meshes");
    let path = mesh.source_path(project_root, &entry.path)?;
    let geometry =
        crate::mesh::load_geometry(&path).map_err(|e| format!("mesh '{}': {e}", mesh.name))?;
    if geometry.vertex_count() == 0 {
        return Err(format!("mesh '{}' has no vertices", mesh.name));
    }
    Ok(geometry.bounds)
}

/// Creates a mesh asset named `name` from a self-contained glTF file in
/// memory (e.g. a generated primitive). Fails if the data does not load or
/// needs external buffer files.
pub fn create_mesh_from_gltf(
    project: &Project,
    name: &str,
    gltf: &[u8],
) -> Result<(ProjectPath, MeshAsset)> {
    let invalid = |message: String| CoreError::InvalidMesh {
        path: Path::new(name).to_path_buf(),
        message,
    };
    geometry_from_slice(gltf, Path::new(".")).map_err(invalid)?;
    if !external_files(gltf).map_err(invalid)?.is_empty() {
        return Err(invalid(
            "the glTF data refers to external files".to_string(),
        ));
    }
    let ext = if gltf.starts_with(b"glTF") {
        "glb"
    } else {
        "gltf"
    };
    write_mesh_asset(project, name, ext, gltf, &[])
}

/// Writes `assets/meshes/<Name>/` with the glTF file, its extra files and
/// the descriptor. The folder gets a numeric suffix if the name is taken.
fn write_mesh_asset(
    project: &Project,
    name: &str,
    ext: &str,
    bytes: &[u8],
    extra: &[(std::path::PathBuf, Vec<u8>)],
) -> Result<(ProjectPath, MeshAsset)> {
    let stem = validate_file_stem(name)?;
    let mut folder = None;
    for n in 0..1000 {
        let candidate = if n == 0 {
            stem.clone()
        } else {
            format!("{stem}-{n}")
        };
        let path = ProjectPath::new(&format!("{MESHES_DIR}/{candidate}"))?;
        if !path.to_fs(project.root()).exists() {
            folder = Some((candidate, path));
            break;
        }
    }
    let (folder_name, folder) = folder.ok_or_else(|| CoreError::InvalidName {
        name: stem.clone(),
        reason: "too many meshes with this name".to_string(),
    })?;
    let dir = folder.to_fs(project.root());
    fs::create_dir_all(&dir).map_err(|e| CoreError::io("create directory", &dir, e))?;

    let source_name = format!("{folder_name}.{ext}");
    atomic_write(&dir.join(&source_name), bytes)?;
    for (rel, data) in extra {
        let to = dir.join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| CoreError::io("create directory", parent, e))?;
        }
        atomic_write(&to, data)?;
    }
    let mesh = MeshAsset::new(name.trim(), source_name);
    let descriptor = ProjectPath::new(&format!(
        "{folder}/{folder_name}{}",
        AssetKind::Mesh.file_suffix()
    ))?;
    mesh.save(&descriptor.to_fs(project.root()))?;
    tracing::info!(%descriptor, id = %mesh.id, "created mesh asset");
    Ok((descriptor, mesh))
}

/// Folder (in the project's derived data) where deleted assets are moved.
pub const TRASH_DIR: &str = "trash";

/// Where an asset is used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reference {
    /// The scene using it.
    pub scene: ProjectPath,
    /// The scene's name.
    pub scene_name: String,
    /// The entity using it.
    pub entity: String,
    /// `mesh` or `material`.
    pub role: &'static str,
}

/// Every scene entity that uses the asset `id` as its mesh or material.
pub fn references_to(db: &AssetDatabase, id: AssetId) -> Vec<Reference> {
    db.entries()
        .filter_map(|e| Some((e, e.scene()?)))
        .flat_map(|(e, scene)| scene_references(scene, &e.path, id))
        .collect()
}

/// The entities of one scene that use the asset `id`.
pub fn scene_references(scene: &Scene, path: &ProjectPath, id: AssetId) -> Vec<Reference> {
    let mut out = Vec::new();
    for e in &scene.entities {
        let Some(r) = &e.mesh_renderer else { continue };
        for (role, used) in [("mesh", Some(r.mesh)), ("material", r.material)] {
            if used == Some(id) {
                out.push(Reference {
                    scene: path.clone(),
                    scene_name: scene.name.clone(),
                    entity: e.name.clone(),
                    role,
                });
            }
        }
    }
    out
}

/// Fails if another program (or this one) holds the asset's lock.
fn ensure_unlocked(project: &Project, id: AssetId, name: &str) -> Result<()> {
    if let Some(info) = crate::lock::current_lock(project.root(), id)? {
        return Err(CoreError::InvalidName {
            name: name.to_string(),
            reason: format!(
                "it is open in {} (process {}); close it there first",
                info.application, info.pid
            ),
        });
    }
    Ok(())
}

fn asset_id_at(project: &Project, path: &ProjectPath) -> Result<(AssetKind, AssetId, String)> {
    let fs_path = path.to_fs(project.root());
    let kind = AssetKind::from_path(&fs_path).ok_or_else(|| CoreError::InvalidProjectPath {
        path: path.to_string(),
        reason: "not an asset file".to_string(),
    })?;
    let (id, name) = match kind {
        AssetKind::Material => {
            let a = Material::load(&fs_path)?;
            (a.id, a.name)
        }
        AssetKind::Mesh => {
            let a = MeshAsset::load(&fs_path)?;
            (a.id, a.name)
        }
        AssetKind::Scene => {
            let a = Scene::load(&fs_path)?;
            (a.id, a.name)
        }
    };
    Ok((kind, id, name))
}

/// Whether `descriptor` is a mesh in its own folder named after it (as
/// `import_mesh` creates them): `assets/meshes/<Stem>/<Stem>.mesh.toml`.
fn own_mesh_folder(descriptor: &ProjectPath) -> Option<(String, String)> {
    let (folder, file) = descriptor.as_str().rsplit_once('/')?;
    let stem = file.strip_suffix(AssetKind::Mesh.file_suffix())?;
    let (_, folder_name) = folder.rsplit_once('/')?;
    (folder_name == stem).then(|| (folder.to_string(), stem.to_string()))
}

/// Renames an asset: its file (and, for meshes imported by Vulpes, its
/// folder) and its display name. The UUID is kept, so references stay
/// valid. Returns the new project path.
pub fn rename_asset(project: &Project, path: &ProjectPath, new_name: &str) -> Result<ProjectPath> {
    let (kind, id, old_name) = asset_id_at(project, path)?;
    ensure_unlocked(project, id, &old_name)?;
    let stem = validate_file_stem(new_name)?;
    let root = project.root();
    let (dir, _) = path
        .as_str()
        .rsplit_once('/')
        .unwrap_or(("", path.as_str()));
    let mut dir = dir.to_string();

    // A mesh in its own folder: rename the folder too.
    if kind == AssetKind::Mesh
        && let Some((folder, _)) = own_mesh_folder(path)
    {
        let parent = folder.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let new_folder = ProjectPath::new(&format!("{parent}/{stem}"))?;
        if new_folder.as_str() != folder {
            let to = new_folder.to_fs(root);
            if to.exists() {
                return Err(CoreError::InvalidName {
                    name: new_name.to_string(),
                    reason: format!("'{new_folder}' already exists; choose another name"),
                });
            }
            let from = ProjectPath::new(&folder)?.to_fs(root);
            fs::rename(&from, &to).map_err(|e| CoreError::io("rename", &from, e))?;
            dir = new_folder.to_string();
        }
    }
    let old_file = path.file_name().to_string();
    let current = ProjectPath::new(&format!("{dir}/{old_file}"))?;
    let target = ProjectPath::new(&format!("{dir}/{stem}{}", kind.file_suffix()))?;
    if target != current && target.to_fs(root).exists() {
        return Err(CoreError::InvalidName {
            name: new_name.to_string(),
            reason: format!("'{target}' already exists; choose another name"),
        });
    }
    let cur_fs = current.to_fs(root);
    let new_fs = target.to_fs(root);
    // Write the renamed asset first, then remove the old file.
    match kind {
        AssetKind::Material => {
            let mut a = Material::load(&cur_fs)?;
            a.name = stem.clone();
            a.save(&new_fs)?;
        }
        AssetKind::Mesh => {
            let mut a = MeshAsset::load(&cur_fs)?;
            a.name = stem.clone();
            a.save(&new_fs)?;
        }
        AssetKind::Scene => {
            let mut a = Scene::load(&cur_fs)?;
            a.name = stem.clone();
            a.save(&new_fs)?;
        }
    }
    if new_fs != cur_fs {
        fs::remove_file(&cur_fs).map_err(|e| CoreError::io("remove", &cur_fs, e))?;
    }
    tracing::info!(%id, from = %path, to = %target, "renamed asset");
    Ok(target)
}

/// Deletes an asset by moving it into `.vulpes/trash/` (with a timestamp),
/// so it can be restored by moving it back. Meshes in their own folder
/// move with the folder. Returns where it went.
pub fn delete_asset(project: &Project, path: &ProjectPath) -> Result<std::path::PathBuf> {
    let (kind, id, name) = asset_id_at(project, path)?;
    ensure_unlocked(project, id, &name)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let trash = project
        .derived_dir()
        .join(TRASH_DIR)
        .join(format!("{stamp}-{id}"));
    fs::create_dir_all(&trash).map_err(|e| CoreError::io("create directory", &trash, e))?;
    let (from, name_in_trash) = match (kind, own_mesh_folder(path)) {
        (AssetKind::Mesh, Some((folder, stem))) => {
            (ProjectPath::new(&folder)?.to_fs(project.root()), stem)
        }
        _ => (path.to_fs(project.root()), path.file_name().to_string()),
    };
    let to = trash.join(&name_in_trash);
    fs::rename(&from, &to).map_err(|e| CoreError::io("move to trash", &from, e))?;
    tracing::info!(%id, %path, trash = %to.display(), "deleted asset (moved to trash)");
    Ok(to)
}

/// Result of validating a whole project.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectReport {
    /// Project display name.
    pub name: String,
    /// Number of asset files found.
    pub asset_count: usize,
    /// Every issue found, errors first.
    pub issues: Vec<Issue>,
}

impl ProjectReport {
    /// Whether any error was found.
    pub fn has_errors(&self) -> bool {
        crate::validate::has_errors(&self.issues)
    }
}

/// Validates the project: every asset file and every texture reference.
pub fn validate_project(project: &Project) -> Result<ProjectReport> {
    let db = AssetDatabase::scan(project)?;
    let mut issues = db.issues();
    for entry in db.entries() {
        if let Some(material) = entry.material() {
            for mut issue in validate_material(material, project.root()) {
                issue.file.get_or_insert_with(|| entry.path.to_string());
                issue.asset.get_or_insert(material.id);
                issues.push(issue);
            }
        }
        if let Some(scene) = entry.scene() {
            for mut issue in validate_scene(scene, &db) {
                issue.file.get_or_insert_with(|| entry.path.to_string());
                issue.asset.get_or_insert(scene.id);
                issues.push(issue);
            }
        }
        if let Some(mesh) = entry.mesh() {
            for mut issue in validate_mesh(mesh, &entry.path, project.root()) {
                issue.file.get_or_insert_with(|| entry.path.to_string());
                issue.asset.get_or_insert(mesh.id);
                issues.push(issue);
            }
        }
    }
    issues.extend(crate::input::validate_input(project));
    if let Some(id) = project.manifest().default_scene
        && db.by_id(id).is_none_or(|e| e.scene().is_none())
    {
        issues.push(
            Issue::warning(
                "project-default-scene-missing",
                "the project's default scene does not exist any more; choose another one in the Editor's Project panel",
            )
            .in_file(crate::project::MANIFEST_FILE_NAME),
        );
    }
    issues.sort_by_key(|i| std::cmp::Reverse(i.severity == Severity::Error));
    Ok(ProjectReport {
        name: project.name().to_string(),
        asset_count: db.len(),
        issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tests::{triangle_bin, triangle_glb, triangle_gltf_with_uri};

    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("proj"), "Ops").unwrap();
        (dir, p)
    }

    fn png(path: &Path) {
        image::RgbImage::from_pixel(1, 1, image::Rgb([1, 2, 3]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn create_material_and_find_it() {
        let (_d, p) = project();
        let (path, m) = create_material(&p, None, "Red Brick").unwrap();
        assert_eq!(path.as_str(), "assets/materials/Red Brick.material.toml");
        let (found_path, found) = find_material(&p, m.id).unwrap();
        assert_eq!(found_path, path);
        assert_eq!(found, m);
        assert!(
            create_material(&p, None, "Red Brick").is_err(),
            "duplicate name"
        );
        assert!(create_material(&p, None, "a/b").is_err());
        let outside = ProjectPath::new("elsewhere").unwrap();
        assert!(create_material(&p, Some(&outside), "X").is_err());
        assert!(matches!(
            find_material(&p, AssetId::new()),
            Err(CoreError::AssetNotFound { .. })
        ));
    }

    #[test]
    fn save_as_creates_a_distinct_asset() {
        let (_d, p) = project();
        let (_, mut m) = create_material(&p, None, "A").unwrap();
        m.roughness_factor = 0.1;
        let (path, copy) = save_material_as(&p, &m, None, "B").unwrap();
        assert_ne!(copy.id, m.id);
        assert_eq!(copy.name, "B");
        assert_eq!(copy.roughness_factor, 0.1);
        assert_eq!(Material::load(&path.to_fs(p.root())).unwrap(), copy);
    }

    #[test]
    fn import_texture_copies_or_reuses() {
        let (d, p) = project();
        let outside = d.path().join("brick.png");
        png(&outside);
        let first = import_texture(&p, &outside).unwrap();
        assert_eq!(first.as_str(), "assets/textures/brick.png");
        let second = import_texture(&p, &outside).unwrap();
        assert_eq!(second.as_str(), "assets/textures/brick-1.png");
        // Already inside the project: reused, not copied.
        let again = import_texture(&p, &first.to_fs(p.root())).unwrap();
        assert_eq!(again, first);

        let not_image = d.path().join("notes.png");
        fs::write(&not_image, b"hello").unwrap();
        assert!(matches!(
            import_texture(&p, &not_image),
            Err(CoreError::InvalidImage { .. })
        ));
    }

    #[test]
    fn validate_project_collects_issues() {
        let (_d, p) = project();
        let (path, mut m) = create_material(&p, None, "M").unwrap();
        assert!(!validate_project(&p).unwrap().has_errors());
        m.base_color_texture = Some(ProjectPath::new("assets/textures/gone.png").unwrap());
        m.save(&path.to_fs(p.root())).unwrap();
        let report = validate_project(&p).unwrap();
        assert!(report.has_errors());
        assert_eq!(report.asset_count, 1);
        assert_eq!(report.issues[0].code, "texture-invalid");
    }

    #[test]
    fn assign_new_id_fixes_duplicates() {
        let (_d, p) = project();
        let (path, m) = create_material(&p, None, "Orig").unwrap();
        let copy = ProjectPath::new("assets/materials/Copy.material.toml").unwrap();
        fs::copy(path.to_fs(p.root()), copy.to_fs(p.root())).unwrap();
        assert!(validate_project(&p).unwrap().has_errors());
        let new_id = assign_new_id(&p, &copy).unwrap();
        assert_ne!(new_id, m.id);
        assert!(!validate_project(&p).unwrap().has_errors());
    }

    #[test]
    fn import_mesh_glb_and_gltf_with_external_buffer() {
        let (dir, p) = project();
        let glb = dir.path().join("Crate.glb");
        fs::write(&glb, triangle_glb()).unwrap();
        let (path, mesh) = import_mesh(&p, &glb, None).unwrap();
        assert_eq!(path.as_str(), "assets/meshes/Crate/Crate.mesh.toml");
        assert_eq!(mesh.source, "Crate.glb");
        assert!(p.root().join("assets/meshes/Crate/Crate.glb").is_file());

        // Same name again: a numbered folder.
        let (path2, _) = import_mesh(&p, &glb, None).unwrap();
        assert_eq!(path2.as_str(), "assets/meshes/Crate-1/Crate-1.mesh.toml");

        // .gltf with an external buffer in a sub-folder.
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("bin")).unwrap();
        fs::write(src.join("bin/tri data.bin"), triangle_bin()).unwrap();
        fs::write(
            src.join("Tri.gltf"),
            triangle_gltf_with_uri("bin/tri%20data.bin"),
        )
        .unwrap();
        let (path3, m3) = import_mesh(&p, &src.join("Tri.gltf"), Some("Triangle")).unwrap();
        assert_eq!(m3.name, "Triangle");
        assert!(
            p.root()
                .join("assets/meshes/Triangle/bin/tri data.bin")
                .is_file()
        );

        let db = AssetDatabase::scan(&p).unwrap();
        assert_eq!(db.len(), 3);
        assert!(db.mesh(m3.id).is_some());
        assert_eq!(db.get(&path3).unwrap().display_name(), "Triangle");
        let report = validate_project(&p).unwrap();
        assert!(report.issues.is_empty(), "{:?}", report.issues);

        // Removing the source is reported with the mesh id.
        fs::remove_file(p.root().join("assets/meshes/Triangle/Triangle.gltf")).unwrap();
        let report = validate_project(&p).unwrap();
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].code, "mesh-source-missing");
        assert_eq!(report.issues[0].asset, Some(m3.id));
    }

    #[test]
    fn import_mesh_rejects_bad_files_without_copying() {
        let (dir, p) = project();
        let bad = dir.path().join("Bad.glb");
        fs::write(&bad, b"nope").unwrap();
        assert!(matches!(
            import_mesh(&p, &bad, None),
            Err(CoreError::InvalidMesh { .. })
        ));
        let obj = dir.path().join("x.obj");
        fs::write(&obj, b"v 0 0 0").unwrap();
        assert!(import_mesh(&p, &obj, None).is_err());
        assert!(!p.root().join(MESHES_DIR).exists());
    }

    #[test]
    fn scenes_are_created_found_validated_and_reidentified() {
        let (dir, p) = project();
        let (mat_path, mat) = create_material(&p, None, "Paint").unwrap();
        let glb = dir.path().join("Crate.glb");
        fs::write(&glb, triangle_glb()).unwrap();
        let (_, mesh) = import_mesh(&p, &glb, None).unwrap();
        let (path, mut scene) = create_scene(&p, None, "Main").unwrap();
        assert_eq!(path.as_str(), "assets/scenes/Main.scene.toml");
        assert!(create_scene(&p, None, "Main").is_err(), "exists");

        let e = scene.add_entity("Crate", None);
        scene.entity_mut(e).unwrap().mesh_renderer = Some(crate::scene::MeshRenderer {
            mesh: mesh.id,
            material: Some(mat.id),
        });
        scene.save(&path.to_fs(p.root())).unwrap();
        assert_eq!(find_scene(&p, scene.id).unwrap().1, scene);
        assert!(validate_project(&p).unwrap().issues.is_empty());

        // Broken references: mesh used as material, missing mesh.
        scene.entity_mut(e).unwrap().mesh_renderer = Some(crate::scene::MeshRenderer {
            mesh: AssetId::new(),
            material: Some(mesh.id),
        });
        scene.save(&path.to_fs(p.root())).unwrap();
        let codes: Vec<_> = validate_project(&p)
            .unwrap()
            .issues
            .iter()
            .map(|i| i.code)
            .collect();
        assert!(codes.contains(&"scene-missing-mesh"), "{codes:?}");
        assert!(codes.contains(&"scene-wrong-kind"), "{codes:?}");

        // new-id works for every kind.
        let old = scene.id;
        assert_ne!(assign_new_id(&p, &path).unwrap(), old);
        assert_ne!(assign_new_id(&p, &mat_path).unwrap(), mat.id);

        let (copy_path, copy) = save_scene_as(&p, &scene, None, "Main Copy").unwrap();
        assert_eq!(copy_path.as_str(), "assets/scenes/Main Copy.scene.toml");
        assert_eq!(copy.entities.len(), scene.entities.len());
    }

    #[test]
    fn create_mesh_from_memory() {
        let (_dir, p) = project();
        let (path, mesh) = create_mesh_from_gltf(&p, "Triangle", &triangle_glb()).unwrap();
        assert_eq!(path.as_str(), "assets/meshes/Triangle/Triangle.mesh.toml");
        assert_eq!(mesh.source, "Triangle.glb");
        let external = triangle_gltf_with_uri("tri.bin");
        assert!(create_mesh_from_gltf(&p, "X", external.as_bytes()).is_err());
        assert!(create_mesh_from_gltf(&p, "Y", b"junk").is_err());
        assert!(validate_project(&p).unwrap().issues.is_empty());

        let db = AssetDatabase::scan(&p).unwrap();
        let (lo, hi) = mesh_bounds(p.root(), &db, mesh.id).unwrap();
        assert!(lo.iter().zip(hi).all(|(a, b)| *a <= b), "{lo:?} {hi:?}");
        assert!(mesh_bounds(p.root(), &db, AssetId::new()).is_err());
    }

    #[test]
    fn missing_default_scene_is_a_warning() {
        let (_dir, mut p) = project();
        let (_, scene) = create_scene(&p, None, "Main").unwrap();
        p.set_default_scene(Some(scene.id)).unwrap();
        assert!(validate_project(&p).unwrap().issues.is_empty());
        p.set_default_scene(Some(AssetId::new())).unwrap();
        let report = validate_project(&p).unwrap();
        assert_eq!(report.issues[0].code, "project-default-scene-missing");
        assert!(!report.has_errors());
    }

    #[test]
    fn rename_keeps_ids_and_moves_mesh_folders() {
        let (dir, p) = project();
        let glb = dir.path().join("Crate.glb");
        fs::write(&glb, triangle_glb()).unwrap();
        let (mesh_path, mesh) = import_mesh(&p, &glb, None).unwrap();
        let (mat_path, mat) = create_material(&p, None, "Paint").unwrap();
        let (scene_path, mut scene) = create_scene(&p, None, "Main").unwrap();
        let e = scene.add_entity("Box", None);
        scene.entity_mut(e).unwrap().mesh_renderer = Some(crate::scene::MeshRenderer {
            mesh: mesh.id,
            material: Some(mat.id),
        });
        scene.save(&scene_path.to_fs(p.root())).unwrap();

        let new_mesh = rename_asset(&p, &mesh_path, "Box").unwrap();
        assert_eq!(new_mesh.as_str(), "assets/meshes/Box/Box.mesh.toml");
        assert!(!p.root().join("assets/meshes/Crate").exists());
        let new_mat = rename_asset(&p, &mat_path, "Red Paint").unwrap();
        assert_eq!(new_mat.as_str(), "assets/materials/Red Paint.material.toml");
        assert!(
            rename_asset(&p, &new_mat, "Red Paint").is_ok(),
            "same name is fine"
        );
        create_material(&p, None, "Taken").unwrap();
        assert!(rename_asset(&p, &new_mat, "Taken").is_err());

        let db = AssetDatabase::scan(&p).unwrap();
        assert_eq!(db.by_id(mesh.id).unwrap().display_name(), "Box");
        assert_eq!(db.by_id(mat.id).unwrap().display_name(), "Red Paint");
        assert!(
            validate_project(&p).unwrap().issues.is_empty(),
            "references still valid"
        );
        let refs = references_to(&db, mat.id);
        assert_eq!(refs.len(), 1);
        assert_eq!((refs[0].entity.as_str(), refs[0].role), ("Box", "material"));
        assert_eq!(references_to(&db, mesh.id)[0].role, "mesh");
    }

    #[test]
    fn delete_moves_to_trash_and_refuses_locked_assets() {
        let (dir, p) = project();
        let glb = dir.path().join("Crate.glb");
        fs::write(&glb, triangle_glb()).unwrap();
        let (mesh_path, _) = import_mesh(&p, &glb, None).unwrap();
        let (mat_path, mat) = create_material(&p, None, "Paint").unwrap();

        let lock =
            match crate::lock::AssetLock::acquire(p.root(), mat.id, "Material Studio").unwrap() {
                crate::lock::LockOutcome::Acquired(l) => l,
                _ => panic!(),
            };
        let err = delete_asset(&p, &mat_path).unwrap_err().to_string();
        assert!(err.contains("Material Studio"), "{err}");
        assert!(rename_asset(&p, &mat_path, "X").is_err());
        drop(lock);

        let trashed = delete_asset(&p, &mat_path).unwrap();
        assert!(trashed.is_file());
        assert!(!mat_path.to_fs(p.root()).exists());
        let trashed_mesh = delete_asset(&p, &mesh_path).unwrap();
        assert!(trashed_mesh.join("Crate.glb").is_file(), "the folder moves");
        assert!(AssetDatabase::scan(&p).unwrap().is_empty());
    }
}
