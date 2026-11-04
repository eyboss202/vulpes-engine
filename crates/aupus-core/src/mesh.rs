//! Mesh assets (ADR 0011): a TOML descriptor (`*.mesh.toml`, the asset
//! with the UUID) pointing at a glTF 2.0 file in the same folder, and the
//! loading of that file into one merged triangle geometry.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use base64::Engine;
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::asset::{AssetId, AssetKind, CURRENT_FORMAT_VERSION};
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::names::ProjectPath;
use crate::project::check_format_version;

/// File extensions accepted as mesh sources.
pub const SUPPORTED_MESH_EXTENSIONS: &[&str] = &["glb", "gltf"];

/// Largest number of vertices a merged mesh may have.
pub const MAX_VERTICES: usize = 16_000_000;

fn mesh_kind() -> AssetKind {
    AssetKind::Mesh
}

/// A mesh asset descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshAsset {
    /// Asset format version.
    pub format_version: u32,
    /// Stable asset id.
    pub id: AssetId,
    /// Asset kind; always `mesh`.
    #[serde(default = "mesh_kind")]
    pub kind: AssetKind,
    /// Display name.
    pub name: String,
    /// The glTF file, relative to the descriptor's folder (`/`-separated,
    /// never leaving that folder).
    pub source: String,
}

impl MeshAsset {
    /// A new descriptor with a fresh id.
    pub fn new(name: impl Into<String>, source: impl Into<String>) -> Self {
        MeshAsset {
            format_version: CURRENT_FORMAT_VERSION,
            id: AssetId::new(),
            kind: AssetKind::Mesh,
            name: name.into(),
            source: source.into(),
        }
    }

    /// Parses a descriptor from TOML text. `path` is used for messages.
    pub fn from_toml(path: &Path, text: &str) -> Result<MeshAsset> {
        check_format_version(path, text)?;
        let mesh: MeshAsset = toml::from_str(text).map_err(|e| CoreError::Parse {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if mesh.kind != AssetKind::Mesh {
            return Err(CoreError::WrongAssetKind {
                path: path.to_path_buf(),
                expected: "mesh",
                found: mesh.kind.to_string(),
            });
        }
        Ok(mesh)
    }

    /// Serializes to TOML.
    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| CoreError::Serialize {
            what: "mesh",
            message: e.to_string(),
        })
    }

    /// Loads a descriptor file.
    pub fn load(path: &Path) -> Result<MeshAsset> {
        let text = fs::read_to_string(path).map_err(|e| CoreError::io("read", path, e))?;
        MeshAsset::from_toml(path, &text)
    }

    /// Saves atomically.
    pub fn save(&self, path: &Path) -> Result<()> {
        atomic_write(path, self.to_toml()?.as_bytes())
    }

    /// Absolute path of the glTF source, given the descriptor's project
    /// path. Fails if `source` is absolute or leaves the descriptor folder.
    pub fn source_path(
        &self,
        project_root: &Path,
        descriptor: &ProjectPath,
    ) -> Result<PathBuf, String> {
        let dir = descriptor
            .to_fs(project_root)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| project_root.to_path_buf());
        let rel = safe_relative(&self.source).ok_or_else(|| {
            format!(
                "source '{}' must be a file name or a relative path inside the mesh folder",
                self.source
            )
        })?;
        Ok(dir.join(rel))
    }
}

/// Converts a `/`-separated relative path into a `PathBuf`, refusing
/// absolute paths and `..`.
fn safe_relative(path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') {
        return None;
    }
    let p = Path::new(path);
    p.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| p.to_path_buf())
}

/// Triangle geometry ready for rendering: one vertex stream, counter-
/// clockwise front faces, glTF axes (metres, +Y up).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshGeometry {
    /// Positions.
    pub positions: Vec<[f32; 3]>,
    /// Unit normals.
    pub normals: Vec<[f32; 3]>,
    /// First texture coordinate set (zero when the file has none).
    pub uvs: Vec<[f32; 2]>,
    /// Unit tangents (xyz) with bitangent sign (w).
    pub tangents: Vec<[f32; 4]>,
    /// Triangle list.
    pub indices: Vec<u32>,
    /// Axis-aligned bounds (min, max).
    pub bounds: ([f32; 3], [f32; 3]),
    /// Parts of the file that were ignored (other primitive modes, …).
    pub notes: Vec<String>,
}

impl MeshGeometry {
    /// Number of vertices.
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    fn update_bounds(&mut self) {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for p in &self.positions {
            min = min.min(Vec3::from(*p));
            max = max.max(Vec3::from(*p));
        }
        if self.positions.is_empty() {
            min = Vec3::ZERO;
            max = Vec3::ZERO;
        }
        self.bounds = (min.to_array(), max.to_array());
    }
}

/// One primitive's data before merging.
struct Part {
    positions: Vec<Vec3>,
    normals: Option<Vec<Vec3>>,
    uvs: Option<Vec<Vec2>>,
    tangents: Option<Vec<Vec4>>,
    indices: Vec<u32>,
}

/// Loads the glTF file at `path` into one merged geometry. Relative buffer
/// files are resolved next to `path` and may not leave its folder.
pub fn load_geometry(path: &Path) -> Result<MeshGeometry, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    geometry_from_slice(&bytes, base)
}

/// Like [`load_geometry`], from bytes (`base` resolves relative buffers).
pub fn geometry_from_slice(bytes: &[u8], base: &Path) -> Result<MeshGeometry, String> {
    let gltf =
        gltf::Gltf::from_slice(bytes).map_err(|e| format!("not a valid glTF 2.0 file: {e}"))?;
    let buffers = load_buffers(&gltf.document, gltf.blob.as_deref(), base)?;

    // Roots: the default scene, the first scene, or every node that is not
    // a child of another node.
    let roots: Vec<gltf::Node<'_>> = match gltf
        .document
        .default_scene()
        .or_else(|| gltf.document.scenes().next())
    {
        Some(scene) => scene.nodes().collect(),
        None => {
            let children: HashSet<usize> = gltf
                .document
                .nodes()
                .flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>())
                .collect();
            gltf.document
                .nodes()
                .filter(|n| !children.contains(&n.index()))
                .collect()
        }
    };

    let mut geometry = MeshGeometry::default();
    let mut stack: Vec<(gltf::Node<'_>, Mat4, usize)> =
        roots.into_iter().map(|n| (n, Mat4::IDENTITY, 0)).collect();
    while let Some((node, parent, depth)) = stack.pop() {
        if depth > 256 {
            return Err("the node hierarchy is too deep (cycle?)".to_string());
        }
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        if let Some(mesh) = node.mesh() {
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    geometry.notes.push(format!(
                        "skipped a {:?} primitive in mesh '{}' (only triangles are supported)",
                        primitive.mode(),
                        mesh.name().unwrap_or("unnamed")
                    ));
                    continue;
                }
                let reader = primitive.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
                let Some(positions) = reader.read_positions() else {
                    geometry
                        .notes
                        .push("skipped a primitive without positions".to_string());
                    continue;
                };
                let positions: Vec<Vec3> = positions.map(Vec3::from).collect();
                let count = positions.len();
                let indices: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..count as u32).collect(),
                };
                if indices.iter().any(|&i| i as usize >= count) {
                    return Err("an index points past the end of its vertex data".to_string());
                }
                let part = Part {
                    positions,
                    normals: reader
                        .read_normals()
                        .map(|n| n.map(Vec3::from).collect())
                        .filter(|n: &Vec<Vec3>| n.len() == count),
                    uvs: reader
                        .read_tex_coords(0)
                        .map(|t| t.into_f32().map(Vec2::from).collect())
                        .filter(|t: &Vec<Vec2>| t.len() == count),
                    tangents: reader
                        .read_tangents()
                        .map(|t| t.map(Vec4::from).collect())
                        .filter(|t: &Vec<Vec4>| t.len() == count),
                    indices: indices[..indices.len() / 3 * 3].to_vec(),
                };
                append(&mut geometry, part, world)?;
            }
            if mesh.weights().is_some() || node.skin().is_some() {
                geometry
                    .notes
                    .push("skins and morph targets are ignored".to_string());
            }
        }
        for child in node.children() {
            stack.push((child, world, depth + 1));
        }
    }
    if gltf.document.animations().next().is_some() {
        geometry.notes.push("animations are ignored".to_string());
    }
    if geometry.indices.is_empty() {
        return Err("the file contains no triangle meshes".to_string());
    }
    geometry.update_bounds();
    Ok(geometry)
}

fn load_buffers(
    doc: &gltf::Document,
    blob: Option<&[u8]>,
    base: &Path,
) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    for buffer in doc.buffers() {
        let data = match buffer.source() {
            gltf::buffer::Source::Bin => blob.ok_or("the GLB file has no binary chunk")?.to_vec(),
            gltf::buffer::Source::Uri(uri) => read_uri(uri, base)?,
        };
        if data.len() < buffer.length() {
            return Err(format!(
                "buffer {} is {} bytes, expected at least {}",
                buffer.index(),
                data.len(),
                buffer.length()
            ));
        }
        out.push(data);
    }
    Ok(out)
}

fn read_uri(uri: &str, base: &Path) -> Result<Vec<u8>, String> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let (_, payload) = rest
            .split_once(";base64,")
            .ok_or("only base64 data URIs are supported")?;
        return base64::engine::general_purpose::STANDARD
            .decode(payload)
            .map_err(|e| format!("invalid base64 data URI: {e}"));
    }
    let rel = buffer_file(uri)?;
    let path = base.join(&rel);
    fs::read(&path).map_err(|e| format!("cannot read buffer file '{}': {e}", rel.display()))
}

/// The relative file a non-data buffer URI names (percent-decoded), if it
/// stays inside the glTF file's folder.
pub fn buffer_file(uri: &str) -> Result<PathBuf, String> {
    if uri.contains("://") {
        return Err(format!("buffer '{uri}' is not a local file"));
    }
    let decoded = percent_decode(uri);
    safe_relative(&decoded)
        .ok_or_else(|| format!("buffer '{uri}' must be a relative path inside the mesh folder"))
}

fn percent_decode(s: &str) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn append(geometry: &mut MeshGeometry, part: Part, world: Mat4) -> Result<(), String> {
    let Part {
        mut positions,
        mut normals,
        mut uvs,
        mut tangents,
        mut indices,
    } = part;

    // glTF: missing normals mean flat shading → unweld and use face normals.
    if normals.is_none() {
        positions = indices.iter().map(|&i| positions[i as usize]).collect();
        uvs = uvs.map(|u| indices.iter().map(|&i| u[i as usize]).collect());
        tangents = tangents.map(|t| indices.iter().map(|&i| t[i as usize]).collect());
        let mut n = vec![Vec3::Y; positions.len()];
        for tri in (0..positions.len()).step_by(3) {
            let face = (positions[tri + 1] - positions[tri])
                .cross(positions[tri + 2] - positions[tri])
                .normalize_or(Vec3::Y);
            n[tri..tri + 3].fill(face);
        }
        normals = Some(n);
        indices = (0..positions.len() as u32).collect();
    }
    let normals = normals.unwrap_or_default();
    let uvs = uvs.unwrap_or_else(|| vec![Vec2::ZERO; positions.len()]);
    let tangents =
        tangents.unwrap_or_else(|| generate_tangents(&positions, &normals, &uvs, &indices));

    let normal_matrix = Mat3::from_mat4(world).inverse().transpose();
    let linear = Mat3::from_mat4(world);
    let mirrored = linear.determinant() < 0.0;

    let offset = geometry.positions.len();
    if offset + positions.len() > MAX_VERTICES {
        return Err(format!(
            "the mesh has more than {MAX_VERTICES} vertices, which is not supported"
        ));
    }
    for i in 0..positions.len() {
        geometry
            .positions
            .push(world.transform_point3(positions[i]).to_array());
        geometry.normals.push(
            (normal_matrix * normals[i])
                .normalize_or(Vec3::Y)
                .to_array(),
        );
        geometry.uvs.push(uvs[i].to_array());
        let t = (linear * tangents[i].truncate()).normalize_or(Vec3::X);
        let w = if tangents[i].w < 0.0 { -1.0 } else { 1.0 };
        geometry.tangents.push([t.x, t.y, t.z, w]);
    }
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let o = offset as u32;
        if mirrored {
            geometry.indices.extend([a + o, c + o, b + o]);
        } else {
            geometry.indices.extend([a + o, b + o, c + o]);
        }
    }
    Ok(())
}

/// Per-vertex tangents from UVs (accumulated over triangles, then
/// orthogonalized against the normal).
fn generate_tangents(
    positions: &[Vec3],
    normals: &[Vec3],
    uvs: &[Vec2],
    indices: &[u32],
) -> Vec<Vec4> {
    let mut tan = vec![Vec3::ZERO; positions.len()];
    let mut bit = vec![Vec3::ZERO; positions.len()];
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let [a, b, c] = [a as usize, b as usize, c as usize];
        let e1 = positions[b] - positions[a];
        let e2 = positions[c] - positions[a];
        let d1 = uvs[b] - uvs[a];
        let d2 = uvs[c] - uvs[a];
        let det = d1.x * d2.y - d2.x * d1.y;
        if det.abs() < 1e-12 {
            continue;
        }
        let r = 1.0 / det;
        let t = (e1 * d2.y - e2 * d1.y) * r;
        let bt = (e2 * d1.x - e1 * d2.x) * r;
        for v in [a, b, c] {
            tan[v] += t;
            bit[v] += bt;
        }
    }
    (0..positions.len())
        .map(|i| {
            let n = normals[i];
            let mut t = tan[i] - n * n.dot(tan[i]);
            if t.length_squared() < 1e-12 {
                // No usable UVs: any vector perpendicular to the normal.
                t = n.any_orthonormal_vector();
            }
            let t = t.normalize();
            let w = if n.cross(t).dot(bit[i]) < 0.0 {
                -1.0
            } else {
                1.0
            };
            t.extend(w)
        })
        .collect()
}

/// Relative files (buffers) a `.gltf` file needs next to it, for copying on
/// import. GLB files with an embedded binary chunk need none.
pub fn external_files(bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    let gltf =
        gltf::Gltf::from_slice(bytes).map_err(|e| format!("not a valid glTF 2.0 file: {e}"))?;
    let mut files = Vec::new();
    for buffer in gltf.document.buffers() {
        if let gltf::buffer::Source::Uri(uri) = buffer.source()
            && !uri.starts_with("data:")
        {
            files.push(buffer_file(uri)?);
        }
    }
    Ok(files)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal glTF with one triangle (positions only, so normals are
    /// generated) under a node translated by +2 on X, as JSON with a
    /// base64 data URI buffer.
    pub(crate) fn triangle_gltf() -> String {
        let b64 = base64::engine::general_purpose::STANDARD.encode(triangle_bin());
        triangle_gltf_with_uri(&format!("data:application/octet-stream;base64,{b64}"))
    }

    /// The triangle's 36-byte position buffer.
    pub(crate) fn triangle_bin() -> Vec<u8> {
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        positions.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    /// The triangle glTF with its buffer at `uri`.
    pub(crate) fn triangle_gltf_with_uri(uri: &str) -> String {
        format!(
            r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [{{"mesh": 0, "translation": [2.0, 0.0, 0.0]}}],
  "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}}}]}}],
  "buffers": [{{"byteLength": 36, "uri": "{uri}"}}],
  "bufferViews": [{{"buffer": 0, "byteLength": 36}}],
  "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                  "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]}}]
}}"#
        )
    }

    /// The same triangle as a GLB (binary) file.
    pub(crate) fn triangle_glb() -> Vec<u8> {
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let bin: Vec<u8> = positions.iter().flat_map(|f| f.to_le_bytes()).collect();
        let mut json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}]}"#.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::new();
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(&json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(&bin);
        out
    }

    #[test]
    fn descriptor_round_trip_and_kind_check() {
        let m = MeshAsset::new("Crate", "Crate.glb");
        let text = m.to_toml().unwrap();
        assert_eq!(MeshAsset::from_toml(Path::new("x"), &text).unwrap(), m);
        let wrong = text.replace("kind = \"mesh\"", "kind = \"material\"");
        assert!(matches!(
            MeshAsset::from_toml(Path::new("x"), &wrong),
            Err(CoreError::WrongAssetKind { .. })
        ));
    }

    #[test]
    fn source_paths_cannot_escape() {
        let d = ProjectPath::new("assets/meshes/Crate/Crate.mesh.toml").unwrap();
        let root = Path::new("/p");
        for bad in ["../x.glb", "/etc/x.glb", "a/../../x.glb", "", "a\\b.glb"] {
            assert!(
                MeshAsset::new("x", bad).source_path(root, &d).is_err(),
                "{bad}"
            );
        }
        assert_eq!(
            MeshAsset::new("x", "sub/Crate.glb")
                .source_path(root, &d)
                .unwrap(),
            Path::new("/p/assets/meshes/Crate/sub/Crate.glb")
        );
    }

    #[test]
    fn loads_gltf_with_node_transform_and_flat_normals() {
        let g = geometry_from_slice(triangle_gltf().as_bytes(), Path::new(".")).unwrap();
        assert_eq!(g.vertex_count(), 3);
        assert_eq!(g.triangle_count(), 1);
        assert_eq!(g.bounds, ([2.0, 0.0, 0.0], [3.0, 1.0, 0.0]));
        for n in &g.normals {
            assert_eq!(*n, [0.0, 0.0, 1.0], "counter-clockwise → +Z");
        }
        for t in &g.tangents {
            assert!((Vec3::new(t[0], t[1], t[2]).length() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn loads_glb() {
        let g = geometry_from_slice(&triangle_glb(), Path::new(".")).unwrap();
        assert_eq!(g.triangle_count(), 1);
        assert_eq!(g.bounds, ([0.0, 0.0, 0.0], [1.0, 1.0, 0.0]));
    }

    #[test]
    fn mirrored_nodes_keep_front_faces() {
        let gltf = triangle_gltf().replace(
            r#""translation": [2.0, 0.0, 0.0]"#,
            r#""scale": [-1.0, 1.0, 1.0]"#,
        );
        let g = geometry_from_slice(gltf.as_bytes(), Path::new(".")).unwrap();
        let p: Vec<Vec3> = g
            .indices
            .iter()
            .map(|&i| Vec3::from(g.positions[i as usize]))
            .collect();
        let face = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        assert!(face.dot(Vec3::from(g.normals[0])) > 0.99);
    }

    #[test]
    fn reports_bad_files() {
        assert!(geometry_from_slice(b"not gltf", Path::new(".")).is_err());
        let no_mesh = r#"{"asset":{"version":"2.0"},"nodes":[{}]}"#;
        let err = geometry_from_slice(no_mesh.as_bytes(), Path::new(".")).unwrap_err();
        assert!(err.contains("no triangle"), "{err}");
        let external = triangle_gltf_with_uri("../outside.bin");
        let err = geometry_from_slice(external.as_bytes(), Path::new(".")).unwrap_err();
        assert!(err.contains("inside the mesh folder"), "{err}");
    }

    #[test]
    fn percent_decoding_and_external_files() {
        assert_eq!(percent_decode("a%20b.bin"), "a b.bin");
        assert_eq!(percent_decode("100%"), "100%");
        let gltf = triangle_gltf();
        assert!(external_files(gltf.as_bytes()).unwrap().is_empty());
        assert_eq!(
            external_files(triangle_gltf_with_uri("my%20data.bin").as_bytes()).unwrap(),
            vec![PathBuf::from("my data.bin")]
        );
        assert_eq!(percent_decode("%C3%A9%"), "é%");
        assert!(external_files(&triangle_glb()).unwrap().is_empty());
    }
}
