//! Scene editing panels: the Hierarchy, the scene view in the Viewport and
//! the entity inspector.

use eframe::egui_wgpu;
use egui::{RichText, Sense, Ui};
use glam::{EulerRot, Quat};
use vulpes_core::{
    AssetId, BodyKind, ColliderShape, Entity, EntityId, Light, MeshRenderer, RigidBody, Scene,
};
use vulpes_render::PreviewShape;
use vulpes_ui::material_editor;
use vulpes_ui::scene_view::AssetPayload;
use vulpes_ui::widgets::{self, Tone};
use vulpes_ui::{palette, spacing};

use super::{Action, Pending, State};

/// What dropping an asset does: a material is assigned to the object under
/// the pointer; a mesh is added to the scene.
fn push_drop(out: &mut Vec<Action>, payload: AssetPayload, target: Option<EntityId>) {
    match (payload.kind, target) {
        (vulpes_core::AssetKind::Material, Some(entity)) => {
            out.push(Action::AssignMaterial(entity, payload.id));
        }
        (vulpes_core::AssetKind::Mesh, _) => out.push(Action::AddMeshEntity(payload.id)),
        _ => {}
    }
}

/// Draws one entity row and, recursively, its children.
fn entity_tree(
    ui: &mut Ui,
    scene: &Scene,
    parent: Option<EntityId>,
    selected: Option<EntityId>,
    editable: bool,
    depth: usize,
    out: &mut Vec<Action>,
) {
    for e in scene.children(parent) {
        let children = if depth < 64 {
            scene.children(Some(e.id)).len()
        } else {
            0
        };
        let row = |ui: &mut Ui, out: &mut Vec<Action>| entity_row(ui, e, selected, editable, out);
        if children == 0 {
            row(ui, out);
        } else {
            let id = ui.make_persistent_id(("entity", e.id));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                .show_header(ui, |ui| row(ui, out))
                .body(|ui| {
                    entity_tree(ui, scene, Some(e.id), selected, editable, depth + 1, out);
                });
        }
    }
}

fn entity_row(
    ui: &mut Ui,
    e: &Entity,
    selected: Option<EntityId>,
    editable: bool,
    out: &mut Vec<Action>,
) {
    let mut text = RichText::new(if e.name.trim().is_empty() {
        "(unnamed)"
    } else {
        e.name.as_str()
    });
    if selected == Some(e.id) {
        text = text.strong();
    }
    let kind = match (&e.mesh_renderer, &e.light, &e.camera) {
        (Some(_), _, _) => "mesh",
        (None, Some(_), _) => "light",
        (None, None, Some(_)) => "camera",
        _ => "",
    };
    let r = ui
        .horizontal(|ui| {
            let r = ui.add(
                egui::Button::selectable(selected == Some(e.id), text).sense(if editable {
                    Sense::click_and_drag()
                } else {
                    Sense::click()
                }),
            );
            if !kind.is_empty() {
                ui.label(RichText::new(kind).small().color(palette::TEXT_FAINT));
            }
            r
        })
        .inner;
    if r.clicked() {
        out.push(Action::SelectEntity(Some(e.id)));
    }
    if editable {
        r.dnd_set_drag_payload(e.id);
        if r.dnd_hover_payload::<EntityId>()
            .is_some_and(|p| *p != e.id)
        {
            ui.painter().rect_stroke(
                r.rect,
                2.0,
                egui::Stroke::new(1.5, palette::ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        if let Some(p) = r.dnd_release_payload::<EntityId>()
            && *p != e.id
        {
            out.push(Action::Reparent(*p, Some(e.id)));
        }
        if r.dnd_hover_payload::<AssetPayload>().is_some() {
            ui.painter().rect_stroke(
                r.rect,
                2.0,
                egui::Stroke::new(1.5, palette::ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        if let Some(p) = r.dnd_release_payload::<AssetPayload>() {
            push_drop(out, *p, Some(e.id));
        }
        r.context_menu(|ui| {
            if ui.button("Add child").clicked() {
                out.push(Action::AddEmpty(Some(e.id)));
                ui.close();
            }
            if ui.button("Duplicate").clicked() {
                out.push(Action::DuplicateEntity(e.id));
                ui.close();
            }
            if e.parent.is_some() && ui.button("Move to top level").clicked() {
                out.push(Action::Reparent(e.id, None));
                ui.close();
            }
            ui.separator();
            if ui.button("Delete").clicked() {
                out.push(Action::DeleteEntity(e.id));
                ui.close();
            }
        });
    }
}

fn picker(
    ui: &mut Ui,
    salt: &str,
    current: Option<AssetId>,
    options: &[(AssetId, String)],
    none_label: Option<&str>,
) -> Option<Option<AssetId>> {
    let shown = match current {
        Some(id) => options
            .iter()
            .find(|(o, _)| *o == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| "(missing)".to_string()),
        None => none_label.unwrap_or("(none)").to_string(),
    };
    let mut chosen = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .width(200.0)
        .show_ui(ui, |ui| {
            if let Some(label) = none_label
                && ui.selectable_label(current.is_none(), label).clicked()
            {
                chosen = Some(None);
            }
            for (id, name) in options {
                if ui.selectable_label(current == Some(*id), name).clicked() {
                    chosen = Some(Some(*id));
                }
            }
        });
    chosen
}

fn vec3_row(ui: &mut Ui, label: &str, v: &mut [f32; 3], speed: f64) {
    widgets::property_label(ui, label);
    ui.horizontal(|ui| {
        for (axis, c) in ["X", "Y", "Z"].iter().zip(v.iter_mut()) {
            ui.label(RichText::new(*axis).small().color(palette::TEXT_FAINT));
            ui.add(egui::DragValue::new(c).speed(speed).max_decimals(3));
        }
    });
    ui.end_row();
}

impl State {
    pub(super) fn hierarchy_tab(&mut self, ui: &mut Ui) {
        let meshes = self.model.assets_of(vulpes_core::AssetKind::Mesh);
        let Some(session) = &self.model.session else {
            return;
        };
        let Some(doc) = &session.scene else {
            if widgets::empty_state(
                ui,
                "No scene open",
                "Open a scene from Assets, or create one.",
                Some("New scene…"),
            ) {
                self.actions.push(Action::NewScene);
            }
            return;
        };
        let editable = !doc.is_read_only();
        let mut out = Vec::new();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&doc.current.name).strong());
            if doc.is_dirty() {
                widgets::badge(ui, "unsaved", Tone::Warning);
            }
            if !editable {
                widgets::badge(ui, "read-only", Tone::Error);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Close").clicked() {
                    out.push(Action::Request(Pending::CloseScene));
                }
            });
        });
        if let Some((_, when)) = &session.scene_recovery {
            if super::recovery_offer(ui, "scene", *when) {
                out.push(Action::RestoreRecovery(super::DocTarget::Scene));
            } else if ui.small_button("Discard them").clicked() {
                out.push(Action::DiscardRecovery(super::DocTarget::Scene));
            }
        }
        if !editable {
            let who = session
                .scene_lock_holder
                .as_ref()
                .map(|i| format!("{} (process {})", i.application, i.pid))
                .unwrap_or_else(|| "another tool".to_string());
            widgets::callout(
                ui,
                Tone::Accent,
                "Read-only",
                &format!(
                    "This scene is being edited in {who}. Changes saved there appear here; editing returns when it closes the scene."
                ),
            );
        }
        if doc.is_file_missing() {
            widgets::callout(
                ui,
                Tone::Warning,
                "The scene file is missing",
                "It was moved or deleted outside the Editor. Save writes it again at its previous location.",
            );
        }
        if let Some(e) = doc.unreadable() {
            widgets::callout(ui, Tone::Error, "The scene file cannot be read", e);
        }
        if doc.conflict().is_some() {
            widgets::callout(
                ui,
                Tone::Warning,
                "Changed on disk by another program",
                "You also have unsaved changes to this scene.",
            );
            ui.horizontal(|ui| {
                if ui.button("Keep my changes").clicked() {
                    out.push(Action::ResolveSceneConflict { keep_mine: true });
                }
                if ui.button("Load the version on disk").clicked() {
                    out.push(Action::ResolveSceneConflict { keep_mine: false });
                }
            });
        }
        if editable {
            ui.horizontal(|ui| {
                ui.menu_button("Add ▾", |ui| {
                    if ui.button("Empty").clicked() {
                        out.push(Action::AddEmpty(None));
                        ui.close();
                    }
                    for shape in PreviewShape::ALL {
                        if ui.button(shape.label()).clicked() {
                            out.push(Action::AddPrimitive(shape));
                            ui.close();
                        }
                    }
                    for kind in vulpes_core::LightKind::ALL {
                        if ui.button(format!("{} light", kind.label())).clicked() {
                            out.push(Action::AddLight(kind));
                            ui.close();
                        }
                    }
                    if ui.button("Camera").clicked() {
                        out.push(Action::AddCamera);
                        ui.close();
                    }
                    if !meshes.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new("Project meshes")
                                .small()
                                .color(palette::TEXT_MUTED),
                        );
                        for (id, name) in &meshes {
                            if ui.button(name).clicked() {
                                out.push(Action::AddMeshEntity(*id));
                                ui.close();
                            }
                        }
                    }
                });
                ui.label(
                    RichText::new("Drag rows to re-parent")
                        .small()
                        .color(palette::TEXT_FAINT),
                );
            });
        }
        ui.add_space(spacing::XS);
        let selected = session.selected_entity;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let env_selected = session.focus == crate::model::Focus::Environment;
                if ui
                    .selectable_label(env_selected, RichText::new("Environment").italics())
                    .on_hover_text("Sky colours and ambient light of this scene")
                    .clicked()
                {
                    out.push(Action::FocusEnvironment);
                }
                if doc.current.entities.is_empty() {
                    ui.label(
                        RichText::new("The scene is empty. Use \"Add\" to place objects.")
                            .color(palette::TEXT_MUTED),
                    );
                }
                entity_tree(ui, &doc.current, None, selected, editable, 0, &mut out);
                // The empty space below the tree: drop here to un-parent.
                let h = ui.available_height().max(32.0);
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
                if editable && egui::DragAndDrop::has_payload_of_type::<EntityId>(ui.ctx()) {
                    ui.painter().text(
                        rect.left_top() + egui::vec2(4.0, 4.0),
                        egui::Align2::LEFT_TOP,
                        "Drop here to move to the top level",
                        egui::FontId::proportional(12.0),
                        palette::TEXT_FAINT,
                    );
                }
                if let Some(p) = r.dnd_release_payload::<EntityId>() {
                    out.push(Action::Reparent(*p, None));
                }
                if let Some(p) = r.dnd_release_payload::<AssetPayload>() {
                    push_drop(&mut out, *p, None);
                }
                if r.clicked() {
                    out.push(Action::SelectEntity(None));
                }
            });
        self.actions.extend(out);
    }

    pub(super) fn scene_view_tab(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        let Some(session) = &self.model.session else {
            return;
        };
        let Some(doc) = &session.scene else {
            return;
        };
        let (Some(view), Some(rs)) = (&mut self.scene_view, render_state) else {
            widgets::empty_state(
                ui,
                "3D view unavailable",
                "The GPU renderer could not be started; see the Log panel.",
                None,
            );
            return;
        };
        let problems = view.info().problems.clone();
        ui.horizontal(|ui| {
            for (mode, label, key) in vulpes_ui::gizmo::GizmoMode::ALL {
                ui.selectable_value(&mut view.gizmo_mode, mode, label)
                    .on_hover_text(format!("{key} — drag the coloured handles"));
            }
            ui.separator();
            if widgets::primary_button(ui, "Run ▶")
                .on_hover_text("F5 — run the saved scene in Vulpes Player")
                .clicked()
            {
                self.actions.push(Action::Request(Pending::RunScene));
            }
            if ui
                .button("Frame")
                .on_hover_text("F — show the selected object, or the whole scene")
                .clicked()
            {
                self.actions.push(Action::Frame);
            }
            ui.label(
                RichText::new(
                    "Drag to orbit · Shift+drag or middle-drag to pan · scroll to zoom · click to select",
                )
                .small()
                .color(palette::TEXT_FAINT),
            );
            if !problems.is_empty() {
                ui.label(
                    RichText::new(format!("{} problem(s)", problems.len())).color(palette::ORANGE),
                )
                .on_hover_text(problems.join("\n"));
            }
        });
        ui.add_space(spacing::XS);
        let overrides: Vec<&vulpes_core::Material> =
            session.doc.iter().map(|d| &d.current).collect();
        let event = view.show(
            ui,
            rs,
            session.project.root(),
            &doc.current,
            &session.db,
            &overrides,
            session.selected_entity,
            !doc.is_read_only(),
        );
        if let Some(clicked) = event.clicked {
            self.actions.push(Action::SelectEntity(clicked));
        }
        if let Some((id, local)) = event.transform {
            self.actions.push(Action::SetLocalTransform(id, local));
        }
        if let Some((payload, target)) = event.dropped {
            push_drop(&mut self.actions, payload, target);
        }
    }

    pub(super) fn environment_inspector(&mut self, ui: &mut Ui) {
        let Some(doc) = self.model.scene_mut() else {
            return;
        };
        let read_only = doc.is_read_only();
        let scene = &mut doc.current;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_enabled_ui(!read_only, |ui| {
                widgets::section_header(ui, "Environment");
                let mut enabled = scene.environment.is_some();
                if ui
                    .checkbox(&mut enabled, "Sky and ambient light")
                    .on_hover_text(
                        "Off: the neutral editor lighting and background are used",
                    )
                    .changed()
                {
                    scene.environment = enabled.then(vulpes_core::Environment::default);
                }
                if let Some(env) = &mut scene.environment {
                    egui::Grid::new("environment")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            for (label, color) in [
                                ("Sky", &mut env.sky_color),
                                ("Horizon", &mut env.horizon_color),
                                ("Ground", &mut env.ground_color),
                            ] {
                                widgets::property_label(ui, label);
                                ui.color_edit_button_rgb(color);
                                ui.end_row();
                            }
                            widgets::property_label(ui, "Intensity");
                            ui.add(
                                egui::DragValue::new(&mut env.intensity)
                                    .speed(0.01)
                                    .range(0.0..=10.0),
                            );
                            ui.end_row();
                            widgets::property_label(ui, "Exposure");
                            let max = vulpes_core::scene::MAX_EXPOSURE;
                            ui.add(
                                egui::DragValue::new(&mut env.exposure)
                                    .speed(0.05)
                                    .range(-max..=max)
                                    .suffix(" EV"),
                            )
                            .on_hover_text(
                                "Brightness of the whole image: +1 EV doubles it, -1 EV halves it",
                            );
                            ui.end_row();
                        });
                    ui.label(
                        RichText::new(
                            "Seen as the background in the scene view and the player; lights every object softly and shows in reflections.",
                        )
                        .small()
                        .color(palette::TEXT_FAINT),
                    );
                    if ui.small_button("Reset to defaults").clicked() {
                        *env = vulpes_core::Environment::default();
                    }
                }
            });
        });
        if material_editor::interaction_finished(ui.ctx()) {
            doc.commit();
        }
    }

    pub(super) fn entity_inspector(&mut self, ui: &mut Ui) {
        let meshes = self.model.assets_of(vulpes_core::AssetKind::Mesh);
        let materials = self.model.assets_of(vulpes_core::AssetKind::Material);
        let Some(session) = &mut self.model.session else {
            return;
        };
        let Some(id) = session.selected_entity else {
            return;
        };
        let Some(doc) = &mut session.scene else {
            return;
        };
        let read_only = doc.is_read_only();
        let mut out = Vec::new();
        let issues: Vec<String> = match doc.current.entity(id) {
            Some(e) => {
                let needle = format!("'{}'", e.name);
                doc.issues()
                    .into_iter()
                    .filter(|i| i.message.contains(&needle))
                    .map(|i| i.message)
                    .collect()
            }
            None => return,
        };
        // Whose rigid body this entity's collider belongs to.
        let owner_name = doc
            .current
            .collider_owners()
            .get(&id)
            .copied()
            .flatten()
            .and_then(|o| doc.current.entity(o).map(|b| (o, b.name.clone())));
        let Some(e) = doc.current.entity_mut(id) else {
            return;
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_enabled_ui(!read_only, |ui| {
                widgets::section_header(ui, "Entity");
                egui::Grid::new("entity-general")
                    .num_columns(2)
                    .spacing([spacing::MD, spacing::SM])
                    .min_col_width(90.0)
                    .show(ui, |ui| {
                        widgets::property_label(ui, "Name");
                        ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(200.0));
                        ui.end_row();
                    });

                widgets::section_header(ui, "Transform");
                egui::Grid::new("entity-transform")
                    .num_columns(2)
                    .spacing([spacing::MD, spacing::SM])
                    .min_col_width(90.0)
                    .show(ui, |ui| {
                        vec3_row(ui, "Position", &mut e.translation, 0.01);
                        let q = Quat::from_array(e.rotation);
                        let q = if q.is_finite() && q.length_squared() > 1e-12 {
                            q.normalize()
                        } else {
                            Quat::IDENTITY
                        };
                        let (y, x, z) = q.to_euler(EulerRot::YXZ);
                        // `+ 0.0` turns -0.0 into 0.0 for display.
                        let mut deg = [
                            x.to_degrees() + 0.0,
                            y.to_degrees() + 0.0,
                            z.to_degrees() + 0.0,
                        ];
                        let before = deg;
                        vec3_row(ui, "Rotation (°)", &mut deg, 0.5);
                        if deg != before {
                            e.rotation = Quat::from_euler(
                                EulerRot::YXZ,
                                deg[1].to_radians(),
                                deg[0].to_radians(),
                                deg[2].to_radians(),
                            )
                            .to_array();
                        }
                        vec3_row(ui, "Scale", &mut e.scale, 0.01);
                    });

                if let Some(r) = &mut e.mesh_renderer {
                    widgets::section_header(ui, "Mesh renderer");
                    let mut remove = false;
                    egui::Grid::new("entity-mesh")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            widgets::property_label(ui, "Mesh");
                            if let Some(Some(m)) =
                                picker(ui, "mesh-pick", Some(r.mesh), &meshes, None)
                            {
                                r.mesh = m;
                            }
                            ui.end_row();
                            widgets::property_label(ui, "Material");
                            ui.horizontal(|ui| {
                                if let Some(m) = picker(
                                    ui,
                                    "material-pick",
                                    r.material,
                                    &materials,
                                    Some("Default (grey)"),
                                ) {
                                    r.material = m;
                                }
                                if let Some(m) = r.material
                                    && ui
                                        .small_button("Edit")
                                        .on_hover_text("Show this material in the Inspector")
                                        .clicked()
                                {
                                    out.push(Action::Request(Pending::Select(m)));
                                }
                            });
                            ui.end_row();
                        });
                    if ui.small_button("Remove mesh renderer").clicked() {
                        remove = true;
                    }
                    if remove {
                        e.mesh_renderer = None;
                    }
                }

                if let Some(l) = &mut e.light {
                    widgets::section_header(ui, "Light");
                    let mut remove = false;
                    egui::Grid::new("entity-light")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            widgets::property_label(ui, "Type");
                            let mut kind = l.kind;
                            egui::ComboBox::from_id_salt("light-kind")
                                .selected_text(kind.label())
                                .show_ui(ui, |ui| {
                                    for k in vulpes_core::LightKind::ALL {
                                        ui.selectable_value(&mut kind, k, k.label());
                                    }
                                });
                            if kind != l.kind {
                                l.set_kind(kind);
                            }
                            ui.end_row();
                            if l.kind != vulpes_core::LightKind::Directional {
                                widgets::property_label(ui, "Range");
                                let mut range = l.range();
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut range)
                                            .speed(0.05)
                                            .range(0.01..=10_000.0)
                                            .suffix(" m"),
                                    )
                                    .changed()
                                {
                                    l.range = Some(range);
                                }
                                ui.end_row();
                            }
                            if l.kind == vulpes_core::LightKind::Spot {
                                let (mut inner, mut outer) = l.cone_degrees();
                                widgets::property_label(ui, "Cone");
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("inner").small().color(palette::TEXT_FAINT),
                                    );
                                    let a = ui.add(
                                        egui::DragValue::new(&mut inner)
                                            .speed(0.2)
                                            .range(0.0..=89.0)
                                            .suffix("°"),
                                    );
                                    ui.label(
                                        RichText::new("outer").small().color(palette::TEXT_FAINT),
                                    );
                                    let b = ui.add(
                                        egui::DragValue::new(&mut outer)
                                            .speed(0.2)
                                            .range(0.1..=89.0)
                                            .suffix("°"),
                                    );
                                    if a.changed() || b.changed() {
                                        l.inner_cone_degrees = Some(inner.min(outer));
                                        l.outer_cone_degrees = Some(outer);
                                    }
                                });
                                ui.end_row();
                            }
                            widgets::property_label(ui, "Color");
                            ui.color_edit_button_rgb(&mut l.color);
                            ui.end_row();
                            widgets::property_label(ui, "Intensity");
                            ui.add(
                                egui::DragValue::new(&mut l.intensity)
                                    .speed(0.05)
                                    .range(0.0..=100.0),
                            );
                            ui.end_row();
                        });
                    ui.label(
                        RichText::new(match l.kind {
                            vulpes_core::LightKind::Point => {
                                "Shines in every direction; fades to zero at its range."
                            }
                            _ => "Shines along the entity's −Z axis; rotate it to aim.",
                        })
                        .small()
                        .color(palette::TEXT_FAINT),
                    );
                    if ui.small_button("Remove light").clicked() {
                        remove = true;
                    }
                    if remove {
                        e.light = None;
                    }
                }

                if let Some(c) = &mut e.camera {
                    widgets::section_header(ui, "Camera");
                    let mut remove = false;
                    egui::Grid::new("entity-camera")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            widgets::property_label(ui, "Field of view");
                            ui.add(
                                egui::DragValue::new(&mut c.fov_y_degrees)
                                    .speed(0.5)
                                    .range(1.0..=170.0)
                                    .suffix("°"),
                            );
                            ui.end_row();
                        });
                    ui.label(
                        RichText::new(
                            "Vulpes Player starts at the first camera, looking along −Z.",
                        )
                        .small()
                        .color(palette::TEXT_FAINT),
                    );
                    if ui.small_button("Remove camera").clicked() {
                        remove = true;
                    }
                    if remove {
                        e.camera = None;
                    }
                }

                if let Some(b) = &mut e.rigid_body {
                    widgets::section_header(ui, "Rigid body");
                    let mut remove = false;
                    egui::Grid::new("entity-body")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            widgets::property_label(ui, "Type");
                            egui::ComboBox::from_id_salt("body-kind")
                                .selected_text(b.kind.label())
                                .show_ui(ui, |ui| {
                                    for k in BodyKind::ALL {
                                        ui.selectable_value(&mut b.kind, k, k.label());
                                    }
                                });
                            ui.end_row();
                            if b.kind == BodyKind::Dynamic {
                                widgets::property_label(ui, "Mass");
                                ui.add(
                                    egui::DragValue::new(&mut b.mass)
                                        .speed(0.05)
                                        .range(0.001..=1_000_000.0)
                                        .suffix(" kg"),
                                );
                                ui.end_row();
                            }
                        });
                    ui.label(
                        RichText::new(match b.kind {
                            BodyKind::Dynamic => {
                                "Falls and collides in Vulpes Player, with its children. \
                                 Colliders on it and its children give it its shape."
                            }
                            BodyKind::Static => "Never moves; other bodies collide with it.",
                            BodyKind::Kinematic => {
                                "Moved only by game logic; pushes dynamic bodies. \
                                 It stays in place until scripting exists."
                            }
                        })
                        .small()
                        .color(palette::TEXT_FAINT),
                    );
                    if ui.small_button("Remove rigid body").clicked() {
                        remove = true;
                    }
                    if remove {
                        e.rigid_body = None;
                    }
                }

                if let Some(c) = &mut e.collider {
                    widgets::section_header(ui, "Collider");
                    let mut remove = false;
                    egui::Grid::new("entity-collider")
                        .num_columns(2)
                        .spacing([spacing::MD, spacing::SM])
                        .min_col_width(90.0)
                        .show(ui, |ui| {
                            widgets::property_label(ui, "Shape");
                            let mut shape = c.shape;
                            egui::ComboBox::from_id_salt("collider-shape")
                                .selected_text(shape.label())
                                .show_ui(ui, |ui| {
                                    for k in ColliderShape::ALL {
                                        ui.selectable_value(&mut shape, k, k.label());
                                    }
                                });
                            if shape != c.shape {
                                c.set_shape(shape);
                            }
                            ui.end_row();
                            match c.shape {
                                ColliderShape::Box => {
                                    let mut size = c.size();
                                    vec3_row(ui, "Size", &mut size, 0.01);
                                    if size != c.size() {
                                        c.size = Some(size.map(|x| x.max(0.0)));
                                    }
                                }
                                ColliderShape::Sphere | ColliderShape::Capsule => {
                                    widgets::property_label(ui, "Radius");
                                    let mut r = c.radius();
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut r)
                                                .speed(0.01)
                                                .range(0.0..=10_000.0)
                                                .suffix(" m"),
                                        )
                                        .changed()
                                    {
                                        c.radius = Some(r);
                                    }
                                    ui.end_row();
                                }
                            }
                            if c.shape == ColliderShape::Capsule {
                                widgets::property_label(ui, "Height")
                                    .on_hover_text("Between the centres of the two end spheres");
                                let mut h = c.height();
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut h)
                                            .speed(0.01)
                                            .range(0.0..=10_000.0)
                                            .suffix(" m"),
                                    )
                                    .changed()
                                {
                                    c.height = Some(h);
                                }
                                ui.end_row();
                            }
                            vec3_row(ui, "Center", &mut c.center, 0.01);
                            widgets::property_label(ui, "Friction");
                            ui.add(
                                egui::DragValue::new(&mut c.friction)
                                    .speed(0.01)
                                    .range(0.0..=10.0),
                            );
                            ui.end_row();
                            widgets::property_label(ui, "Bounciness");
                            ui.add(
                                egui::DragValue::new(&mut c.restitution)
                                    .speed(0.01)
                                    .range(0.0..=1.0),
                            );
                            ui.end_row();
                        });
                    let note = match &owner_name {
                        Some((o, _)) if *o == id => "Part of this object's rigid body.".to_string(),
                        Some((_, name)) => format!("Moves with the rigid body of '{name}'."),
                        None => "Static: no rigid body on this object or its parents.".to_string(),
                    };
                    ui.label(RichText::new(note).small().color(palette::TEXT_FAINT));
                    ui.horizontal(|ui| {
                        if e.mesh_renderer.is_some()
                            && ui
                                .small_button("Fit to mesh")
                                .on_hover_text("Resize the shape to enclose the object's mesh")
                                .clicked()
                        {
                            out.push(Action::FitCollider(id));
                        }
                        if ui.small_button("Remove collider").clicked() {
                            remove = true;
                        }
                    });
                    if remove {
                        e.collider = None;
                    }
                }

                ui.add_space(spacing::SM);
                ui.horizontal(|ui| {
                    let can_mesh = e.mesh_renderer.is_none() && !meshes.is_empty();
                    let can_light = e.light.is_none();
                    let can_camera = e.camera.is_none();
                    let can_body = e.rigid_body.is_none();
                    let can_collider = e.collider.is_none();
                    if can_mesh || can_light || can_camera || can_body || can_collider {
                        ui.menu_button("Add component ▾", |ui| {
                            if can_mesh && ui.button("Mesh renderer").clicked() {
                                e.mesh_renderer = Some(MeshRenderer {
                                    mesh: meshes[0].0,
                                    material: None,
                                });
                                ui.close();
                            }
                            if can_light && ui.button("Light").clicked() {
                                e.light = Some(Light::default());
                                ui.close();
                            }
                            if can_camera && ui.button("Camera").clicked() {
                                e.camera = Some(vulpes_core::Camera::default());
                                ui.close();
                            }
                            if can_body && ui.button("Rigid body").clicked() {
                                e.rigid_body = Some(RigidBody::default());
                                ui.close();
                            }
                            if can_collider && ui.button("Collider").clicked() {
                                out.push(Action::AddCollider(id));
                                ui.close();
                            }
                        });
                    }
                    if ui.button("Duplicate").clicked() {
                        out.push(Action::DuplicateEntity(id));
                    }
                    if widgets::danger_button(ui, "Delete").clicked() {
                        out.push(Action::DeleteEntity(id));
                    }
                });
            });
            if !issues.is_empty() {
                widgets::section_header(ui, "Problems");
                for issue in &issues {
                    ui.add(egui::Label::new(RichText::new(issue).color(palette::ORANGE)).wrap());
                }
            }
        });
        if material_editor::interaction_finished(ui.ctx()) {
            doc.commit();
        }
        self.actions.extend(out);
    }
}
