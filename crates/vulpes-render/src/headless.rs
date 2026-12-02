//! Headless rendering: create a GPU device without a window and read
//! rendered images back. Used by tests (with a software adapter such as
//! lavapipe when no GPU exists).

use image::RgbaImage;
use vulpes_core::Material;

use crate::camera::OrbitCamera;
use crate::preview::{PreviewObject, PreviewRenderer, PreviewTarget};
use crate::textures::MaterialTextures;

/// Held for the whole life of a GPU test, so the tests of one test binary
/// use the GPU one at a time.
///
/// Cargo runs the tests of a binary on parallel threads. Creating and
/// destroying several wgpu instances and devices concurrently crashed Mesa
/// lavapipe (the software Vulkan driver used in Linux CI) with SIGSEGV, so
/// every test that creates a device takes this guard first and keeps it
/// until its device is dropped (declare it before the device or harness).
#[derive(Debug)]
pub struct GpuTestGuard {
    _guard: std::sync::MutexGuard<'static, ()>,
}

/// Waits until no other GPU test of this process is running; see
/// [`GpuTestGuard`]. A test that panicked while holding the lock does not
/// make the others fail.
pub fn gpu_test_guard() -> GpuTestGuard {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    GpuTestGuard {
        _guard: LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    }
}

/// A GPU device created without a window.
#[derive(Debug)]
pub struct HeadlessGpu {
    /// Device.
    pub device: wgpu::Device,
    /// Queue.
    pub queue: wgpu::Queue,
    /// Adapter description (name, backend, device type) for logs/reports.
    pub adapter: String,
}

impl HeadlessGpu {
    /// Creates a device on any available adapter (hardware first, then a
    /// fallback/software adapter). Returns an explanatory error if none
    /// exists.
    pub fn new() -> Result<HeadlessGpu, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = [false, true]
            .into_iter()
            .find_map(|fallback| {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: fallback,
                    compatible_surface: None,
                    ..Default::default()
                }))
                .ok()
            })
            .ok_or_else(|| {
                "no GPU adapter is available (install a Vulkan, Metal, DX12 or GL driver; \
                 on Linux without a GPU, the Mesa 'lavapipe' software driver works)"
                    .to_string()
            })?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vulpes-headless"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("could not create a GPU device: {e}"))?;
        Ok(HeadlessGpu {
            device,
            queue,
            adapter: format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type),
        })
    }

    /// Copies an RGBA8 texture back to the CPU.
    pub fn read_texture(&self, texture: &wgpu::Texture) -> Result<RgbaImage, String> {
        let (w, h) = (texture.width(), texture.height());
        let unpadded = 4 * w;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vulpes-readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("GPU readback failed: {e}"))?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("GPU readback failed: {e}"))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| format!("GPU readback failed: {e}"))?;
        let mut pixels = Vec::with_capacity((unpadded * h) as usize);
        for row in data.chunks(padded as usize) {
            pixels.extend_from_slice(&row[..unpadded as usize]);
        }
        drop(data);
        buffer.unmap();
        RgbaImage::from_raw(w, h, pixels).ok_or_else(|| "readback size mismatch".to_string())
    }

    /// Renders a material preview to an image.
    pub fn render_material<'a>(
        &self,
        renderer: &PreviewRenderer,
        material: &Material,
        textures: &MaterialTextures,
        object: impl Into<PreviewObject<'a>>,
        camera: &OrbitCamera,
        size: (u32, u32),
    ) -> Result<RgbaImage, String> {
        let target = PreviewTarget::new(&self.device, size.0, size.1);
        let gpu_material = renderer.create_material(&self.device, &self.queue, material, textures);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        renderer.render(
            &self.queue,
            &mut encoder,
            &target,
            &gpu_material,
            object,
            camera,
        );
        self.queue.submit([encoder.finish()]);
        self.read_texture(&target.color)
    }
}
