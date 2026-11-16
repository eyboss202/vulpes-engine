//! Vulpes Engine renderer (wgpu + WGSL).
//!
//! Stage 1 scope: the material preview used by Material Studio and the
//! Editor viewport — glTF 2.0 metallic-roughness PBR on a sphere, cube or
//! plane, one directional light plus hemispherical ambient light, orbit
//! camera, offscreen targets and headless rendering for tests.
//!
//! The renderer takes a `wgpu::Device`/`Queue` from the caller (the GUI's
//! device via eframe, or [`headless::HeadlessGpu`]), so the same code runs
//! in applications and in tests.

pub mod camera;
pub mod headless;
pub mod mesh;
pub mod preview;
pub mod scene;
pub mod textures;

pub use camera::{Camera, FlyCamera, OrbitCamera};
pub use headless::HeadlessGpu;
pub use mesh::PreviewShape;
pub use preview::{
    DrawItem, GpuMaterial, GpuMesh, Lighting, MAX_PUNCTUAL_LIGHTS, PreviewObject, PreviewRenderer,
    PreviewTarget, PunctualLight,
};
pub use scene::{SceneRenderInfo, SceneRenderer, scene_lighting};
pub use textures::{MaterialTextures, TextureCache};

/// Re-export so dependents use exactly the same wgpu version.
pub use wgpu;
