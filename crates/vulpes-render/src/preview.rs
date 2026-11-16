//! The material preview renderer.
//!
//! [`PreviewRenderer`] owns pipelines, meshes and default textures. A
//! [`GpuMaterial`] holds one material's uniform buffer and textures; factor
//! edits only rewrite the uniform ([`PreviewRenderer::update_factors`]),
//! texture changes rebuild the `GpuMaterial`. [`PreviewTarget`] is an
//! offscreen color + depth target that the UI displays as an image.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3, Vec4};
use image::RgbaImage;
use vulpes_core::{AlphaMode, Material, MeshGeometry, TextureSlot};
use wgpu::util::DeviceExt;

use crate::camera::{Camera, OrbitCamera};
use crate::mesh::{MeshData, PreviewShape, Vertex};
use crate::textures::{MaterialTextures, mip_chain};

/// Color format of preview targets (sRGB: the shader writes linear color).
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Format of [`PreviewTarget::display_view`].
pub const DISPLAY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Multisample count of preview/scene renders (4× is guaranteed by WebGPU
/// for these formats).
pub const MSAA_SAMPLES: u32 = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GlobalsUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    light_color: [f32; 4],
    sky_color: [f32; 4],
    ground_color: [f32; 4],
    background_top: [f32; 4],
    background_bottom: [f32; 4],
    light_view_proj: [[f32; 4]; 4],
    shadow: [f32; 4],
    grid: [f32; 4],
    punctual: [PunctualUniform; MAX_PUNCTUAL_LIGHTS],
    punctual_info: [f32; 4],
    horizon_color: [f32; 4],
    inv_view_proj: [[f32; 4]; 4],
    sky_bg: [f32; 4],
    horizon_bg: [f32; 4],
    ground_bg: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
struct PunctualUniform {
    position_range: [f32; 4],
    color_kind: [f32; 4],
    direction_cos: [f32; 4],
    extra: [f32; 4],
}

/// Point and spot lights per render (more are ignored).
pub const MAX_PUNCTUAL_LIGHTS: usize = 8;

/// A point or spot light in world space.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PunctualLight {
    /// Position.
    pub position: Vec3,
    /// Spot: unit direction the light shines in.
    pub direction: Vec3,
    /// Linear colour × intensity.
    pub color: Vec3,
    /// Distance where the light reaches zero.
    pub range: f32,
    /// Spot cone (inner, outer) half-angles in radians; `None` = point.
    pub spot: Option<(f32, f32)>,
}

/// Lines on each side of the camera within the grid radius (cap).
const GRID_HALF_LINES: i32 = 30;

/// Grid spacing, centre and visible radius for a camera at `eye`: spacing
/// is a power of ten suited to the camera's height; lines fade out within
/// a radius proportional to that height, so distant lines do not crowd.
pub fn grid_layout(eye: Vec3) -> (f32, Vec3, f32) {
    let h = eye.y.abs().max(0.05);
    let spacing = 10f32.powf((h * 0.5).log10().floor());
    let snap = spacing * 10.0;
    let center = Vec3::new(
        (eye.x / snap).round() * snap,
        0.0,
        (eye.z / snap).round() * snap,
    );
    let radius = (h * 6.0).min(GRID_HALF_LINES as f32 * spacing);
    (spacing, center, radius)
}

/// Size of the shadow map (square).
pub const SHADOW_MAP_SIZE: u32 = 2048;

/// The light's view-projection for shadows: an orthographic box around
/// the sphere (`center`, `radius`), seen from the direction `towards_light`.
pub fn shadow_view_proj(towards_light: Vec3, center: Vec3, radius: f32) -> Mat4 {
    use glam::camera::rh::{proj::directx, view};
    let dir = towards_light.normalize_or(Vec3::Y);
    let r = radius.max(1e-3);
    let up = if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let view = view::look_at_mat4(center + dir * r * 2.0, center, up);
    directx::orthographic(-r, r, -r, r, r * 0.01, r * 4.0) * view
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ObjectUniform {
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
}

impl ObjectUniform {
    fn new(model: Mat4) -> Self {
        let n = Mat3::from_mat4(model).inverse().transpose();
        ObjectUniform {
            model: model.to_cols_array_2d(),
            normal_matrix: Mat4::from_mat3(n).to_cols_array_2d(),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct MaterialUniform {
    base_color: [f32; 4],
    emissive: [f32; 4],
    params: [f32; 4],
    alpha: [f32; 4],
}

impl MaterialUniform {
    fn from_material(m: &Material) -> Self {
        let mode = match m.alpha_mode {
            AlphaMode::Opaque => 0.0,
            AlphaMode::Mask => 1.0,
            AlphaMode::Blend => 2.0,
        };
        // Sanitize so invalid (not yet validated) values cannot produce NaNs.
        let unit = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let pos = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        MaterialUniform {
            base_color: m.base_color_factor.map(unit),
            emissive: [
                pos(m.emissive_factor[0]),
                pos(m.emissive_factor[1]),
                pos(m.emissive_factor[2]),
                0.0,
            ],
            params: [
                unit(m.metallic_factor),
                unit(m.roughness_factor),
                if m.normal_scale.is_finite() {
                    m.normal_scale
                } else {
                    1.0
                },
                unit(m.occlusion_strength),
            ],
            alpha: [mode, unit(m.alpha_cutoff), 0.0, 0.0],
        }
    }
}

/// Lighting of the preview scene: one directional light plus hemispherical
/// ambient light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    /// Direction *towards* the light.
    pub light_direction: Vec3,
    /// Linear color × intensity.
    pub light_color: Vec3,
    /// Ambient light from above (linear).
    pub sky: Vec3,
    /// Ambient light from below (linear).
    pub ground: Vec3,
    /// Ambient light from the horizon (linear).
    pub horizon: Vec3,
    /// Sky (up, horizon, down) drawn as the background instead of the
    /// theme gradient.
    pub sky_background: Option<[Vec3; 3]>,
    /// Whether the light casts shadows (scenes; previews of a single
    /// object do not).
    pub shadows: bool,
    /// Point and spot lights (the first `punctual_count` are used).
    pub punctual: [PunctualLight; MAX_PUNCTUAL_LIGHTS],
    /// Number of valid entries in `punctual`.
    pub punctual_count: usize,
    /// Brightness multiplier applied before tone mapping (scene exposure:
    /// 2^EV); also scales the sky background. 1 leaves the image unchanged.
    pub exposure: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting {
            // Key light from the upper left of the default camera view.
            light_direction: Vec3::new(-0.35, 0.8, 0.5).normalize(),
            light_color: Vec3::new(2.3, 2.25, 2.15),
            sky: Vec3::new(0.20, 0.23, 0.29),
            ground: Vec3::new(0.06, 0.055, 0.05),
            // Halfway between sky and ground: the same as a two-colour
            // gradient.
            horizon: Vec3::new(0.13, 0.1425, 0.17),
            sky_background: None,
            shadows: false,
            punctual: [PunctualLight::default(); MAX_PUNCTUAL_LIGHTS],
            punctual_count: 0,
            exposure: 1.0,
        }
    }
}

/// Offscreen color + depth target.
#[derive(Debug)]
pub struct PreviewTarget {
    /// Color texture (sampled by the UI, copied by readback).
    pub color: wgpu::Texture,
    /// View of `color` used as the render attachment (sRGB-encoding).
    pub color_view: wgpu::TextureView,
    /// Non-sRGB view of the same bytes, for UI toolkits that expect
    /// gamma-encoded textures (egui does).
    pub display_view: wgpu::TextureView,
    /// Multisampled colour attachment, resolved into `color`.
    msaa_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    size: (u32, u32),
}

impl PreviewTarget {
    /// Creates a target of `width` × `height` pixels (at least 1×1).
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let size = (width.max(1), height.max(1));
        let extent = wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vulpes-preview-color"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[DISPLAY_FORMAT],
        });
        let msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vulpes-preview-msaa"),
            size: extent,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vulpes-preview-depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        PreviewTarget {
            color_view: color.create_view(&wgpu::TextureViewDescriptor::default()),
            display_view: color.create_view(&wgpu::TextureViewDescriptor {
                format: Some(DISPLAY_FORMAT),
                ..Default::default()
            }),
            msaa_view: msaa.create_view(&wgpu::TextureViewDescriptor::default()),
            depth_view: depth.create_view(&wgpu::TextureViewDescriptor::default()),
            color,
            size,
        }
    }

    /// Size in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}

/// Geometry uploaded to the GPU.
#[derive(Debug)]
pub struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    /// Axis-aligned bounds of the vertex positions (min, max).
    pub bounds: (Vec3, Vec3),
}

impl GpuMesh {
    /// Number of triangles drawn for the mesh.
    pub fn triangle_count(&self) -> u32 {
        self.count / 3
    }

    /// A model transform that centres the mesh at the origin and scales it
    /// to fit a sphere of `radius` (for previews of arbitrary meshes).
    pub fn fit_transform(&self, radius: f32) -> Mat4 {
        let (min, max) = self.bounds;
        let center = (min + max) * 0.5;
        let extent = (max - min).length() * 0.5;
        let scale = if extent > 1e-6 { radius / extent } else { 1.0 };
        Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-center)
    }
}

/// What a preview shows.
#[derive(Debug, Clone, Copy)]
pub enum PreviewObject<'a> {
    /// One of the built-in shapes, at its natural size.
    Shape(PreviewShape),
    /// An uploaded mesh, centred and scaled to fit the view.
    Mesh(&'a GpuMesh),
}

impl From<PreviewShape> for PreviewObject<'_> {
    fn from(shape: PreviewShape) -> Self {
        PreviewObject::Shape(shape)
    }
}

impl<'a> From<&'a GpuMesh> for PreviewObject<'a> {
    fn from(mesh: &'a GpuMesh) -> Self {
        PreviewObject::Mesh(mesh)
    }
}

fn upload_mesh_data(device: &wgpu::Device, data: &MeshData) -> GpuMesh {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for v in &data.vertices {
        min = min.min(Vec3::from(v.position));
        max = max.max(Vec3::from(v.position));
    }
    if data.vertices.is_empty() {
        (min, max) = (Vec3::ZERO, Vec3::ZERO);
    }
    GpuMesh {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vulpes-mesh-vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vulpes-mesh-indices"),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
        count: data.indices.len() as u32,
        bounds: (min, max),
    }
}

/// Converts core geometry into the renderer's vertex layout.
pub fn mesh_data_from_geometry(g: &MeshGeometry) -> MeshData {
    MeshData {
        vertices: (0..g.positions.len())
            .map(|i| Vertex {
                position: g.positions[i],
                normal: g.normals[i],
                uv: g.uvs[i],
                tangent: g.tangents[i],
            })
            .collect(),
        indices: g.indices.clone(),
    }
}

/// A material uploaded to the GPU.
#[derive(Debug)]
pub struct GpuMaterial {
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    alpha_mode: AlphaMode,
    double_sided: bool,
}

impl GpuMaterial {
    /// Objects with this material are drawn into the shadow map (blended,
    /// transparent materials are not).
    pub fn casts_shadow(&self) -> bool {
        self.alpha_mode != AlphaMode::Blend
    }
}

/// Renders material previews.
pub struct PreviewRenderer {
    globals: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    object_layout: wgpu::BindGroupLayout,
    object_stride: u64,
    shadow_view: wgpu::TextureView,
    shadow_light: wgpu::Buffer,
    shadow_light_bind_group: wgpu::BindGroup,
    shadow_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    objects: std::sync::Mutex<ObjectBuffer>,
    material_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    background: wgpu::RenderPipeline,
    /// Indexed by `[blend as usize][double_sided as usize]`.
    pipelines: [[wgpu::RenderPipeline; 2]; 2],
    meshes: [GpuMesh; 3],
    /// Fallback 1×1 textures: white (sRGB), white (linear), flat normal.
    white_srgb: wgpu::TextureView,
    white_linear: wgpu::TextureView,
    flat_normal: wgpu::TextureView,
    /// Lighting used for every render.
    pub lighting: Lighting,
}

impl std::fmt::Debug for PreviewRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewRenderer").finish_non_exhaustive()
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &RgbaImage,
    srgb: bool,
    label: &str,
) -> wgpu::TextureView {
    let levels = mip_chain(image);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: image.width(),
            height: image.height(),
            depth_or_array_layers: 1,
        },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, img) in levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            img.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * img.width()),
                rows_per_image: Some(img.height()),
            },
            wgpu::Extent3d {
                width: img.width(),
                height: img.height(),
                depth_or_array_layers: 1,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl PreviewRenderer {
    /// Creates the renderer on `device`.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vulpes-preview-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vulpes-globals-layout"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vulpes-shadow-map"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vulpes-shadow-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vulpes-material-layout"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(2),
                texture_entry(3),
                texture_entry(4),
                texture_entry(5),
                texture_entry(6),
            ],
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vulpes-globals"),
            size: std::mem::size_of::<GlobalsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vulpes-globals-bg"),
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        let object_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vulpes-object-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ObjectUniform>() as u64
                    ),
                },
                count: None,
            }],
        });
        let align = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(1);
        let object_stride = (std::mem::size_of::<ObjectUniform>() as u64).div_ceil(align) * align;
        let objects = ObjectBuffer::new(device, &object_layout, object_stride, 64);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vulpes-preview-layout"),
            bind_group_layouts: &[
                Some(&globals_layout),
                Some(&material_layout),
                Some(&object_layout),
            ],
            immediate_size: 0,
        });
        // Shadow pass: light matrix (group 0) and object transforms (group 1).
        let shadow_light_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("vulpes-shadow-light-layout"),
                entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX)],
            });
        let shadow_light = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vulpes-shadow-light"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vulpes-shadow-light-bg"),
            layout: &shadow_light_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: shadow_light.as_entire_binding(),
            }],
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vulpes-shadow-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vulpes-shadow-layout"),
            bind_group_layouts: &[Some(&shadow_light_layout), Some(&object_layout)],
            immediate_size: 0,
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vulpes-shadow-pipeline"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let bg_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vulpes-background-layout"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });

        let make_pipeline = |blend: bool, double_sided: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("vulpes-preview-pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: if double_sided {
                        None
                    } else {
                        Some(wgpu::Face::Back)
                    },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(!blend),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: MSAA_SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = [
            [make_pipeline(false, false), make_pipeline(false, true)],
            [make_pipeline(true, false), make_pipeline(true, true)],
        ];
        let background = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vulpes-background-pipeline"),
            layout: Some(&bg_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_background"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_background"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vulpes-grid-pipeline"),
            layout: Some(&bg_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_grid"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_grid"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vulpes-material-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let mesh = |shape: PreviewShape| upload_mesh_data(device, &shape.mesh());
        let one = |rgba: [u8; 4]| RgbaImage::from_pixel(1, 1, image::Rgba(rgba));

        PreviewRenderer {
            white_srgb: upload_texture(device, queue, &one([255; 4]), true, "vulpes-white-srgb"),
            white_linear: upload_texture(device, queue, &one([255; 4]), false, "vulpes-white"),
            flat_normal: upload_texture(
                device,
                queue,
                &one([128, 128, 255, 255]),
                false,
                "vulpes-flat-normal",
            ),
            globals,
            globals_bind_group,
            object_layout,
            object_stride,
            shadow_view,
            shadow_light,
            shadow_light_bind_group,
            shadow_pipeline,
            grid_pipeline,
            objects: std::sync::Mutex::new(objects),
            material_layout,
            sampler,
            background,
            pipelines,
            meshes: [
                mesh(PreviewShape::Sphere),
                mesh(PreviewShape::Cube),
                mesh(PreviewShape::Plane),
            ],
            lighting: Lighting::default(),
        }
    }

    /// Uploads mesh geometry (e.g. an imported glTF mesh).
    pub fn upload_mesh(&self, device: &wgpu::Device, geometry: &MeshGeometry) -> GpuMesh {
        upload_mesh_data(device, &mesh_data_from_geometry(geometry))
    }

    /// Uploads `material` with the decoded `textures`. Slots without an
    /// image use neutral defaults (white, or a flat normal).
    pub fn create_material(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material: &Material,
        textures: &MaterialTextures,
    ) -> GpuMaterial {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vulpes-material-uniform"),
            contents: bytemuck::bytes_of(&MaterialUniform::from_material(material)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let view = |slot: TextureSlot| -> wgpu::TextureView {
            match textures.get(slot) {
                Some(img) => upload_texture(device, queue, img, slot.is_srgb(), slot.field_name()),
                None => match slot {
                    TextureSlot::Normal => self.flat_normal.clone(),
                    s if s.is_srgb() => self.white_srgb.clone(),
                    _ => self.white_linear.clone(),
                },
            }
        };
        let views = TextureSlot::ALL.map(view);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vulpes-material-bg"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&views[2]),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&views[3]),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&views[4]),
                },
            ],
        });
        GpuMaterial {
            uniform,
            bind_group,
            alpha_mode: material.alpha_mode,
            double_sided: material.double_sided,
        }
    }

    /// Updates factors, alpha mode and double-sidedness without reuploading
    /// textures.
    pub fn update_factors(&self, queue: &wgpu::Queue, gpu: &mut GpuMaterial, material: &Material) {
        queue.write_buffer(
            &gpu.uniform,
            0,
            bytemuck::bytes_of(&MaterialUniform::from_material(material)),
        );
        gpu.alpha_mode = material.alpha_mode;
        gpu.double_sided = material.double_sided;
    }

    /// Records the preview render of `object` (a built-in shape or an
    /// uploaded mesh) into `encoder`, lit by [`PreviewRenderer::lighting`].
    pub fn render<'a>(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &PreviewTarget,
        material: &GpuMaterial,
        object: impl Into<PreviewObject<'a>>,
        camera: &OrbitCamera,
    ) {
        let (mesh, model) = match object.into() {
            PreviewObject::Shape(shape) => (self.shape_mesh(shape), Mat4::IDENTITY),
            PreviewObject::Mesh(mesh) => (mesh, mesh.fit_transform(1.2)),
        };
        let item = DrawItem {
            mesh,
            material,
            model,
        };
        self.draw(
            None,
            queue,
            encoder,
            target,
            &[item],
            camera,
            &self.lighting,
            false,
        );
    }

    /// The GPU mesh of a built-in shape.
    pub fn shape_mesh(&self, shape: PreviewShape) -> &GpuMesh {
        &self.meshes[match shape {
            PreviewShape::Sphere => 0,
            PreviewShape::Cube => 1,
            PreviewShape::Plane => 2,
        }]
    }

    /// Records a render of many objects (a scene) into `encoder`. Opaque
    /// and masked objects are drawn first, then blended ones from back to
    /// front.
    #[allow(clippy::too_many_arguments)]
    pub fn render_items(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &PreviewTarget,
        items: &[DrawItem<'_>],
        camera: &dyn Camera,
        lighting: &Lighting,
        grid: bool,
    ) {
        self.draw(
            Some(device),
            queue,
            encoder,
            target,
            items,
            camera,
            lighting,
            grid,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        device: Option<&wgpu::Device>,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &PreviewTarget,
        items: &[DrawItem<'_>],
        camera: &dyn Camera,
        l: &Lighting,
        grid: bool,
    ) {
        let grid_layout = grid.then(|| grid_layout(camera.eye()));

        let (w, h) = target.size();
        let eye = camera.eye();
        let linear = |r: f32, g: f32, b: f32| Vec4::new(r, g, b, 1.0);
        // Shadows: fit the light's box around everything drawn.
        let casters: Vec<usize> = (0..items.len())
            .filter(|&i| items[i].material.casts_shadow())
            .collect();
        let shadow = if l.shadows && !casters.is_empty() {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for item in items {
                let (a, b) = item.mesh.bounds;
                for i in 0..8 {
                    let c = Vec3::new(
                        if i & 1 == 0 { a.x } else { b.x },
                        if i & 2 == 0 { a.y } else { b.y },
                        if i & 4 == 0 { a.z } else { b.z },
                    );
                    let p = item.model.transform_point3(c);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            let radius = (hi - lo).length() * 0.5;
            (lo.is_finite() && hi.is_finite() && radius > 1e-4).then(|| {
                (
                    shadow_view_proj(l.light_direction, (lo + hi) * 0.5, radius),
                    radius,
                )
            })
        } else {
            None
        };
        let globals = GlobalsUniform {
            view_proj: camera.view_proj(w as f32 / h as f32).to_cols_array_2d(),
            camera_pos: eye.extend(1.0).to_array(),
            light_dir: l
                .light_direction
                .normalize_or(Vec3::Y)
                .extend(0.0)
                .to_array(),
            light_color: l.light_color.extend(0.0).to_array(),
            sky_color: l.sky.extend(0.0).to_array(),
            ground_color: l.ground.extend(0.0).to_array(),
            // Linear values of the theme's navy/graphite background.
            background_top: linear(0.010, 0.016, 0.030).to_array(),
            background_bottom: linear(0.028, 0.033, 0.045).to_array(),
            light_view_proj: shadow
                .map(|(m, _)| m)
                .unwrap_or(Mat4::IDENTITY)
                .to_cols_array_2d(),
            shadow: match shadow {
                Some((_, radius)) => {
                    let texel_world = 2.0 * radius / SHADOW_MAP_SIZE as f32;
                    [1.0, 0.0005, texel_world * 1.5, 1.0 / SHADOW_MAP_SIZE as f32]
                }
                None => [0.0; 4],
            },
            punctual: {
                let mut out = [PunctualUniform::default(); MAX_PUNCTUAL_LIGHTS];
                for (u, p) in out
                    .iter_mut()
                    .zip(&l.punctual[..l.punctual_count.min(MAX_PUNCTUAL_LIGHTS)])
                {
                    let (inner, outer) = p.spot.unwrap_or((0.0, 0.0));
                    *u = PunctualUniform {
                        position_range: p.position.extend(p.range.max(1e-3)).to_array(),
                        color_kind: p
                            .color
                            .extend(if p.spot.is_some() { 1.0 } else { 0.0 })
                            .to_array(),
                        direction_cos: p
                            .direction
                            .normalize_or(Vec3::NEG_Z)
                            .extend(outer.cos())
                            .to_array(),
                        extra: [inner.cos(), 0.0, 0.0, 0.0],
                    };
                }
                out
            },
            punctual_info: [
                l.punctual_count.min(MAX_PUNCTUAL_LIGHTS) as f32,
                if l.exposure.is_finite() {
                    l.exposure.max(0.0)
                } else {
                    1.0
                },
                0.0,
                0.0,
            ],
            horizon_color: l.horizon.extend(0.0).to_array(),
            inv_view_proj: camera
                .view_proj(w as f32 / h as f32)
                .inverse()
                .to_cols_array_2d(),
            sky_bg: match l.sky_background {
                Some([sky, _, _]) => sky.extend(1.0).to_array(),
                None => [0.0; 4],
            },
            horizon_bg: l
                .sky_background
                .map(|[_, h, _]| h.extend(0.0).to_array())
                .unwrap_or([0.0; 4]),
            ground_bg: l
                .sky_background
                .map(|[_, _, g]| g.extend(0.0).to_array())
                .unwrap_or([0.0; 4]),
            grid: match grid_layout {
                Some((spacing, _, radius)) => [eye.x, eye.z, radius, spacing],
                None => [0.0; 4],
            },
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        // Draw order: opaque/mask first, then blend back to front.
        let mut order: Vec<usize> = (0..items.len()).collect();
        let depth = |i: usize| {
            items[i]
                .model
                .transform_point3((items[i].mesh.bounds.0 + items[i].mesh.bounds.1) * 0.5)
                .distance_squared(eye)
        };
        order.sort_by(|&a, &b| {
            let ba = items[a].material.alpha_mode == AlphaMode::Blend;
            let bb = items[b].material.alpha_mode == AlphaMode::Blend;
            ba.cmp(&bb).then_with(|| {
                if ba && bb {
                    depth(b).total_cmp(&depth(a))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
        });

        let mut objects = self.objects.lock().unwrap_or_else(|e| e.into_inner());
        if items.len() > objects.capacity {
            match device {
                Some(device) => {
                    *objects = ObjectBuffer::new(
                        device,
                        &self.object_layout,
                        self.object_stride,
                        items.len().next_power_of_two(),
                    );
                }
                None => unreachable!("previews draw a single object"),
            }
        }
        let stride = self.object_stride as usize;
        let mut data = vec![0u8; stride * items.len().max(1)];
        for (slot, &i) in order.iter().enumerate() {
            let u = ObjectUniform::new(items[i].model);
            data[slot * stride..slot * stride + std::mem::size_of::<ObjectUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&u));
        }
        queue.write_buffer(&objects.buffer, 0, &data);

        if let Some((light_vp, _)) = shadow {
            queue.write_buffer(
                &self.shadow_light,
                0,
                bytemuck::bytes_of(&light_vp.to_cols_array_2d()),
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vulpes-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.shadow_light_bind_group, &[]);
            for (slot, &i) in order.iter().enumerate() {
                if !casters.contains(&i) {
                    continue;
                }
                let item = &items[i];
                pass.set_bind_group(1, &objects.bind_group, &[(slot * stride) as u32]);
                pass.set_vertex_buffer(0, item.mesh.vertices.slice(..));
                pass.set_index_buffer(item.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..item.mesh.count, 0, 0..1);
            }
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vulpes-preview-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.msaa_view,
                resolve_target: Some(&target.color_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Discard,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.globals_bind_group, &[]);
        pass.set_pipeline(&self.background);
        pass.draw(0..3, 0..1);

        let mut grid_drawn = grid_layout.is_none();
        let draw_grid = |pass: &mut wgpu::RenderPass<'_>| {
            pass.set_pipeline(&self.grid_pipeline);
            pass.draw(0..6, 0..1);
        };
        for (slot, &i) in order.iter().enumerate() {
            let item = &items[i];
            let blend = item.material.alpha_mode == AlphaMode::Blend;
            // The grid goes after opaque objects (hidden behind them) and
            // before transparent ones.
            if blend && !grid_drawn {
                draw_grid(&mut pass);
                grid_drawn = true;
            }
            pass.set_pipeline(&self.pipelines[blend as usize][item.material.double_sided as usize]);
            pass.set_bind_group(1, &item.material.bind_group, &[]);
            pass.set_bind_group(2, &objects.bind_group, &[(slot * stride) as u32]);
            pass.set_vertex_buffer(0, item.mesh.vertices.slice(..));
            pass.set_index_buffer(item.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..item.mesh.count, 0, 0..1);
        }
        if !grid_drawn {
            draw_grid(&mut pass);
        }
    }
}

/// One object of a multi-object render.
#[derive(Debug, Clone, Copy)]
pub struct DrawItem<'a> {
    /// Geometry.
    pub mesh: &'a GpuMesh,
    /// Material.
    pub material: &'a GpuMaterial,
    /// Object-to-world transform.
    pub model: Mat4,
}

/// Uniform buffer holding one object transform per draw, addressed with
/// dynamic offsets.
#[derive(Debug)]
struct ObjectBuffer {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    capacity: usize,
}

impl ObjectBuffer {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        stride: u64,
        capacity: usize,
    ) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vulpes-objects"),
            size: stride * capacity as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vulpes-objects-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<ObjectUniform>() as u64),
                }),
            }],
        });
        ObjectBuffer {
            buffer,
            bind_group,
            capacity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_sanitizes_invalid_values() {
        let mut m = Material::new("x");
        m.roughness_factor = f32::NAN;
        m.metallic_factor = 7.0;
        m.emissive_factor = [-1.0, f32::INFINITY, 0.5];
        m.alpha_mode = AlphaMode::Mask;
        let u = MaterialUniform::from_material(&m);
        assert_eq!(u.params[1], 0.0);
        assert_eq!(u.params[0], 1.0);
        assert_eq!(u.emissive[..3], [0.0, 0.0, 0.5]);
        assert_eq!(u.alpha[0], 1.0);
    }

    #[test]
    fn grid_spacing_follows_the_camera_height() {
        assert_eq!(grid_layout(Vec3::new(0.0, 3.0, 0.0)).0, 1.0);
        assert_eq!(grid_layout(Vec3::new(0.0, 30.0, 0.0)).0, 10.0);
        assert!((grid_layout(Vec3::new(0.0, 0.5, 0.0)).0 - 0.1).abs() < 1e-6);
        let (spacing, center, radius) = grid_layout(Vec3::new(123.0, -4.0, -57.0));
        assert!((radius - 24.0).abs() < 1e-4);
        assert_eq!(spacing, 1.0);
        assert_eq!(
            center,
            Vec3::new(120.0, 0.0, -60.0),
            "snapped to major lines"
        );
    }

    #[test]
    fn uniform_sizes_are_16_byte_aligned() {
        assert_eq!(std::mem::size_of::<GlobalsUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<MaterialUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<ObjectUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<PunctualUniform>(), 64);
    }
}
