//! Window setup shared by the Vulpes GUI applications.

use std::sync::Arc;

/// Native window options for a Vulpes application.
///
/// No window icon is set: Vulpes has no logo yet (creating one is the
/// owner's decision), and the egui default icon would misrepresent the
/// product.
pub fn native_options(
    title: &str,
    app_id: &str,
    size: [f32; 2],
    min_size: [f32; 2],
) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id(app_id)
            .with_inner_size(size)
            .with_min_inner_size(min_size)
            .with_icon(Arc::new(egui::IconData::default())),
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        ..Default::default()
    }
}

/// Background clear color matching the theme.
pub fn clear_color() -> [f32; 4] {
    crate::palette::BG_APP.to_normalized_gamma_f32()
}
