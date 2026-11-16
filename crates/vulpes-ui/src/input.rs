//! Input actions on top of egui (ADR 0015): maps [`InputKey`]s to egui
//! keys, modifiers and pointer buttons, and tracks which actions of an
//! [`InputMap`] are held or were just pressed.

use egui::{Event, InputState, Key, PointerButton};
use vulpes_core::{InputKey, InputMap};

/// What an [`InputKey`] is in egui terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EguiInput {
    /// A keyboard key.
    Key(Key),
    /// A modifier (state comes from `InputState::modifiers`).
    Modifier(Modifier),
    /// A mouse button.
    Pointer(PointerButton),
}

/// A modifier key (either side).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    /// Shift.
    Shift,
    /// Control.
    Ctrl,
    /// Alt (Option on macOS).
    Alt,
}

/// Maps an [`InputKey`] to egui.
pub fn to_egui(key: InputKey) -> EguiInput {
    use InputKey as I;
    let k = match key {
        I::Shift => return EguiInput::Modifier(Modifier::Shift),
        I::Ctrl => return EguiInput::Modifier(Modifier::Ctrl),
        I::Alt => return EguiInput::Modifier(Modifier::Alt),
        I::MouseLeft => return EguiInput::Pointer(PointerButton::Primary),
        I::MouseRight => return EguiInput::Pointer(PointerButton::Secondary),
        I::MouseMiddle => return EguiInput::Pointer(PointerButton::Middle),
        I::A => Key::A,
        I::B => Key::B,
        I::C => Key::C,
        I::D => Key::D,
        I::E => Key::E,
        I::F => Key::F,
        I::G => Key::G,
        I::H => Key::H,
        I::I => Key::I,
        I::J => Key::J,
        I::K => Key::K,
        I::L => Key::L,
        I::M => Key::M,
        I::N => Key::N,
        I::O => Key::O,
        I::P => Key::P,
        I::Q => Key::Q,
        I::R => Key::R,
        I::S => Key::S,
        I::T => Key::T,
        I::U => Key::U,
        I::V => Key::V,
        I::W => Key::W,
        I::X => Key::X,
        I::Y => Key::Y,
        I::Z => Key::Z,
        I::Num0 => Key::Num0,
        I::Num1 => Key::Num1,
        I::Num2 => Key::Num2,
        I::Num3 => Key::Num3,
        I::Num4 => Key::Num4,
        I::Num5 => Key::Num5,
        I::Num6 => Key::Num6,
        I::Num7 => Key::Num7,
        I::Num8 => Key::Num8,
        I::Num9 => Key::Num9,
        I::F1 => Key::F1,
        I::F2 => Key::F2,
        I::F3 => Key::F3,
        I::F4 => Key::F4,
        I::F5 => Key::F5,
        I::F6 => Key::F6,
        I::F7 => Key::F7,
        I::F8 => Key::F8,
        I::F9 => Key::F9,
        I::F10 => Key::F10,
        I::F11 => Key::F11,
        I::F12 => Key::F12,
        I::ArrowUp => Key::ArrowUp,
        I::ArrowDown => Key::ArrowDown,
        I::ArrowLeft => Key::ArrowLeft,
        I::ArrowRight => Key::ArrowRight,
        I::Space => Key::Space,
        I::Enter => Key::Enter,
        I::Escape => Key::Escape,
        I::Tab => Key::Tab,
        I::Backspace => Key::Backspace,
        I::Delete => Key::Delete,
        I::Insert => Key::Insert,
        I::Home => Key::Home,
        I::End => Key::End,
        I::PageUp => Key::PageUp,
        I::PageDown => Key::PageDown,
        I::Minus => Key::Minus,
        I::Equals => Key::Equals,
        I::Comma => Key::Comma,
        I::Period => Key::Period,
        I::Slash => Key::Slash,
        I::Backslash => Key::Backslash,
        I::Semicolon => Key::Semicolon,
        I::Quote => Key::Quote,
        I::OpenBracket => Key::OpenBracket,
        I::CloseBracket => Key::CloseBracket,
        I::Backtick => Key::Backtick,
    };
    EguiInput::Key(k)
}

/// Maps an egui key back to an [`InputKey`] (left/right modifier keys
/// become [`InputKey::Shift`], [`InputKey::Ctrl`], [`InputKey::Alt`]).
/// Keys Vulpes cannot bind return `None`.
pub fn from_egui_key(key: Key) -> Option<InputKey> {
    match key {
        Key::ShiftLeft | Key::ShiftRight => Some(InputKey::Shift),
        Key::ControlLeft | Key::ControlRight => Some(InputKey::Ctrl),
        Key::AltLeft | Key::AltRight => Some(InputKey::Alt),
        _ => InputKey::ALL
            .iter()
            .copied()
            .find(|&k| to_egui(k) == EguiInput::Key(key)),
    }
}

/// The first key or mouse button pressed this frame, for "press a key to
/// bind it" fields. Mouse buttons count only when `pointer` is true (the
/// pointer is over the capture field).
pub fn captured_key(input: &InputState, pointer: bool) -> Option<InputKey> {
    let key = input.events.iter().find_map(|e| match e {
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            ..
        } => from_egui_key(*key),
        _ => None,
    });
    if key.is_some() || !pointer {
        return key;
    }
    [
        InputKey::MouseLeft,
        InputKey::MouseRight,
        InputKey::MouseMiddle,
    ]
    .into_iter()
    .find(|&k| matches!(to_egui(k), EguiInput::Pointer(b) if input.pointer.button_pressed(b)))
}

/// Whether `key` is held. Mouse buttons count only when `pointer` is true
/// (e.g. the pointer is over the game view).
pub fn is_down(input: &InputState, key: InputKey, pointer: bool) -> bool {
    match to_egui(key) {
        EguiInput::Key(k) => input.key_down(k),
        EguiInput::Modifier(Modifier::Shift) => input.modifiers.shift,
        EguiInput::Modifier(Modifier::Ctrl) => input.modifiers.ctrl,
        EguiInput::Modifier(Modifier::Alt) => input.modifiers.alt,
        EguiInput::Pointer(b) => pointer && input.pointer.button_down(b),
    }
}

fn pressed_now(input: &InputState, key: InputKey, pointer: bool) -> bool {
    match to_egui(key) {
        EguiInput::Key(k) => input.events.iter().any(
            |e| matches!(e, Event::Key { key, pressed: true, repeat: false, .. } if *key == k),
        ),
        EguiInput::Modifier(_) => false,
        EguiInput::Pointer(b) => pointer && input.pointer.button_pressed(b),
    }
}

/// Which actions are held and which were pressed this frame. Call
/// [`ActionState::update`] once per frame.
#[derive(Debug, Default, Clone)]
pub struct ActionState {
    held: Vec<String>,
    pressed: Vec<String>,
}

impl ActionState {
    /// Reads this frame's input. An action is held while any of its keys
    /// is held, and pressed on the frame it becomes held (a press and
    /// release within one frame also counts).
    pub fn update(&mut self, map: &InputMap, input: &InputState, pointer: bool) {
        let mut held = Vec::new();
        let mut pressed = Vec::new();
        for action in &map.actions {
            let down = action.keys.iter().any(|&k| is_down(input, k, pointer));
            let tapped = action.keys.iter().any(|&k| pressed_now(input, k, pointer));
            let was = self.held.contains(&action.name);
            if (down && !was) || tapped {
                pressed.push(action.name.clone());
            }
            if down {
                held.push(action.name.clone());
            }
        }
        self.held = held;
        self.pressed = pressed;
    }

    /// Whether `action` is held.
    pub fn held(&self, action: &str) -> bool {
        self.held.iter().any(|a| a == action)
    }

    /// Whether `action` was pressed this frame.
    pub fn pressed(&self, action: &str) -> bool {
        self.pressed.iter().any(|a| a == action)
    }

    /// `1` while `positive` is held, `-1` while `negative` is, `0` for both
    /// or neither.
    pub fn axis(&self, negative: &str, positive: &str) -> f32 {
        f32::from(u8::from(self.held(positive))) - f32::from(u8::from(self.held(negative)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vulpes_core::input::actions;

    #[test]
    fn every_key_maps_to_egui_and_back() {
        for &k in InputKey::ALL {
            match to_egui(k) {
                EguiInput::Key(e) => assert_eq!(from_egui_key(e), Some(k), "{k}"),
                EguiInput::Modifier(_) | EguiInput::Pointer(_) => {}
            }
        }
        assert_eq!(from_egui_key(Key::ShiftRight), Some(InputKey::Shift));
        assert_eq!(from_egui_key(Key::F20), None);
    }

    fn key(k: Key, pressed: bool) -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Runs one frame with `events`, then updates `state`.
    fn frame(
        ctx: &egui::Context,
        state: &mut ActionState,
        map: &InputMap,
        events: Vec<Event>,
    ) -> Option<InputKey> {
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut captured = None;
        let mut out = ctx.run_ui(raw, |ui| {
            ui.input(|i| {
                state.update(map, i, true);
                captured = captured_key(i, true);
            });
        });
        out.textures_delta.clear();
        captured
    }

    #[test]
    fn actions_follow_their_bindings() {
        let ctx = egui::Context::default();
        let mut map = InputMap::default();
        map.bind("jump", InputKey::Space).unwrap();
        let mut s = ActionState::default();

        let captured = frame(&ctx, &mut s, &map, vec![key(Key::ArrowUp, true)]);
        assert_eq!(captured, Some(InputKey::ArrowUp));
        assert!(s.held(actions::MOVE_FORWARD) && s.pressed(actions::MOVE_FORWARD));
        assert_eq!(s.axis(actions::MOVE_BACK, actions::MOVE_FORWARD), 1.0);

        frame(&ctx, &mut s, &map, vec![]);
        assert!(s.held(actions::MOVE_FORWARD), "still held");
        assert!(!s.pressed(actions::MOVE_FORWARD), "pressed only once");

        frame(&ctx, &mut s, &map, vec![key(Key::ArrowUp, false)]);
        assert!(!s.held(actions::MOVE_FORWARD));

        // A tap within one frame still counts as a press.
        let tap = vec![key(Key::Space, true), key(Key::Space, false)];
        frame(&ctx, &mut s, &map, tap);
        assert!(s.pressed("jump") && !s.held("jump"));

        // Modifiers come from the modifier state.
        frame(
            &ctx,
            &mut s,
            &map,
            vec![Event::ModifiersChanged(egui::Modifiers::SHIFT)],
        );
        assert!(s.held(actions::SPRINT) && s.pressed(actions::SPRINT));
        let release = Event::ModifiersChanged(egui::Modifiers::NONE);
        let captured = frame(&ctx, &mut s, &map, vec![key(Key::ShiftLeft, true), release]);
        assert_eq!(captured, Some(InputKey::Shift));
        assert!(!s.held(actions::SPRINT));

        // Unbinding removes the action's effect.
        map.unbind(actions::MOVE_FORWARD, None).unwrap();
        frame(&ctx, &mut s, &map, vec![key(Key::W, true)]);
        assert!(!s.held(actions::MOVE_FORWARD));
    }
}
