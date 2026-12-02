//! Vulpes Technical Studio theme and shared egui widgets (ADR 0009).
//!
//! Every Vulpes application calls [`theme::install`] at startup and builds
//! its UI from [`widgets`], so the Hub, the Editor and the focused tools
//! look like one ecosystem.

pub mod branding;
pub mod gizmo;
pub mod input;
pub mod material_editor;
pub mod project_picker;
pub mod scene_view;
pub mod shell;
pub mod testing;
pub mod theme;
pub mod viewport;
pub mod widgets;

pub use theme::{install, palette, spacing};
pub use widgets::{ConfirmDialog, DialogResult, Notifications, Tone};
