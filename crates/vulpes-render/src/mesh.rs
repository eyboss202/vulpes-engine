//! Preview meshes generated in code: UV sphere, cube and plane, with
//! normals, UVs and tangents (for normal mapping).

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

/// Vertex layout shared by all preview meshes (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// Object-space position.
    pub position: [f32; 3],
    /// Unit normal.
    pub normal: [f32; 3],
    /// Texture coordinates (glTF convention: origin top-left).
    pub uv: [f32; 2],
    /// Unit tangent (xyz) and bitangent sign (w).
    pub tangent: [f32; 4],
}

/// CPU mesh data.
#[derive(Debug, Clone, Default)]
pub struct MeshData {
    /// Vertices.
    pub vertices: Vec<Vertex>,
    /// Triangle list indices (counter-clockwise front faces).
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Encodes the mesh as a self-contained glTF 2.0 file (JSON with an
    /// embedded base64 buffer): positions, normals, UVs, tangents and
    /// 32-bit indices. Used to create primitive mesh assets.
    pub fn to_gltf(&self, name: &str) -> String {
        use base64::Engine;
        let n = self.vertices.len();
        let mut bin = Vec::with_capacity(n * 48 + self.indices.len() * 4);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &self.vertices {
            for (k, c) in v.position.iter().enumerate() {
                min[k] = min[k].min(*c);
                max[k] = max[k].max(*c);
                bin.extend(c.to_le_bytes());
            }
        }
        let normal_at = bin.len();
        for v in &self.vertices {
            v.normal.iter().for_each(|c| bin.extend(c.to_le_bytes()));
        }
        let uv_at = bin.len();
        for v in &self.vertices {
            v.uv.iter().for_each(|c| bin.extend(c.to_le_bytes()));
        }
        let tangent_at = bin.len();
        for v in &self.vertices {
            v.tangent.iter().for_each(|c| bin.extend(c.to_le_bytes()));
        }
        let index_at = bin.len();
        self.indices
            .iter()
            .for_each(|i| bin.extend(i.to_le_bytes()));
        if n == 0 {
            min = [0.0; 3];
            max = [0.0; 3];
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bin);
        let name = name.replace(['"', '\\'], "");
        let view = |offset: usize, len: usize| {
            format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{len}}}"#)
        };
        format!(
            r#"{{"asset":{{"version":"2.0","generator":"Vulpes Engine"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{name}","mesh":0}}],"meshes":[{{"name":"{name}","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2,"TANGENT":3}},"indices":4}}]}}],"buffers":[{{"byteLength":{len},"uri":"data:application/octet-stream;base64,{b64}"}}],"bufferViews":[{v0},{v1},{v2},{v3},{v4}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3","min":[{min0},{min1},{min2}],"max":[{max0},{max1},{max2}]}},{{"bufferView":1,"componentType":5126,"count":{n},"type":"VEC3"}},{{"bufferView":2,"componentType":5126,"count":{n},"type":"VEC2"}},{{"bufferView":3,"componentType":5126,"count":{n},"type":"VEC4"}},{{"bufferView":4,"componentType":5125,"count":{ic},"type":"SCALAR"}}]}}"#,
            len = bin.len(),
            v0 = view(0, n * 12),
            v1 = view(normal_at, n * 12),
            v2 = view(uv_at, n * 8),
            v3 = view(tangent_at, n * 16),
            v4 = view(index_at, self.indices.len() * 4),
            min0 = min[0],
            min1 = min[1],
            min2 = min[2],
            max0 = max[0],
            max1 = max[1],
            max2 = max[2],
            ic = self.indices.len(),
        )
    }
}

/// The preview shapes Material Studio offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PreviewShape {
    #[default]
    Sphere,
    Cube,
    Plane,
}

impl PreviewShape {
    /// All shapes, for UI pickers.
    pub const ALL: [PreviewShape; 3] = [
        PreviewShape::Sphere,
        PreviewShape::Cube,
        PreviewShape::Plane,
    ];

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            PreviewShape::Sphere => "Sphere",
            PreviewShape::Cube => "Cube",
            PreviewShape::Plane => "Plane",
        }
    }

    /// Generates the mesh.
    pub fn mesh(self) -> MeshData {
        match self {
            PreviewShape::Sphere => uv_sphere(1.0, 64, 32),
            PreviewShape::Cube => cube(1.6),
            PreviewShape::Plane => plane(2.4),
        }
    }
}

fn vertex(p: Vec3, n: Vec3, uv: Vec2, t: Vec3, w: f32) -> Vertex {
    Vertex {
        position: p.to_array(),
        normal: n.to_array(),
        uv: uv.to_array(),
        tangent: [t.x, t.y, t.z, w],
    }
}

/// A UV sphere of `radius` with `segments` around and `rings` from pole to
/// pole.
pub fn uv_sphere(radius: f32, segments: u32, rings: u32) -> MeshData {
    let mut mesh = MeshData::default();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let theta = v * std::f32::consts::PI; // 0 at north pole
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let phi = u * std::f32::consts::TAU;
            let n = Vec3::new(
                theta.sin() * phi.cos(),
                theta.cos(),
                -theta.sin() * phi.sin(),
            );
            // Tangent follows increasing u (around the sphere).
            let t = Vec3::new(-phi.sin(), 0.0, -phi.cos());
            mesh.vertices
                .push(vertex(n * radius, n, Vec2::new(u, v), t, 1.0));
        }
    }
    let stride = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let a = r * stride + s;
            let b = a + stride;
            mesh.indices
                .extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    mesh
}

/// An axis-aligned cube with edge length `size`, one UV square per face.
pub fn cube(size: f32) -> MeshData {
    let h = size / 2.0;
    let mut mesh = MeshData::default();
    // (normal, tangent (u direction), bitangent (v direction, pointing down in UV space))
    let faces = [
        (Vec3::X, Vec3::NEG_Z, Vec3::NEG_Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::NEG_Y),
        (Vec3::Y, Vec3::X, Vec3::Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::Z, Vec3::X, Vec3::NEG_Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::NEG_Y),
    ];
    for (n, t, b) in faces {
        let base = mesh.vertices.len() as u32;
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let p = n * h + t * (u - 0.5) * size + b * (v - 0.5) * size;
            // Bitangent sign: glTF uses B = cross(N, T) * w.
            let w = if n.cross(t).dot(-b) > 0.0 { 1.0 } else { -1.0 };
            mesh.vertices.push(vertex(p, n, Vec2::new(u, v), t, w));
        }
        // Ensure counter-clockwise winding seen from outside.
        let p0 = Vec3::from(mesh.vertices[base as usize].position);
        let p1 = Vec3::from(mesh.vertices[base as usize + 1].position);
        let p2 = Vec3::from(mesh.vertices[base as usize + 2].position);
        if (p1 - p0).cross(p2 - p0).dot(n) > 0.0 {
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            mesh.indices
                .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    mesh
}

/// A square plane of edge `size` in the XZ plane facing +Y.
pub fn plane(size: f32) -> MeshData {
    let h = size / 2.0;
    let mut mesh = MeshData::default();
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let p = Vec3::new((u - 0.5) * 2.0 * h, 0.0, (v - 0.5) * 2.0 * h);
        mesh.vertices
            .push(vertex(p, Vec3::Y, Vec2::new(u, v), Vec3::X, 1.0));
    }
    mesh.indices.extend_from_slice(&[0, 2, 1, 0, 3, 2]);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(mesh: &MeshData) {
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        for &i in &mesh.indices {
            assert!((i as usize) < mesh.vertices.len());
        }
        for v in &mesh.vertices {
            let n = Vec3::from(v.normal);
            let t = Vec3::from_slice(&v.tangent[..3]);
            assert!((n.length() - 1.0).abs() < 1e-4);
            assert!((t.length() - 1.0).abs() < 1e-4);
            assert!(
                n.dot(t).abs() < 1e-4,
                "tangent must be orthogonal to normal"
            );
            assert!(v.tangent[3].abs() == 1.0);
        }
        // Every triangle faces outward (front faces counter-clockwise).
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
            let (pa, pb, pc) = (
                Vec3::from(a.position),
                Vec3::from(b.position),
                Vec3::from(c.position),
            );
            let face_n = (pb - pa).cross(pc - pa);
            if face_n.length() < 1e-8 {
                continue; // degenerate pole triangles
            }
            let avg_n = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
            assert!(
                face_n.dot(avg_n) > 0.0,
                "triangle winding must match normals"
            );
        }
    }

    #[test]
    fn shapes_are_well_formed() {
        for shape in PreviewShape::ALL {
            check(&shape.mesh());
        }
    }

    #[test]
    fn sphere_counts() {
        let m = uv_sphere(1.0, 8, 4);
        assert_eq!(m.vertices.len(), 9 * 5);
        assert_eq!(m.indices.len(), 8 * 4 * 6);
    }

    #[test]
    fn vertex_size_is_stable() {
        assert_eq!(std::mem::size_of::<Vertex>(), 48);
    }

    #[test]
    fn shapes_export_as_gltf_that_core_can_load() {
        for shape in PreviewShape::ALL {
            let data = shape.mesh();
            let gltf = data.to_gltf(shape.label());
            let g =
                vulpes_core::mesh::geometry_from_slice(gltf.as_bytes(), std::path::Path::new("."))
                    .unwrap();
            assert_eq!(g.vertex_count(), data.vertices.len());
            assert_eq!(g.indices, data.indices);
            assert!(g.notes.is_empty(), "{:?}", g.notes);
        }
    }
}
