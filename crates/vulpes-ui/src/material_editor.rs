//! The material property editor shared by Material Studio and the Editor's
//! inspector: every glTF metallic-roughness property of master prompt §0.5.

use egui::{RichText, Ui};
use vulpes_core::{AlphaMode, Material, ProjectPath, TextureSlot};

use crate::theme::{palette, spacing};
use crate::widgets;

/// Inputs for [`material_properties`].
#[derive(Debug, Clone, Copy)]
pub struct PropertyContext<'a> {
    /// Images in the project that can be assigned as textures.
    pub images: &'a [ProjectPath],
    /// Disable editing (material locked by another tool).
    pub read_only: bool,
    /// Texture problems to show next to their slot.
    pub texture_errors: &'a [(TextureSlot, String)],
}

/// What the user asked for that the application must handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PropertyResponse {
    /// The user wants to import an image file into the project and assign
    /// it to this slot (the app shows a file dialog).
    pub import_into: Option<TextureSlot>,
}

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    widgets::property_label(ui, label);
    add(ui);
    ui.end_row();
}

fn unit_slider(ui: &mut Ui, value: &mut f32) {
    ui.add(egui::Slider::new(value, 0.0..=1.0).fixed_decimals(2));
}

fn texture_slot(
    ui: &mut Ui,
    material: &mut Material,
    slot: TextureSlot,
    cx: &PropertyContext<'_>,
    response: &mut PropertyResponse,
) {
    widgets::property_label(ui, "Texture");
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let current = material.texture(slot).cloned();
            match &current {
                Some(p) => {
                    ui.label(RichText::new(p.file_name()).monospace())
                        .on_hover_text(p.as_str());
                }
                None => {
                    ui.label(RichText::new("None").color(palette::TEXT_FAINT));
                }
            }
            ui.menu_button("Choose", |ui| {
                ui.set_min_width(240.0);
                if cx.images.is_empty() {
                    ui.label(
                        RichText::new("No PNG or JPEG images in this project yet.")
                            .color(palette::TEXT_MUTED),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for image in cx.images {
                                let selected = current.as_ref() == Some(image);
                                if ui.selectable_label(selected, image.as_str()).clicked() {
                                    *material.texture_mut(slot) = Some(image.clone());
                                    ui.close();
                                }
                            }
                        });
                }
                ui.separator();
                if ui.button("Import image…").clicked() {
                    response.import_into = Some(slot);
                    ui.close();
                }
            });
            if current.is_some() && ui.button("Clear").clicked() {
                *material.texture_mut(slot) = None;
            }
        });
        for (s, error) in cx.texture_errors {
            if *s == slot {
                ui.add(egui::Label::new(RichText::new(error).small().color(palette::ERROR)).wrap());
            }
        }
    });
    ui.end_row();
}

/// Draws the property editor. Edits are applied to `material` directly;
/// the caller commits an undo step when the interaction ends.
pub fn material_properties(
    ui: &mut Ui,
    material: &mut Material,
    cx: &PropertyContext<'_>,
) -> PropertyResponse {
    let mut response = PropertyResponse::default();
    ui.add_enabled_ui(!cx.read_only, |ui| {
        let grid = |ui: &mut Ui, id: &str, body: &mut dyn FnMut(&mut Ui)| {
            egui::Grid::new(id)
                .num_columns(2)
                .spacing([spacing::MD, spacing::SM])
                .min_col_width(110.0)
                .show(ui, |ui| body(ui));
        };

        widgets::section_header(ui, "General");
        grid(ui, "mat-general", &mut |ui| {
            row(ui, "Name", |ui| {
                ui.add(egui::TextEdit::singleline(&mut material.name).desired_width(200.0));
            });
        });

        widgets::section_header(ui, "Base color");
        grid(ui, "mat-base", &mut |ui| {
            row(ui, "Color", |ui| {
                ui.horizontal(|ui| {
                    ui.color_edit_button_rgba_unmultiplied(&mut material.base_color_factor);
                    let [r, g, b, a] = material.base_color_factor;
                    ui.label(
                        RichText::new(format!("{r:.2} {g:.2} {b:.2} · α {a:.2}"))
                            .monospace()
                            .small()
                            .color(palette::TEXT_MUTED),
                    );
                });
            });
            texture_slot(ui, material, TextureSlot::BaseColor, cx, &mut response);
        });

        widgets::section_header(ui, "Metallic / roughness");
        grid(ui, "mat-mr", &mut |ui| {
            row(ui, "Metallic", |ui| {
                unit_slider(ui, &mut material.metallic_factor)
            });
            row(ui, "Roughness", |ui| {
                unit_slider(ui, &mut material.roughness_factor)
            });
            texture_slot(
                ui,
                material,
                TextureSlot::MetallicRoughness,
                cx,
                &mut response,
            );
        });

        widgets::section_header(ui, "Normal map");
        grid(ui, "mat-normal", &mut |ui| {
            row(ui, "Scale", |ui| {
                ui.add(
                    egui::DragValue::new(&mut material.normal_scale)
                        .speed(0.01)
                        .range(-4.0..=4.0)
                        .fixed_decimals(2),
                );
            });
            texture_slot(ui, material, TextureSlot::Normal, cx, &mut response);
        });

        widgets::section_header(ui, "Occlusion");
        grid(ui, "mat-occlusion", &mut |ui| {
            row(ui, "Strength", |ui| {
                unit_slider(ui, &mut material.occlusion_strength)
            });
            texture_slot(ui, material, TextureSlot::Occlusion, cx, &mut response);
        });

        widgets::section_header(ui, "Emissive");
        grid(ui, "mat-emissive", &mut |ui| {
            row(ui, "Color", |ui| {
                ui.color_edit_button_rgb(&mut material.emissive_factor);
            });
            texture_slot(ui, material, TextureSlot::Emissive, cx, &mut response);
        });

        widgets::section_header(ui, "Alpha and faces");
        grid(ui, "mat-alpha", &mut |ui| {
            row(ui, "Alpha mode", |ui| {
                egui::ComboBox::from_id_salt("alpha-mode")
                    .selected_text(material.alpha_mode.label())
                    .show_ui(ui, |ui| {
                        for mode in AlphaMode::ALL {
                            ui.selectable_value(&mut material.alpha_mode, mode, mode.label());
                        }
                    });
            });
            if material.alpha_mode == AlphaMode::Mask {
                row(ui, "Alpha cutoff", |ui| {
                    unit_slider(ui, &mut material.alpha_cutoff)
                });
            }
            row(ui, "Double-sided", |ui| {
                ui.checkbox(&mut material.double_sided, "Render back faces");
            });
        });
    });
    response
}

/// Returns `true` when the current interaction has ended, i.e. edits made
/// so far should become one undo step: no pointer button is held and no
/// text field is being edited.
pub fn interaction_finished(ctx: &egui::Context) -> bool {
    !ctx.input(|i| i.pointer.any_down()) && ctx.memory(|m| m.focused().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_all_sections() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx, 1.0);
        let mut m = Material::new("Steel");
        m.alpha_mode = AlphaMode::Mask;
        m.base_color_texture = Some(ProjectPath::new("assets/textures/a.png").unwrap());
        let images = [ProjectPath::new("assets/textures/a.png").unwrap()];
        let errors = [(TextureSlot::BaseColor, "missing".to_string())];
        for read_only in [false, true] {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let cx = PropertyContext {
                    images: &images,
                    read_only,
                    texture_errors: &errors,
                };
                let r = material_properties(ui, &mut m, &cx);
                assert_eq!(r, PropertyResponse::default());
            });
            out.textures_delta.clear();
        }
        assert!(interaction_finished(&ctx));
    }
}
