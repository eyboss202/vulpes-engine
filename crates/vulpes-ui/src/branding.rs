//! The Vulpes logo: window icon and in-app image.
//!
//! The images in `assets/logo/` are derived from the owner's master file
//! (`Logo/` at the repository root) by `assets/logo/make_icons.py`. The
//! logo is not covered by the code license (README, ADR 0003).

use egui::{ColorImage, IconData, TextureHandle, TextureOptions, Ui, Vec2};

/// The logo at 256×256 px, transparent outside its rounded square.
pub const LOGO_256_PNG: &[u8] = include_bytes!("../assets/logo/vulpes-logo-256.png");
/// The logo at 64×64 px, for small sizes (sharper than scaling the 256 px image down).
pub const LOGO_64_PNG: &[u8] = include_bytes!("../assets/logo/vulpes-logo-64.png");

/// Decodes an embedded PNG to straight-alpha RGBA8 pixels.
fn decode(png: &[u8]) -> ([u32; 2], Vec<u8>) {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("embedded logo PNG decodes")
        .into_rgba8();
    ([image.width(), image.height()], image.into_raw())
}

/// The window/taskbar icon for every Vulpes application.
pub fn app_icon() -> IconData {
    let ([width, height], rgba) = decode(LOGO_256_PNG);
    IconData {
        rgba,
        width,
        height,
    }
}

/// The logo texture for `size_points`, uploaded once per context and size class.
fn texture(ui: &Ui, size_points: f32) -> TextureHandle {
    let pixels = size_points * ui.ctx().pixels_per_point();
    let (name, png) = if pixels <= 64.0 {
        ("vulpes-logo-64", LOGO_64_PNG)
    } else {
        ("vulpes-logo-256", LOGO_256_PNG)
    };
    let id = egui::Id::new(name);
    if let Some(handle) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle;
    }
    let ([w, h], rgba) = decode(png);
    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    let handle = ui.ctx().load_texture(name, image, TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
    handle
}

/// Shows the logo as a square of `size` points.
pub fn logo(ui: &mut Ui, size: f32) -> egui::Response {
    let texture = texture(ui, size);
    ui.add(egui::Image::new((texture.id(), Vec2::splat(size))))
        .on_hover_text("Vulpes Engine")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_images_are_square_with_transparent_corners_and_opaque_centre() {
        for (png, side) in [(LOGO_256_PNG, 256), (LOGO_64_PNG, 64)] {
            let ([w, h], rgba) = decode(png);
            assert_eq!([w, h], [side, side]);
            let alpha = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
            assert_eq!(alpha(0, 0), 0, "rounded corner is transparent");
            assert_eq!(alpha(w - 1, h - 1), 0);
            assert_eq!(alpha(w / 2, h / 2), 255, "centre is opaque");
        }
    }

    #[test]
    fn app_icon_matches_the_large_logo() {
        let icon = app_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
