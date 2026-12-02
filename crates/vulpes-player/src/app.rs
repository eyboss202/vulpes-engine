//! The player window: the scene drawn edge to edge and simulated (physics,
//! ADR 0016), free-fly controls driven by the project's input actions
//! (ADR 0015), a help overlay and a performance overlay.

use std::time::{Duration, Instant};

use eframe::egui_wgpu::{self, wgpu};
use egui::{RichText, Sense, TextureId, Ui};
use vulpes_app::launch::LaunchArgs;
use vulpes_core::input::{actions as act, builtin};
use vulpes_render::{FlyCamera, PreviewRenderer, PreviewTarget, SceneRenderInfo, SceneRenderer};
use vulpes_ui::input::ActionState;
use vulpes_ui::{palette, widgets};

use crate::model::Player;
use crate::stats::{FrameStats, Summary};

struct Gpu {
    renderer: PreviewRenderer,
    scenes: SceneRenderer,
    target: Option<(PreviewTarget, TextureId)>,
}

/// The Vulpes Player application.
pub struct PlayerApp {
    player: Result<Player, String>,
    gpu: Option<Gpu>,
    camera: Option<FlyCamera>,
    /// The camera was placed using the scene's bounds (or its camera).
    placed: bool,
    speed_factor: f32,
    show_help: bool,
    show_stats: bool,
    stats: FrameStats,
    last_frame: Option<Instant>,
    actions: ActionState,
    info: SceneRenderInfo,
    last_poll: Instant,
    title: String,
}

impl PlayerApp {
    /// Creates the player and opens the scene named by the launch
    /// arguments.
    pub fn new(cc: &eframe::CreationContext<'_>, args: LaunchArgs, ui_scale: f32) -> Self {
        vulpes_ui::install(&cc.egui_ctx, ui_scale);
        let player = match (&args.project, args.asset) {
            (Some(project), Some(scene)) => Player::open(project, scene),
            _ => Err(
                "Nothing to run. Start a scene from Vulpes Editor (Run, F5), or use \
                 `vulpes-player --project <PATH> --asset <SCENE-UUID>`."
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
            show_stats: false,
            stats: FrameStats::default(),
            last_frame: None,
            actions: ActionState::default(),
            info: SceneRenderInfo::default(),
            last_poll: Instant::now(),
            title: String::new(),
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.player {
            Ok(p) => match &p.scene {
                Ok(s) => format!("{} — {} — Vulpes Player", s.name, p.project.name()),
                Err(_) => format!("{} — Vulpes Player", p.project.name()),
            },
            Err(_) => "Vulpes Player".to_string(),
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
        let (dt, scroll) = ui.input(|i| (i.stable_dt.min(0.1), i.smooth_scroll_delta.y));
        if response.hovered() && scroll != 0.0 {
            self.speed_factor = (self.speed_factor * (scroll * 0.002).exp()).clamp(0.05, 50.0);
        }
        let a = &self.actions;
        let speed = Player::base_speed(self.info.bounds)
            * self.speed_factor
            * if a.held(act::SPRINT) { 4.0 } else { 1.0 };
        let keys = (
            a.axis(act::MOVE_BACK, act::MOVE_FORWARD),
            a.axis(act::MOVE_LEFT, act::MOVE_RIGHT),
            a.axis(act::MOVE_DOWN, act::MOVE_UP),
        );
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
        let Some(scene) = player.current_scene() else {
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
        // CPU time to record and submit the scene's GPU work (not the GPU's
        // own time, which is not measured).
        let started = Instant::now();
        let mut encoder = rs
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vulpes-player"),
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
        self.stats
            .record(RENDER_SECTION, started.elapsed().as_secs_f32());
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
        if self.show_stats {
            self.stats_overlay(ctx);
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
                        self.help_rows(ui);
                        if let Some(s) = self.player.as_ref().ok().and_then(|p| p.physics_status())
                        {
                            let state = if s.paused { "paused" } else { "running" };
                            ui.label(
                                RichText::new(format!(
                                    "physics {state} · {} · {} · {:.1} s",
                                    count(s.bodies, "body", "bodies"),
                                    count(s.colliders, "collider", "colliders"),
                                    s.time
                                ))
                                .small()
                                .color(if s.paused {
                                    palette::ORANGE
                                } else {
                                    palette::TEXT_FAINT
                                }),
                            );
                        }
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

impl PlayerApp {
    /// The help overlay's list of controls: every action with its keys,
    /// highlighted while held, so bindings can be tried out.
    fn help_rows(&self, ui: &mut Ui) {
        let Ok(player) = &self.player else {
            return;
        };
        let row = |ui: &mut Ui, label: &str, keys: &str, held: bool| {
            let color = if held {
                palette::ACCENT
            } else {
                palette::TEXT_MUTED
            };
            ui.label(RichText::new(label).small().color(color));
            ui.label(RichText::new(keys).small().monospace().color(color));
            ui.end_row();
        };
        egui::Grid::new("player-controls")
            .num_columns(2)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for action in &player.input.actions {
                    let keys = if action.keys.is_empty() {
                        "unbound".to_string()
                    } else {
                        action
                            .keys
                            .iter()
                            .map(|k| k.name())
                            .collect::<Vec<_>>()
                            .join(" / ")
                    };
                    let label =
                        builtin(&action.name).map_or(action.name.as_str(), |b| b.description);
                    row(ui, label, &keys, self.actions.held(&action.name));
                }
                row(ui, "Look around", "drag", false);
                row(ui, "Change speed", "scroll", false);
            });
        if let Some(e) = &player.input_error {
            ui.label(
                RichText::new("input.toml cannot be used; default controls are active")
                    .small()
                    .color(palette::ORANGE),
            )
            .on_hover_text(e);
        }
    }
}

impl PlayerApp {
    /// The performance overlay (top right): frame rate and frame times
    /// with a graph, CPU time per section and what was drawn.
    fn stats_overlay(&self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("player-stats"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::BG_APP.gamma_multiply(0.85))
                    .corner_radius(4)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(GRAPH_SIZE.x);
                        let frames = self.stats.frames();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Performance").small().strong());
                            if let Some(f) = frames {
                                ui.label(
                                    RichText::new(format!("{:.0} fps", f.rate()))
                                        .small()
                                        .monospace()
                                        .color(palette::ACCENT),
                                );
                            }
                        });
                        let Some(frames) = frames else {
                            ui.label(
                                RichText::new("measuring…")
                                    .small()
                                    .color(palette::TEXT_FAINT),
                            );
                            return;
                        };
                        frame_graph(ui, &self.stats, frames);
                        egui::Grid::new("player-stats-sections")
                            .num_columns(2)
                            .spacing([12.0, 2.0])
                            .show(ui, |ui| {
                                stat_row(
                                    ui,
                                    "frame",
                                    &format!(
                                        "{} avg · {} worst",
                                        ms(frames.average),
                                        ms(frames.worst)
                                    ),
                                );
                                for (name, s) in self.stats.sections() {
                                    stat_row(
                                        ui,
                                        &format!("{name} (CPU)"),
                                        &format!("{} avg · {} worst", ms(s.average), ms(s.worst)),
                                    );
                                }
                                let i = &self.info;
                                stat_row(
                                    ui,
                                    "drawn",
                                    &format!(
                                        "{} · {}",
                                        count(i.drawn, "object", "objects"),
                                        count(i.triangles as usize, "triangle", "triangles")
                                    ),
                                );
                                stat_row(
                                    ui,
                                    "lights",
                                    &format!(
                                        "{}{}",
                                        i.lights,
                                        if i.shadows { " · shadows" } else { "" }
                                    ),
                                );
                                if let Some((t, _)) =
                                    self.gpu.as_ref().and_then(|g| g.target.as_ref())
                                {
                                    let (w, h) = t.size();
                                    stat_row(ui, "resolution", &format!("{w} × {h} px"));
                                }
                            });
                        if self.info.lights_dropped > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "{} not used (at most {} point/spot lights)",
                                    count(self.info.lights_dropped, "light", "lights"),
                                    vulpes_render::MAX_PUNCTUAL_LIGHTS
                                ))
                                .small()
                                .color(palette::ORANGE),
                            );
                        }
                        ui.label(
                            RichText::new(format!(
                                "last {} frames · GPU time is not measured",
                                frames.samples
                            ))
                            .small()
                            .color(palette::TEXT_FAINT),
                        );
                    });
            });
    }
}

/// Section names in the performance overlay.
const PHYSICS_SECTION: &str = "physics";
const RENDER_SECTION: &str = "render";

/// Size of the frame-time graph in points.
const GRAPH_SIZE: egui::Vec2 = egui::vec2(340.0, 44.0);

/// "16.67 ms".
fn ms(seconds: f32) -> String {
    format!("{:.2} ms", seconds * 1000.0)
}

fn stat_row(ui: &mut Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).small().color(palette::TEXT_MUTED));
    ui.label(
        RichText::new(value)
            .small()
            .monospace()
            .color(palette::TEXT_MUTED),
    );
    ui.end_row();
}

/// One bar per recorded frame (newest on the right), scaled to the worst
/// frame but at least to 1/30 s, with a line at 1/60 s. Frames slower than
/// 1/30 s are orange.
fn frame_graph(ui: &mut Ui, stats: &FrameStats, frames: Summary) {
    let (rect, _) = ui.allocate_exact_size(GRAPH_SIZE, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, palette::BG_APP.gamma_multiply(0.6));
    let scale = frames.worst.max(1.0 / 30.0);
    let y = |seconds: f32| rect.bottom() - (seconds / scale).min(1.0) * rect.height();
    let bar = rect.width() / crate::stats::WINDOW as f32;
    let first = crate::stats::WINDOW - stats.frame_times().len();
    for (i, t) in stats.frame_times().enumerate() {
        let x = rect.left() + (first + i) as f32 * bar;
        let color = if t > 1.0 / 30.0 {
            palette::ORANGE
        } else {
            palette::ACCENT
        };
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(x, y(t)), egui::pos2(x + bar, rect.bottom())),
            0.0,
            color.gamma_multiply(0.8),
        );
    }
    let target = y(1.0 / 60.0);
    painter.hline(
        rect.x_range(),
        target,
        egui::Stroke::new(1.0, palette::TEXT_FAINT),
    );
    painter.text(
        egui::pos2(rect.left() + 3.0, target - 1.0),
        egui::Align2::LEFT_BOTTOM,
        "60 fps",
        egui::FontId::proportional(10.0),
        palette::TEXT_FAINT,
    );
}

/// "1 body", "3 bodies".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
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
        vulpes_ui::shell::clear_color()
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Wall-clock time since the previous frame started.
        let now = Instant::now();
        if let Some(previous) = self.last_frame {
            self.stats
                .record_frame(now.duration_since(previous).as_secs_f32());
        }
        self.last_frame = Some(now);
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
        if let Ok(p) = &mut self.player {
            if force {
                p.poll_input();
            }
            let map = &p.input;
            ctx.input(|i| self.actions.update(map, i, i.pointer.has_pointer()));
        }
        if self.actions.pressed(act::TOGGLE_HELP) {
            self.show_help = !self.show_help;
        }
        if self.actions.pressed(act::TOGGLE_STATS) {
            self.show_stats = !self.show_stats;
        }
        if let Ok(p) = &mut self.player {
            if self.actions.pressed(act::PAUSE_PHYSICS) {
                p.physics_paused = !p.physics_paused;
            }
            if self.actions.pressed(act::RESTART) {
                p.restart();
            }
            let started = Instant::now();
            p.advance(ctx.input(|i| i.stable_dt.min(0.1)));
            if p.physics_status().is_some() {
                self.stats
                    .record(PHYSICS_SECTION, started.elapsed().as_secs_f32());
            }
        }
        if self.actions.pressed(act::RESET_VIEW)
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
    use vulpes_core::{Camera, Collider, MeshRenderer, Project, RigidBody, ops};
    use vulpes_render::PreviewShape;

    #[test]
    fn screenshots() {
        let Some(_gpu) = vulpes_ui::testing::gpu_test_or_skip("player screenshots") else {
            return;
        };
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
            .save(vulpes_ui::testing::screenshot_path("player-scene"))
            .unwrap();

        // F3 shows the performance overlay with what was measured.
        assert!(!h.state().show_stats);
        h.key_press(egui::Key::F3);
        h.run_steps(3);
        {
            let s = h.state();
            assert!(s.show_stats, "F3 shows the performance overlay");
            assert!(s.stats.frames().is_some_and(|f| f.samples >= 3));
            assert!(s.stats.section(RENDER_SECTION).is_some());
            assert!(
                s.stats.section(PHYSICS_SECTION).is_none(),
                "no physics components, no physics time"
            );
            assert_eq!((s.info.triangles, s.info.lights), (36, 1));
            assert!(s.info.shadows);
        }
        {
            use egui_kittest::kittest::Queryable;
            h.get_by_label("Performance");
        }
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("player-stats"))
            .unwrap();
        h.key_press(egui::Key::F3);
        h.run_steps(1);
        assert!(!h.state().show_stats, "F3 hides it again");

        // Controls follow input.toml: rebind "move_forward" to I and a
        // project action to J (shown in the help overlay while held).
        let mut map = vulpes_core::InputMap::default();
        map.unbind(act::MOVE_FORWARD, None).unwrap();
        map.bind(act::MOVE_FORWARD, vulpes_core::InputKey::I)
            .unwrap();
        map.bind("jump", vulpes_core::InputKey::J).unwrap();
        map.save(&p).unwrap();
        h.state_mut().last_poll = Instant::now() - Duration::from_secs(5);
        h.run_steps(2);
        let start = h.state().camera.unwrap().position;
        h.key_down(egui::Key::W);
        h.run_steps(3);
        h.key_up(egui::Key::W);
        h.run_steps(1);
        assert_eq!(
            h.state().camera.unwrap().position,
            start,
            "W is unbound now"
        );
        h.key_down(egui::Key::I);
        h.key_down(egui::Key::J);
        h.run_steps(3);
        assert!(h.state().actions.held("jump"));
        let moved = h.state().camera.unwrap().position;
        assert!(moved.z < start.z, "I flies forward: {start} -> {moved}");
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("player-input-help"))
            .unwrap();
        h.key_up(egui::Key::I);
        h.key_up(egui::Key::J);
        h.key_press(egui::Key::H);
        h.run_steps(2);
        assert!(!h.state().show_help, "H toggles the help");

        // Physics: a crate falls onto a floor; P pauses, Backspace restarts.
        let (path, mut scene) = ops::create_scene(&p, None, "Physics").unwrap();
        let floor = scene.add_entity("Floor", None);
        let f = scene.entity_mut(floor).unwrap();
        f.translation = [0.0, -0.5, 0.0];
        f.scale = [8.0, 1.0, 8.0];
        f.mesh_renderer = Some(MeshRenderer {
            mesh: mesh.id,
            material: None,
        });
        f.collider = Some(Collider::default());
        let crate_ = scene.add_entity("Crate", None);
        let c = scene.entity_mut(crate_).unwrap();
        c.translation = [0.0, 3.0, 0.0];
        c.rotation = glam::Quat::from_rotation_z(0.4).to_array();
        c.mesh_renderer = Some(MeshRenderer {
            mesh: mesh.id,
            material: None,
        });
        c.rigid_body = Some(RigidBody::default());
        c.collider = Some(Collider::default());
        let cam = scene.add_entity("Camera", None);
        let e = scene.entity_mut(cam).unwrap();
        e.translation = [0.0, 2.0, 8.0];
        e.camera = Some(Camera::default());
        scene.save(&path.to_fs(p.root())).unwrap();
        let args = LaunchArgs::asset(p.root(), scene.id);
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(960.0, 540.0))
            .wgpu()
            .build_eframe(move |cc| PlayerApp::new(cc, args.clone(), 1.0));
        let y = |h: &egui_kittest::Harness<'_, PlayerApp>| {
            let p = h.state().player.as_ref().unwrap();
            p.current_scene()
                .unwrap()
                .entity(crate_)
                .unwrap()
                .translation[1]
        };
        h.run_steps(20);
        let falling = y(&h);
        assert!(falling < 3.0, "falls: {falling}");
        h.key_press(egui::Key::P);
        h.run_steps(5);
        let paused = y(&h);
        h.run_steps(5);
        assert_eq!(y(&h), paused, "P pauses");
        h.key_press(egui::Key::P);
        h.run_steps(2);
        assert!(!h.state().player.as_ref().unwrap().physics_paused);
        // Let it settle through the model: 200 rendered frames queue more
        // GPU work than a software adapter (WARP, lavapipe) finishes within
        // the harness's 10 s wait.
        for _ in 0..200 {
            h.state_mut().player.as_mut().unwrap().advance(1.0 / 60.0);
        }
        h.run_steps(1);
        assert!(y(&h) < 1.0, "rests on the floor: {}", y(&h));
        assert!(h.state().stats.section(PHYSICS_SECTION).is_some());
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("player-physics"))
            .unwrap();
        h.key_press(egui::Key::Backspace);
        h.run_steps(1);
        assert!(y(&h) > 2.9, "Backspace restarts: {}", y(&h));

        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(640.0, 360.0))
            .wgpu()
            .build_eframe(|cc| PlayerApp::new(cc, LaunchArgs::default(), 1.0));
        h.run_steps(2);
        assert!(h.state().player.is_err());
        h.render()
            .unwrap()
            .save(vulpes_ui::testing::screenshot_path("player-nothing-to-run"))
            .unwrap();
    }
}
