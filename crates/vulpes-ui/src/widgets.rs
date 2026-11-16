//! Shared widgets: headers, badges, buttons, empty/error states, confirm
//! dialogs and transient notifications. Every Vulpes application uses these
//! so the ecosystem looks and behaves consistently.

use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Response, RichText, Sense,
    Stroke, Ui, Vec2, WidgetText,
};

use crate::theme::{RADIUS, heading_family, palette, spacing};

/// Semantic tone for badges, banners and notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Error,
}

impl Tone {
    /// Foreground color for this tone.
    pub fn color(self) -> Color32 {
        match self {
            Tone::Neutral => palette::TEXT_MUTED,
            Tone::Accent => palette::ACCENT,
            Tone::Success => palette::SUCCESS,
            Tone::Warning => palette::ORANGE,
            Tone::Error => palette::ERROR,
        }
    }
}

/// A section title: small caps-like muted label with a hairline below.
pub fn section_header(ui: &mut Ui, title: &str) {
    ui.add_space(spacing::XS);
    ui.label(
        RichText::new(title.to_uppercase())
            .size(11.5)
            .color(palette::TEXT_MUTED)
            .strong(),
    );
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0, palette::BORDER),
    );
    ui.add_space(spacing::XS);
}

/// A page/dialog title in the heading font.
pub fn title(ui: &mut Ui, text: &str) -> Response {
    ui.label(
        RichText::new(text)
            .family(heading_family())
            .size(22.0)
            .color(palette::TEXT),
    )
}

/// A small rounded status label.
pub fn badge(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let color = tone.color();
    Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(color));
        })
        .response
}

/// A colored dot (status indicator) followed by text.
pub fn status_dot(ui: &mut Ui, text: impl Into<WidgetText>, tone: Tone) -> Response {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.0, tone.color());
        ui.label(text);
    })
    .response
}

/// The primary (accent-filled) button. Use at most one per view.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let button = egui::Button::new(RichText::new(text).color(palette::ON_FILL).strong())
        .fill(palette::ACCENT_FILL)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS));
    let response = ui.add(button);
    if response.hovered() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(RADIUS),
            Stroke::new(1.0, palette::ACCENT_FILL_HOVER),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// A button for destructive actions (error-tinted outline).
pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(palette::ERROR))
            .fill(palette::BG_RAISED)
            .stroke(Stroke::new(1.0, palette::ERROR.gamma_multiply(0.6))),
    )
}

/// An empty state: a title, an explanation and an optional action.
/// Returns `true` when the action button was clicked.
pub fn empty_state(ui: &mut Ui, title: &str, body: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(spacing::XL);
        ui.label(
            RichText::new(title)
                .family(heading_family())
                .size(17.0)
                .color(palette::TEXT),
        );
        ui.add_space(spacing::XS);
        ui.label(RichText::new(body).color(palette::TEXT_MUTED));
        if let Some(action) = action {
            ui.add_space(spacing::MD);
            clicked = primary_button(ui, action).clicked();
        }
        ui.add_space(spacing::XL);
    });
    clicked
}

/// An inline banner for errors/warnings that need the user's attention.
/// Returns `true` when the user dismissed it. For a state that stays true
/// until something changes (read-only, file missing), use [`callout`].
pub fn banner(ui: &mut Ui, tone: Tone, title: &str, message: &str) -> bool {
    let mut dismissed = false;
    message_frame(ui, tone, title, message, |ui| {
        if ui
            .small_button("Dismiss")
            .on_hover_text("Hide this message")
            .clicked()
        {
            dismissed = true;
        }
    });
    dismissed
}

/// An inline message describing a persistent state; it has no dismiss
/// button and disappears when the state ends.
pub fn callout(ui: &mut Ui, tone: Tone, title: &str, message: &str) {
    message_frame(ui, tone, title, message, |_| {});
}

fn message_frame(
    ui: &mut Ui,
    tone: Tone,
    title: &str,
    message: &str,
    actions: impl FnOnce(&mut Ui),
) {
    let color = tone.color();
    Frame::new()
        .fill(color.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).color(color).strong());
                    if !message.is_empty() {
                        ui.add(
                            egui::Label::new(RichText::new(message).color(palette::TEXT)).wrap(),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Min), actions);
            });
        });
}

/// Result of showing a [`ConfirmDialog`] for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogResult {
    /// Still open.
    Open,
    /// The user confirmed.
    Confirmed,
    /// The user cancelled (button, Escape or click outside).
    Cancelled,
}

/// A modal confirmation dialog. Keep the struct in your app state while it
/// is open and call [`ConfirmDialog::show`] every frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmDialog {
    /// Dialog title.
    pub title: String,
    /// What will happen, in plain words.
    pub message: String,
    /// Label of the confirming button, e.g. "Remove from list".
    pub confirm_label: String,
    /// Label of the cancel button.
    pub cancel_label: String,
    /// Destructive action: the confirm button is styled as dangerous.
    pub destructive: bool,
}

impl ConfirmDialog {
    /// A new non-destructive dialog.
    pub fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        confirm: impl Into<String>,
    ) -> Self {
        ConfirmDialog {
            title: title.into(),
            message: message.into(),
            confirm_label: confirm.into(),
            cancel_label: "Cancel".into(),
            destructive: false,
        }
    }

    /// Marks the action as destructive.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Sets the cancel label.
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = label.into();
        self
    }

    /// Shows the dialog for this frame.
    pub fn show(&self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Open;
        let modal = egui::Modal::new(Id::new(("vulpes-confirm", &self.title)))
            .backdrop_color(Color32::from_black_alpha(140))
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(
                    RichText::new(&self.title)
                        .family(heading_family())
                        .size(17.0),
                );
                ui.add_space(spacing::SM);
                ui.add(egui::Label::new(RichText::new(&self.message).color(palette::TEXT)).wrap());
                ui.add_space(spacing::MD);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm = if self.destructive {
                        danger_button(ui, &self.confirm_label)
                    } else {
                        primary_button(ui, &self.confirm_label)
                    };
                    if confirm.clicked() {
                        result = DialogResult::Confirmed;
                    }
                    if ui.button(&self.cancel_label).clicked() {
                        result = DialogResult::Cancelled;
                    }
                });
            });
        if result == DialogResult::Open && modal.should_close() {
            result = DialogResult::Cancelled;
        }
        result
    }
}

/// A transient message shown in the bottom-right corner.
#[derive(Debug, Clone)]
struct Toast {
    tone: Tone,
    text: String,
    until: Instant,
}

/// Queue of transient notifications ("Saved", "Material reloaded", …).
/// Errors that need action belong in a [`banner`] or dialog instead.
#[derive(Debug, Default)]
pub struct Notifications {
    toasts: Vec<Toast>,
}

impl Notifications {
    /// How long a notification stays visible.
    pub const DURATION: Duration = Duration::from_secs(4);

    /// Adds a notification.
    pub fn push(&mut self, tone: Tone, text: impl Into<String>) {
        self.toasts.push(Toast {
            tone,
            text: text.into(),
            until: Instant::now() + Self::DURATION,
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    /// Number of visible notifications.
    pub fn len(&self) -> usize {
        self.toasts.len()
    }

    /// Whether no notification is visible.
    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    /// Draws the notifications and expires old ones.
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(Id::new("vulpes-notifications"))
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                for toast in &self.toasts {
                    Frame::popup(ui.style())
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            status_dot(
                                ui,
                                RichText::new(&toast.text).color(palette::TEXT),
                                toast.tone,
                            );
                        });
                    ui.add_space(spacing::XS);
                }
            });
        if let Some(next) = self.toasts.iter().map(|t| t.until).min() {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
    }
}

/// A label for a key-value row in inspectors.
pub fn property_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).color(palette::TEXT_MUTED))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mut f: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx, 1.0);
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| f(ui));
            out.textures_delta.clear();
        }
    }

    #[test]
    fn widgets_render_without_panicking() {
        run(|ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                section_header(ui, "Projects");
                title(ui, "Vulpes Hub");
                for tone in [
                    Tone::Neutral,
                    Tone::Accent,
                    Tone::Success,
                    Tone::Warning,
                    Tone::Error,
                ] {
                    badge(ui, "badge", tone);
                    status_dot(ui, "status", tone);
                }
                primary_button(ui, "Create");
                danger_button(ui, "Delete");
                assert!(!empty_state(
                    ui,
                    "Nothing here",
                    "Create something.",
                    Some("Create")
                ));
                assert!(!banner(ui, Tone::Error, "Failed", "Details"));
                property_label(ui, "Roughness");
            });
        });
    }

    #[test]
    fn confirm_dialog_starts_open() {
        let dialog = ConfirmDialog::new("Remove?", "Only from the list.", "Remove").destructive();
        run(|ui| {
            assert_eq!(dialog.show(ui.ctx()), DialogResult::Open);
        });
    }

    #[test]
    fn notifications_queue_is_bounded() {
        let mut n = Notifications::default();
        for i in 0..8 {
            n.push(Tone::Success, format!("saved {i}"));
        }
        assert_eq!(n.len(), 5);
        run(|ui| n.show(ui.ctx()));
        assert_eq!(n.len(), 5, "not yet expired");
    }
}
