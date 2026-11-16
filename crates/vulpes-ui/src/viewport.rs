//! A 3D material preview inside an egui UI.
//!
//! The preview is rendered with `vulpes-render` into an offscreen texture on
//! the same wgpu device eframe uses, then registered with egui and drawn as
//! an image (ADR 0002). Dragging orbits the camera; scrolling zooms.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui_wgpu::{self, wgpu};
use egui::RichText;
use egui::{Rect, Sense, TextureId, Ui, Vec2};
use vulpes_core::{AssetDatabase, AssetId, Material, ProjectPath, TextureSlot};
use vulpes_render::{
    GpuMaterial, GpuMesh, MaterialTextures, OrbitCamera, PreviewObject, PreviewRenderer,
    PreviewShape, PreviewTarget, TextureCache,
};

use crate::theme::palette;

/// A project mesh that can be previewed instead of a built-in shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPreview {
    /// Mesh asset id.
    pub id: AssetId,
    /// Display name.
    pub name: String,
    /// Absolute path of the glTF source (or why it cannot be resolved).
    pub source: Result<PathBuf, String>,
}

impl MeshPreview {
    /// Every mesh asset in `db`, by name.
    pub fn list(db: &AssetDatabase) -> Vec<MeshPreview> {
        let mut out: Vec<MeshPreview> = db
            .entries()
            .filter_map(|e| MeshPreview::from_entry(db.root(), e))
            .collect();
        out.sort_by_key(|m| m.name.to_lowercase());
        out
    }

    /// The preview of one asset entry, if it is a mesh.
    pub fn from_entry(root: &Path, entry: &vulpes_core::AssetEntry) -> Option<MeshPreview> {
        let mesh = entry.mesh()?;
        Some(MeshPreview {
            id: mesh.id,
            name: entry.display_name(),
            source: mesh.source_path(root, &entry.path),
        })
    }
}

/// Statistics of the mesh currently shown.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshStats {
    /// Vertex count.
    pub vertices: usize,
    /// Triangle count.
    pub triangles: usize,
    /// Bounds (min, max) in the file's units.
    pub bounds: ([f32; 3], [f32; 3]),
    /// Parts of the file that were ignored.
    pub notes: Vec<String>,
}

type MeshKey = (PathBuf, Option<SystemTime>, u64);
/// Everything that affects the rendered image.
type RenderKey = (
    Material,
    OrbitCamera,
    PreviewShape,
    Option<MeshKey>,
    (u32, u32),
);
type LoadedMesh = (MeshKey, Result<(GpuMesh, MeshStats), String>);

/// State of one preview viewport.
pub struct MaterialViewport {
    renderer: PreviewRenderer,
    target: Option<(PreviewTarget, TextureId)>,
    gpu_material: Option<GpuMaterial>,
    texture_paths: Vec<Option<ProjectPath>>,
    textures: TextureCache,
    /// Images the current `gpu_material` was built from.
    loaded: Option<MaterialTextures>,
    /// Re-check texture files on the next render.
    check_textures: bool,
    texture_errors: Vec<(TextureSlot, String)>,
    last_rendered: Option<RenderKey>,
    /// Camera (public so apps can offer "reset view").
    pub camera: OrbitCamera,
    /// Displayed shape (when no mesh is chosen).
    pub shape: PreviewShape,
    /// Project mesh to show instead of `shape`.
    pub mesh: Option<MeshPreview>,
    loaded_mesh: Option<LoadedMesh>,
}

impl std::fmt::Debug for MaterialViewport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaterialViewport")
            .field("shape", &self.shape)
            .field("camera", &self.camera)
            .finish_non_exhaustive()
    }
}

impl MaterialViewport {
    /// Creates the viewport on eframe's wgpu device.
    pub fn new(render_state: &egui_wgpu::RenderState) -> Self {
        MaterialViewport {
            renderer: PreviewRenderer::new(&render_state.device, &render_state.queue),
            target: None,
            gpu_material: None,
            texture_paths: Vec::new(),
            textures: TextureCache::default(),
            loaded: None,
            check_textures: false,
            texture_errors: Vec::new(),
            last_rendered: None,
            camera: OrbitCamera::default(),
            shape: PreviewShape::default(),
            mesh: None,
            loaded_mesh: None,
        }
    }

    /// Statistics of the shown mesh, or why it could not be loaded.
    pub fn mesh_stats(&self) -> Option<Result<&MeshStats, &str>> {
        self.mesh.as_ref()?;
        self.loaded_mesh.as_ref().map(|(_, r)| match r {
            Ok((_, stats)) => Ok(stats),
            Err(e) => Err(e.as_str()),
        })
    }

    /// Draws the subject picker: built-in shapes plus a menu of project
    /// meshes.
    pub fn subject_picker(&mut self, ui: &mut Ui, meshes: &[MeshPreview]) {
        for shape in PreviewShape::ALL {
            let selected = self.mesh.is_none() && self.shape == shape;
            if ui.selectable_label(selected, shape.label()).clicked() {
                self.shape = shape;
                self.mesh = None;
            }
        }
        let label = match &self.mesh {
            Some(m) => format!("Mesh: {}", m.name),
            None => "Mesh…".to_string(),
        };
        ui.menu_button(label, |ui| {
            ui.set_min_width(200.0);
            if meshes.is_empty() {
                ui.label(
                    RichText::new("No meshes in this project. Import a .glb or .gltf file first.")
                        .color(palette::TEXT_MUTED),
                );
            }
            for m in meshes {
                let selected = self.mesh.as_ref().is_some_and(|c| c.id == m.id);
                if ui.selectable_label(selected, &m.name).clicked() {
                    self.mesh = Some(m.clone());
                    ui.close();
                }
            }
        });
    }

    /// Problems loading the material's textures (shown in the inspector).
    pub fn texture_errors(&self) -> &[(TextureSlot, String)] {
        &self.texture_errors
    }

    /// Re-checks the material's texture files on the next frame (call when
    /// files may have changed). Only images whose file changed are decoded
    /// again, and the GPU material is rebuilt only if something changed.
    pub fn reload_textures(&mut self) {
        self.check_textures = true;
    }

    /// Draws the viewport filling the available space.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        render_state: &egui_wgpu::RenderState,
        project_root: &Path,
        material: &Material,
    ) -> egui::Response {
        let size = ui.available_size().max(Vec2::splat(64.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());

        if response.dragged() {
            let d = response.drag_delta();
            self.camera.orbit(d.x, d.y);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom(scroll);
            }
        }

        let ppp = ui.ctx().pixels_per_point();
        let px = (
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        );
        self.render(render_state, project_root, material, px);

        if let Some((_, id)) = &self.target {
            ui.painter().image(
                *id,
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.painter().rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, palette::BORDER),
            egui::StrokeKind::Inside,
        );
        response
    }

    fn render(
        &mut self,
        rs: &egui_wgpu::RenderState,
        project_root: &Path,
        material: &Material,
        px: (u32, u32),
    ) {
        let device = &rs.device;
        let queue = &rs.queue;

        // (Re)create the target when the size changes.
        let needs_target = self.target.as_ref().is_none_or(|(t, _)| t.size() != px);
        if needs_target {
            let target = PreviewTarget::new(device, px.0, px.1);
            let mut renderer = rs.renderer.write();
            let id = match self.target.take() {
                Some((_, id)) => {
                    renderer.update_egui_texture_from_wgpu_texture(
                        device,
                        &target.display_view,
                        wgpu::FilterMode::Linear,
                        id,
                    );
                    id
                }
                None => renderer.register_native_texture(
                    device,
                    &target.display_view,
                    wgpu::FilterMode::Linear,
                ),
            };
            self.target = Some((target, id));
            self.last_rendered = None;
        }

        // Rebuild the GPU material when texture assignments change; otherwise
        // only update its factors.
        let paths: Vec<Option<ProjectPath>> = TextureSlot::ALL
            .iter()
            .map(|s| material.texture(*s).cloned())
            .collect();
        let paths_changed = self.gpu_material.is_none() || paths != self.texture_paths;
        if paths_changed || self.check_textures {
            self.check_textures = false;
            let textures: MaterialTextures = self.textures.load_material(project_root, material);
            let unchanged = !paths_changed
                && self
                    .loaded
                    .as_ref()
                    .is_some_and(|loaded| loaded.same_as(&textures));
            if !unchanged {
                self.texture_errors = textures.errors.clone();
                self.gpu_material = Some(
                    self.renderer
                        .create_material(device, queue, material, &textures),
                );
                self.texture_paths = paths;
                self.loaded = Some(textures);
                self.last_rendered = None;
            }
        }

        let mesh_key = self.update_mesh(device);
        let key = (material.clone(), self.camera, self.shape, mesh_key, px);
        if self.last_rendered.as_ref() == Some(&key) {
            return;
        }
        let (Some((target, _)), Some(gpu)) = (&self.target, &mut self.gpu_material) else {
            return;
        };
        let object = match (&self.mesh, &self.loaded_mesh) {
            (Some(_), Some((_, Ok((mesh, _))))) => PreviewObject::Mesh(mesh),
            _ => PreviewObject::Shape(self.shape),
        };
        self.renderer.update_factors(queue, gpu, material);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vulpes-viewport"),
        });
        self.renderer
            .render(queue, &mut encoder, target, gpu, object, &self.camera);
        queue.submit([encoder.finish()]);
        self.last_rendered = Some(key);
    }

    /// Loads (or reloads, when the file changed) the chosen mesh. Returns the
    /// key of the mesh in use, for change detection.
    fn update_mesh(&mut self, device: &wgpu::Device) -> Option<MeshKey> {
        let chosen = self.mesh.as_ref()?;
        let path = match &chosen.source {
            Ok(p) => p.clone(),
            Err(e) => {
                let key = (PathBuf::new(), None, 0);
                self.loaded_mesh = Some((key.clone(), Err(e.clone())));
                return Some(key);
            }
        };
        let meta = std::fs::metadata(&path).ok();
        let key = (
            path.clone(),
            meta.as_ref().and_then(|m| m.modified().ok()),
            meta.as_ref().map(|m| m.len()).unwrap_or(0),
        );
        if self.loaded_mesh.as_ref().is_some_and(|(k, _)| *k == key) {
            return Some(key);
        }
        let result = vulpes_core::mesh::load_geometry(&path).map(|g| {
            let stats = MeshStats {
                vertices: g.vertex_count(),
                triangles: g.triangle_count(),
                bounds: g.bounds,
                notes: g.notes.clone(),
            };
            (self.renderer.upload_mesh(device, &g), stats)
        });
        if let Err(e) = &result {
            tracing::warn!("cannot preview mesh '{}': {e}", chosen.name);
        }
        self.loaded_mesh = Some((key.clone(), result));
        Some(key)
    }
}
