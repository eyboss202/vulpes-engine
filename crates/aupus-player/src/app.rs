//! The player window: the scene drawn edge to edge, free-fly controls and a
//! small help overlay.

use std::time::{Duration, Instant};

use aupus_app::launch::LaunchArgs;
use aupus_render::{FlyCamera, PreviewRenderer, PreviewTarget, SceneRenderInfo, SceneRenderer};
use aupus_ui::{palette, widgets};
use eframe::egui_wgpu::{self, wgpu};
use egui::{Key, RichText, Sense, TextureId, Ui};

use crate::model::Player;

struct Gpu {
    renderer: PreviewRenderer,
    scenes: SceneRenderer,
    target: Option<(PreviewTarget, TextureId)>,
}

/// The Aupus Player application.
pub struct PlayerApp {
    player: Result<Player, String>,
    gpu: Option<Gpu>,
    camera: Option<FlyCamera>,
    /// The camera was placed using the scene's bounds (or its camera).
    placed: bool,
    speed_factor: f32,
    show_help: bool,
    info: SceneRenderInfo,
    last_poll: Instant,
    title: String,
}

impl PlayerApp {
    /// Creates the player and opens the scene named by the launch
    /// arguments.
    pub fn new(cc: &eframe::CreationContext<'_>, args: LaunchArgs, ui_scale: f32) -> Self {
        aupus_ui::install(&cc.egui_ctx, ui_scale);
        let player = match (&args.project, args.asset) {
            (Some(project), Some(scene)) => Player::open(project, scene),
            _ => Err(
                "Nothing to run. Start a scene from Aupus Editor (Run, F5), or use \
                 `aupus-player --project <PATH> --asset <SCENE-UUID>`."
                    .to_string(),
            ),
        };
        if let Err(e) = &player {
            tracing::warn!("{e}");
        }
        let gpu = cc.wgpu_render_state.as_ref().map(|rs| Gpu {
            renderer: PreviewRenderer::new(&rs.device, &rs.queue),
            scenes: SceneRenderer::default(),
            target: None,
        });
        PlayerApp {
            player,
            gpu,
            camera: None,
            placed: false,
            speed_factor: 1.0,
            show_help: true,
            info: SceneRenderInfo::default(),
            last_poll: Instant::now(),
            title: String::new(),
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.player {
            Ok(p) => match &p.scene {
                Ok(s) => format!("{} — {} — Aupus Player", s.name, p.project.name()),
                Err(_) => format!("{} — Aupus Player", p.project.name()),
            },
            Err(_) => "Aupus Player".to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn controls(&mut self, ui: &Ui, response: &egui::Response) {
        let Some(camera) = &mut self.camera else {
            return;
        };
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Primary)
        {
            let d = response.drag_delta();
            camera.look(d.x, d.y);
        }
        let (dt, keys, shift, scroll) = ui.input(|i| {
            let held = |k: Key| if i.key_down(k) { 1.0 } else { 0.0 };
            (
                i.stable_dt.min(0.1),
                (
                    held(Key::W) - held(Key::S),
                    held(Key::D) - held(Key::A),
                    held(Key::E) - held(Key::Q),
                ),
                i.modifiers.shift,
                i.smooth_scroll_delta.y,
            )
        });
        if response.hovered() && scroll != 0.0 {
            self.speed_factor = (self.speed_factor * (scroll * 0.002).exp()).clamp(0.05, 50.0);
        }
        let speed = Player::base_speed(self.info.bounds)
            * self.speed_factor
            * if shift { 4.0 } else { 1.0 };
        if keys != (0.0, 0.0, 0.0) {
            camera.travel(
                keys.0 * speed * dt,
                keys.1 * speed * dt,
                keys.2 * speed * dt,
            );
        }
    }

    fn render(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let Ok(player) = &self.player else {
            return;
        };
        let Ok(scene) = &player.scene else {
            return;
        };
        let (Some(gpu), Some(rs)) = (&mut self.gpu, frame.wgpu_render_state()) else {
            return;
        };
        if self.camera.is_none() {
            self.camera = Some(player.start_camera(None));
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = (
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        );
        ensure_target(gpu, rs, px);
        let Some((target, tex)) = &gpu.target else {
            return;
        };
        let camera = self.camera.expect("set above");
        let mut encoder = rs
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aupus-player"),
            });
        self.info = gpu.scenes.render(
            &gpu.renderer,
            &rs.device,
            &rs.queue,
            &mut encoder,
            target,
            player.project.root(),
            scene,
            &player.db,
            &[],
            &camera,
        );
        rs.queue.submit([encoder.finish()]);
        ui.painter().image(
            *tex,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        // Without a camera entity, frame the scene once its size is known.
        if !self.placed && self.info.bounds.is_some() {
            self.placed = true;
            self.camera = Some(player.start_camera(self.info.bounds));
        }
        self.controls(ui, &response);
    }

    fn overlay(&mut self, ctx: &egui::Context) {
        let message = match &self.player {
            Err(e) => Some(("Cannot run", e.clone())),
            Ok(p) => p.scene.as_ref().err().map(|e| {
                (
                    "The scene cannot be loaded",
                    format!("{e}\nFix it in the Editor; the player reloads it automatically."),
                )
            }),
        };
        if let Some((title, body)) = message {
            egui::Area::new(egui::Id::new("player-error"))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_max_width(520.0);
                    widgets::callout(ui, widgets::Tone::Error, title, &body);
                });
            return;
        }
        if !self.show_help {
            return;
        }
        egui::Area::new(egui::Id::new("player-help"))
            .anchor(egui::Align2::LEFT_TOP, egui::vec2(12.0, 12.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::BG_APP.gamma_multiply(0.85))
                    .corner_radius(4)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "WASD move · Q/E down/up · drag to look · Shift faster · scroll: speed · R reset · H hide",
                            )
                            .small()
                            .color(palette::TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(format!("speed ×{:.2}", self.speed_factor))
                                .small()
                                .color(palette::TEXT_FAINT),
                        );
                        if !self.info.problems.is_empty() {
                            ui.label(
                                RichText::new(format!("{} problem(s)", self.info.problems.len()))
                                    .small()
                                    .color(palette::ORANGE),
                            )
                            .on_hover_text(self.info.problems.join("\n"));
                        }
                    });
            });
    }
}

fn ensure_target(gpu: &mut Gpu, rs: &egui_wgpu::RenderState, px: (u32, u32)) {
    if gpu.target.as_ref().is_some_and(|(t, _)| t.size() == px) {
        return;
    }
    let target = PreviewTarget::new(&rs.device, px.0, px.1);
    let mut renderer = rs.renderer.write();
    let id = match gpu.target.take() {
        Some((_, id)) => {
            renderer.update_egui_texture_from_wgpu_texture(
                &rs.device,
                &target.display_view,
                wgpu::FilterMode::Linear,
                id,
            );
            id
        }
        None => renderer.register_native_texture(
            &rs.device,
            &target.display_view,
            wgpu::FilterMode::Linear,
        ),
    };
    gpu.target = Some((target, id));
}

impl eframe::App for PlayerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        aupus_ui::shell::clear_color()
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let force = self.last_poll.elapsed() > Duration::from_secs(1);
        if let Ok(p) = &mut self.player
            && p.poll(force)
            && let Some(gpu) = &mut self.gpu
        {
            gpu.scenes.reload_files();
        }
        if force {
            self.last_poll = Instant::now();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::H)) {
            self.show_help = !self.show_help;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::R))
            && let Ok(p) = &self.player
        {
            self.camera = Some(p.start_camera(self.info.bounds));
            self.speed_factor = 1.0;
        }
        self.update_title(&ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::BG_APP))
            .show(ui, |ui| self.render(ui, frame));
        self.overlay(&ctx);
        // A runtime redraws continuously.
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aupus_core::{Camera, MeshRenderer, Project, ops};
    use aupus_render::PreviewShape;

    #[test]
    fn screenshots() {
        if !aupus_ui::testing::gpu_available_or_skip("player screenshots") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("Game"), "Game").unwrap();
        let (_, mesh) = ops::create_mesh_from_gltf(
            &p,
            "Cube",
            PreviewShape::Cube.mesh().to_gltf("Cube").as_bytes(),
        )
        .unwrap();
        let (path, mut scene) = ops::create_scene(&p, None, "Level").unwrap();
        for x in [-2.0, 0.0, 2.0] {
            let id = scene.add_entity("Crate", None);
            let e = scene.entity_mut(id).unwrap();
            e.translation = [x, 0.0, 0.0];
            e.mesh_renderer = Some(MeshRenderer {
                mesh: mesh.id,
                material: None,
            });
        }
        let cam = scene.add_entity("Camera", None);
        let e = scene.entity_mut(cam).unwrap();
        e.translation = [0.0, 1.5, 7.0];
        e.camera = Some(Camera::default());
        scene.save(&path.to_fs(p.root())).unwrap();

        let args = LaunchArgs::asset(p.root(), scene.id);
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(960.0, 540.0))
            .wgpu()
            .build_eframe(move |cc| PlayerApp::new(cc, args.clone(), 1.0));
        h.run_steps(4);
        assert_eq!(h.state().info.drawn, 3);
        assert!(h.state().info.problems.is_empty());
        h.render()
            .unwrap()
            .save(aupus_ui::testing::screenshot_path("player-scene"))
            .unwrap();

        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(640.0, 360.0))
            .wgpu()
            .build_eframe(|cc| PlayerApp::new(cc, LaunchArgs::default(), 1.0));
        h.run_steps(2);
        assert!(h.state().player.is_err());
        h.render()
            .unwrap()
            .save(aupus_ui::testing::screenshot_path("player-nothing-to-run"))
            .unwrap();
    }
}
