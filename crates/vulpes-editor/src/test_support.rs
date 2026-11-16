//! Test helpers: sample glTF files.

use base64::Engine;

/// A glTF 2.0 file (JSON with an embedded base64 buffer) containing a cube
/// with normals and UVs, scaled by `scale`.
pub fn cube_gltf(scale: f32) -> String {
    let mesh = vulpes_render::PreviewShape::Cube.mesh();
    let mut bin = Vec::new();
    for v in &mesh.vertices {
        for c in v.position {
            bin.extend((c * scale).to_le_bytes());
        }
    }
    let normals_offset = bin.len();
    for v in &mesh.vertices {
        for c in v.normal {
            bin.extend(c.to_le_bytes());
        }
    }
    let uv_offset = bin.len();
    for v in &mesh.vertices {
        for c in v.uv {
            bin.extend(c.to_le_bytes());
        }
    }
    let index_offset = bin.len();
    for i in &mesh.indices {
        bin.extend(i.to_le_bytes());
    }
    let n = mesh.vertices.len();
    let h = 0.8 * scale;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bin);
    format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3}}]}}],
"buffers":[{{"byteLength":{len},"uri":"data:application/octet-stream;base64,{b64}"}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pl}}},{{"buffer":0,"byteOffset":{no},"byteLength":{pl}}},
{{"buffer":0,"byteOffset":{uo},"byteLength":{ul}}},{{"buffer":0,"byteOffset":{io},"byteLength":{il}}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3","min":[-{h},-{h},-{h}],"max":[{h},{h},{h}]}},
{{"bufferView":1,"componentType":5126,"count":{n},"type":"VEC3"}},
{{"bufferView":2,"componentType":5126,"count":{n},"type":"VEC2"}},
{{"bufferView":3,"componentType":5125,"count":{ic},"type":"SCALAR"}}]}}"#,
        len = bin.len(),
        pl = n * 12,
        no = normals_offset,
        uo = uv_offset,
        ul = n * 8,
        io = index_offset,
        il = mesh.indices.len() * 4,
        ic = mesh.indices.len(),
    )
}
