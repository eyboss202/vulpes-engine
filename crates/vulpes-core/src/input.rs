//! Input actions (ADR 0015): named actions bound to keys and mouse
//! buttons, stored in `input.toml` at the project root.
//!
//! Programs ask whether an *action* is active ("move_forward"), never
//! whether a specific key is held, so that each project can rebind its
//! controls. Vulpes Player uses the [built-in actions](BUILTIN_ACTIONS);
//! projects may add their own for future game logic.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::asset::CURRENT_FORMAT_VERSION;
use crate::atomic::atomic_write;
use crate::error::{CoreError, Result};
use crate::project::{Project, check_format_version};
use crate::validate::Issue;

/// File name of the input map, next to the project manifest.
pub const INPUT_FILE_NAME: &str = "input.toml";

macro_rules! input_keys {
    ($($variant:ident => $name:literal),* $(,)?) => {
        /// A key, modifier or mouse button that can be bound to an action.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum InputKey {
            $(
                #[doc = concat!("`", $name, "`")]
                $variant,
            )*
        }

        impl InputKey {
            /// Every bindable key, in display order.
            pub const ALL: &'static [InputKey] = &[$(InputKey::$variant),*];

            /// Stable name used in `input.toml` and on the command line.
            pub fn name(self) -> &'static str {
                match self {
                    $(InputKey::$variant => $name,)*
                }
            }
        }
    };
}

input_keys! {
    A => "A", B => "B", C => "C", D => "D", E => "E", F => "F", G => "G",
    H => "H", I => "I", J => "J", K => "K", L => "L", M => "M", N => "N",
    O => "O", P => "P", Q => "Q", R => "R", S => "S", T => "T", U => "U",
    V => "V", W => "W", X => "X", Y => "Y", Z => "Z",
    Num0 => "0", Num1 => "1", Num2 => "2", Num3 => "3", Num4 => "4",
    Num5 => "5", Num6 => "6", Num7 => "7", Num8 => "8", Num9 => "9",
    F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5", F6 => "F6",
    F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
    ArrowUp => "ArrowUp", ArrowDown => "ArrowDown",
    ArrowLeft => "ArrowLeft", ArrowRight => "ArrowRight",
    Space => "Space", Enter => "Enter", Escape => "Escape", Tab => "Tab",
    Backspace => "Backspace", Delete => "Delete", Insert => "Insert",
    Home => "Home", End => "End", PageUp => "PageUp", PageDown => "PageDown",
    Minus => "Minus", Equals => "Equals", Comma => "Comma", Period => "Period",
    Slash => "Slash", Backslash => "Backslash", Semicolon => "Semicolon",
    Quote => "Quote", OpenBracket => "OpenBracket", CloseBracket => "CloseBracket",
    Backtick => "Backtick",
    Shift => "Shift", Ctrl => "Ctrl", Alt => "Alt",
    MouseLeft => "MouseLeft", MouseRight => "MouseRight", MouseMiddle => "MouseMiddle",
}

impl InputKey {
    /// Parses a key name, ignoring ASCII case (`w`, `arrowup`, `shift`).
    pub fn from_name(name: &str) -> Result<InputKey> {
        let name = name.trim();
        InputKey::ALL
            .iter()
            .copied()
            .find(|k| k.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| CoreError::UnknownKey {
                name: name.to_string(),
            })
    }

    /// Whether this is a mouse button rather than a key.
    pub fn is_mouse(self) -> bool {
        matches!(
            self,
            InputKey::MouseLeft | InputKey::MouseRight | InputKey::MouseMiddle
        )
    }
}

impl fmt::Display for InputKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Serialize for InputKey {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for InputKey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        InputKey::from_name(&name).map_err(serde::de::Error::custom)
    }
}

/// A built-in action used by Vulpes Player.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinAction {
    /// Action name.
    pub name: &'static str,
    /// What it does, for help texts.
    pub description: &'static str,
    /// Default bindings.
    pub keys: &'static [InputKey],
}

/// Names of the built-in actions.
pub mod actions {
    /// Fly forward.
    pub const MOVE_FORWARD: &str = "move_forward";
    /// Fly backward.
    pub const MOVE_BACK: &str = "move_back";
    /// Fly left.
    pub const MOVE_LEFT: &str = "move_left";
    /// Fly right.
    pub const MOVE_RIGHT: &str = "move_right";
    /// Fly up.
    pub const MOVE_UP: &str = "move_up";
    /// Fly down.
    pub const MOVE_DOWN: &str = "move_down";
    /// Move faster while held.
    pub const SPRINT: &str = "sprint";
    /// Return to the start view.
    pub const RESET_VIEW: &str = "reset_view";
    /// Show or hide the help overlay.
    pub const TOGGLE_HELP: &str = "toggle_help";
    /// Pause or resume the physics simulation.
    pub const PAUSE_PHYSICS: &str = "pause_physics";
    /// Restart the scene: physics objects return to their saved places.
    pub const RESTART: &str = "restart";
    /// Show or hide the performance overlay.
    pub const TOGGLE_STATS: &str = "toggle_stats";
}

/// The actions every project has, with their default bindings.
pub const BUILTIN_ACTIONS: &[BuiltinAction] = &[
    BuiltinAction {
        name: actions::MOVE_FORWARD,
        description: "Fly forward",
        keys: &[InputKey::W, InputKey::ArrowUp],
    },
    BuiltinAction {
        name: actions::MOVE_BACK,
        description: "Fly backward",
        keys: &[InputKey::S, InputKey::ArrowDown],
    },
    BuiltinAction {
        name: actions::MOVE_LEFT,
        description: "Fly left",
        keys: &[InputKey::A, InputKey::ArrowLeft],
    },
    BuiltinAction {
        name: actions::MOVE_RIGHT,
        description: "Fly right",
        keys: &[InputKey::D, InputKey::ArrowRight],
    },
    BuiltinAction {
        name: actions::MOVE_UP,
        description: "Fly up",
        keys: &[InputKey::E],
    },
    BuiltinAction {
        name: actions::MOVE_DOWN,
        description: "Fly down",
        keys: &[InputKey::Q],
    },
    BuiltinAction {
        name: actions::SPRINT,
        description: "Move faster while held",
        keys: &[InputKey::Shift],
    },
    BuiltinAction {
        name: actions::RESET_VIEW,
        description: "Return to the start view",
        keys: &[InputKey::R],
    },
    BuiltinAction {
        name: actions::TOGGLE_HELP,
        description: "Show or hide the help overlay",
        keys: &[InputKey::H],
    },
    BuiltinAction {
        name: actions::PAUSE_PHYSICS,
        description: "Pause or resume physics",
        keys: &[InputKey::P],
    },
    BuiltinAction {
        name: actions::RESTART,
        description: "Restart the scene",
        keys: &[InputKey::Backspace],
    },
    BuiltinAction {
        name: actions::TOGGLE_STATS,
        description: "Show or hide the performance overlay",
        keys: &[InputKey::F3],
    },
];

/// Returns the built-in action called `name`, if any.
pub fn builtin(name: &str) -> Option<&'static BuiltinAction> {
    BUILTIN_ACTIONS.iter().find(|a| a.name == name)
}

/// Checks an action name: lowercase ASCII letters, digits and `_`,
/// starting with a letter, at most 64 characters (usable as an identifier
/// by future game logic).
pub fn validate_action_name(name: &str) -> Result<String> {
    let invalid = |reason: &str| CoreError::InvalidName {
        name: name.to_string(),
        reason: reason.to_string(),
    };
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(invalid("an action name cannot be empty"));
    }
    if trimmed.len() > 64 {
        return Err(invalid("an action name can have at most 64 characters"));
    }
    if !trimmed.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err(invalid("an action name must start with a lowercase letter"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(invalid(
            "use only lowercase letters, digits and '_' (for example 'open_door')",
        ));
    }
    Ok(trimmed.to_string())
}

/// One action and its bindings. Any bound key activates it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// Action name (see [`validate_action_name`]).
    pub name: String,
    /// Bound keys and mouse buttons; may be empty (the action is unbound).
    #[serde(default)]
    pub keys: Vec<InputKey>,
}

/// Contents of `input.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputMap {
    /// Format version (v0 is unstable).
    pub format_version: u32,
    /// Actions in display order: built-in actions first, then the
    /// project's own.
    #[serde(default, rename = "action")]
    pub actions: Vec<Action>,
}

impl Default for InputMap {
    /// The built-in actions with their default bindings.
    fn default() -> Self {
        InputMap {
            format_version: CURRENT_FORMAT_VERSION,
            actions: BUILTIN_ACTIONS
                .iter()
                .map(|b| Action {
                    name: b.name.to_string(),
                    keys: b.keys.to_vec(),
                })
                .collect(),
        }
    }
}

impl InputMap {
    /// Path of the input map of `project`.
    pub fn path(project: &Project) -> PathBuf {
        project.root().join(INPUT_FILE_NAME)
    }

    /// Loads the input map of `project`: the defaults when the file does
    /// not exist; built-in actions missing from the file get their default
    /// bindings (to unbind one, keep it with an empty key list).
    pub fn load(project: &Project) -> Result<InputMap> {
        let path = InputMap::path(project);
        match fs::read_to_string(&path) {
            Ok(text) => InputMap::parse(&path, &text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(InputMap::default()),
            Err(e) => Err(CoreError::io("read", &path, e)),
        }
    }

    /// Parses `text` (the contents of `path`) and adds missing built-in
    /// actions. Invalid action names are rejected.
    pub fn parse(path: &Path, text: &str) -> Result<InputMap> {
        check_format_version(path, text)?;
        let mut map: InputMap = toml::from_str(text).map_err(|e| CoreError::Parse {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        for action in &map.actions {
            validate_action_name(&action.name).map_err(|e| CoreError::Parse {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
        }
        map.add_missing_builtins();
        Ok(map)
    }

    /// Saves the map to `project` atomically.
    pub fn save(&self, project: &Project) -> Result<()> {
        let text = toml::to_string_pretty(self).map_err(|e| CoreError::Serialize {
            what: "input map",
            message: e.to_string(),
        })?;
        atomic_write(&InputMap::path(project), text.as_bytes())
    }

    fn add_missing_builtins(&mut self) {
        for (i, b) in BUILTIN_ACTIONS.iter().enumerate() {
            if self.action(b.name).is_none() {
                let at = i.min(self.actions.len());
                self.actions.insert(
                    at,
                    Action {
                        name: b.name.to_string(),
                        keys: b.keys.to_vec(),
                    },
                );
            }
        }
    }

    /// The action called `name`.
    pub fn action(&self, name: &str) -> Option<&Action> {
        self.actions.iter().find(|a| a.name == name)
    }

    /// Keys bound to `name` (empty if unbound or unknown).
    pub fn keys(&self, name: &str) -> &[InputKey] {
        self.action(name).map_or(&[], |a| a.keys.as_slice())
    }

    /// Adds an action without bindings. Fails if the name is invalid or
    /// already used.
    pub fn add_action(&mut self, name: &str) -> Result<()> {
        let name = validate_action_name(name)?;
        if self.action(&name).is_some() {
            return Err(CoreError::InvalidName {
                name,
                reason: "an action with this name already exists".to_string(),
            });
        }
        self.actions.push(Action { name, keys: vec![] });
        Ok(())
    }

    /// Removes a project action. Built-in actions cannot be removed (unbind
    /// their keys instead).
    pub fn remove_action(&mut self, name: &str) -> Result<()> {
        if builtin(name).is_some() {
            return Err(CoreError::BuiltinAction {
                name: name.to_string(),
            });
        }
        let before = self.actions.len();
        self.actions.retain(|a| a.name != name);
        if self.actions.len() == before {
            return Err(CoreError::UnknownAction {
                name: name.to_string(),
            });
        }
        Ok(())
    }

    /// Binds `key` to `name`, creating the action if needed. Returns
    /// whether anything changed (false if the key was already bound).
    pub fn bind(&mut self, name: &str, key: InputKey) -> Result<bool> {
        if self.action(name).is_none() {
            self.add_action(name)?;
        }
        let action = self
            .actions
            .iter_mut()
            .find(|a| a.name == name)
            .expect("just added");
        if action.keys.contains(&key) {
            return Ok(false);
        }
        action.keys.push(key);
        Ok(true)
    }

    /// Removes `key` from `name` (every key when `key` is `None`). Returns
    /// whether anything changed.
    pub fn unbind(&mut self, name: &str, key: Option<InputKey>) -> Result<bool> {
        let action = self
            .actions
            .iter_mut()
            .find(|a| a.name == name)
            .ok_or_else(|| CoreError::UnknownAction {
                name: name.to_string(),
            })?;
        let before = action.keys.len();
        match key {
            Some(k) => action.keys.retain(|&x| x != k),
            None => action.keys.clear(),
        }
        Ok(action.keys.len() != before)
    }

    /// Restores the default bindings of the built-in actions; project
    /// actions are kept with their bindings.
    pub fn reset_builtins(&mut self) {
        for action in &mut self.actions {
            if let Some(b) = builtin(&action.name) {
                action.keys = b.keys.to_vec();
            }
        }
    }

    /// Keys bound to more than one action, with the actions they trigger.
    pub fn conflicts(&self) -> Vec<(InputKey, Vec<&str>)> {
        let mut out: Vec<(InputKey, Vec<&str>)> = Vec::new();
        for action in &self.actions {
            for &key in &action.keys {
                match out.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, names)) if !names.contains(&action.name.as_str()) => {
                        names.push(&action.name)
                    }
                    Some(_) => {}
                    None => out.push((key, vec![&action.name])),
                }
            }
        }
        out.retain(|(_, names)| names.len() > 1);
        out.sort_by_key(|(k, _)| *k);
        out
    }
}

/// Validates the input map of `project` (nothing to report when the file
/// does not exist).
pub fn validate_input(project: &Project) -> Vec<Issue> {
    let path = InputMap::path(project);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return vec![],
        Err(e) => {
            return vec![
                Issue::error(
                    "input-unreadable",
                    format!("cannot read the input map: {e}"),
                )
                .in_file(INPUT_FILE_NAME),
            ];
        }
    };
    let map = match InputMap::parse(&path, &text) {
        Ok(map) => map,
        Err(e) => {
            return vec![
                Issue::error(
                    "input-invalid",
                    format!("{e}; fix the file, or delete it to use the default controls"),
                )
                .in_file(INPUT_FILE_NAME),
            ];
        }
    };
    let mut issues = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for action in &map.actions {
        if seen.contains(&action.name.as_str()) {
            issues.push(
                Issue::error(
                    "input-duplicate-action",
                    format!(
                        "action '{}' is defined more than once; only the first one is used",
                        action.name
                    ),
                )
                .in_file(INPUT_FILE_NAME),
            );
        }
        seen.push(&action.name);
    }
    for (key, names) in map.conflicts() {
        issues.push(
            Issue::warning(
                "input-key-conflict",
                format!(
                    "key {key} triggers several actions at once: {}",
                    names.join(", ")
                ),
            )
            .in_file(INPUT_FILE_NAME),
        );
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("P"), "P").unwrap();
        (dir, p)
    }

    #[test]
    fn key_names_round_trip_and_ignore_case() {
        for &k in InputKey::ALL {
            assert_eq!(InputKey::from_name(k.name()).unwrap(), k);
        }
        assert_eq!(InputKey::from_name(" arrowup ").unwrap(), InputKey::ArrowUp);
        assert_eq!(InputKey::from_name("shift").unwrap(), InputKey::Shift);
        assert_eq!(InputKey::from_name("0").unwrap(), InputKey::Num0);
        let err = InputKey::from_name("Hyper").unwrap_err().to_string();
        assert!(
            err.contains("Hyper") && err.contains("vulpes input keys"),
            "{err}"
        );
        assert!(InputKey::MouseLeft.is_mouse() && !InputKey::W.is_mouse());
    }

    #[test]
    fn action_names_are_identifiers() {
        assert_eq!(validate_action_name(" open_door2 ").unwrap(), "open_door2");
        for bad in ["", "Open", "2go", "open-door", "ação", &"a".repeat(65)] {
            assert!(validate_action_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn missing_file_gives_defaults_and_save_round_trips() {
        let (_d, p) = project();
        let map = InputMap::load(&p).unwrap();
        assert_eq!(map, InputMap::default());
        assert_eq!(
            map.keys(actions::MOVE_FORWARD),
            [InputKey::W, InputKey::ArrowUp]
        );
        let mut map = map;
        map.bind("jump", InputKey::Space).unwrap();
        map.unbind(actions::MOVE_UP, None).unwrap();
        map.save(&p).unwrap();
        let text = fs::read_to_string(InputMap::path(&p)).unwrap();
        assert!(
            text.contains("[[action]]") && text.contains("\"Space\""),
            "{text}"
        );
        let loaded = InputMap::load(&p).unwrap();
        assert_eq!(loaded, map);
        assert!(
            loaded.keys(actions::MOVE_UP).is_empty(),
            "unbinding is kept"
        );
    }

    #[test]
    fn builtins_missing_from_the_file_get_defaults_in_order() {
        let (_d, p) = project();
        fs::write(
            InputMap::path(&p),
            "format_version = 0\n[[action]]\nname = \"jump\"\nkeys = [\"space\"]\n\
             [[action]]\nname = \"move_forward\"\nkeys = [\"I\"]\n",
        )
        .unwrap();
        let map = InputMap::load(&p).unwrap();
        assert_eq!(map.keys(actions::MOVE_FORWARD), [InputKey::I]);
        assert_eq!(map.keys(actions::SPRINT), [InputKey::Shift]);
        assert_eq!(map.keys("jump"), [InputKey::Space]);
        assert_eq!(map.actions.len(), BUILTIN_ACTIONS.len() + 1);
        assert_eq!(map.actions[1].name, actions::MOVE_BACK);
    }

    #[test]
    fn invalid_files_are_reported() {
        let (_d, p) = project();
        let path = InputMap::path(&p);
        fs::write(
            &path,
            "format_version = 0\n[[action]]\nname = \"x\"\nkeys = [\"Hyper\"]\n",
        )
        .unwrap();
        assert!(
            InputMap::load(&p)
                .unwrap_err()
                .to_string()
                .contains("Hyper")
        );
        assert_eq!(validate_input(&p)[0].code, "input-invalid");

        fs::write(
            &path,
            "format_version = 0\n[[action]]\nname = \"Bad Name\"\n",
        )
        .unwrap();
        assert!(InputMap::load(&p).is_err());

        fs::write(&path, "format_version = 99\n").unwrap();
        assert!(matches!(
            InputMap::load(&p),
            Err(CoreError::UnsupportedFormatVersion { .. })
        ));

        fs::write(
            &path,
            "format_version = 0\n[[action]]\nname = \"a\"\n[[action]]\nname = \"a\"\n",
        )
        .unwrap();
        assert_eq!(validate_input(&p)[0].code, "input-duplicate-action");
    }

    #[test]
    fn edits_and_conflicts() {
        let (_d, p) = project();
        let mut map = InputMap::default();
        assert!(map.bind("jump", InputKey::Space).unwrap());
        assert!(!map.bind("jump", InputKey::Space).unwrap(), "already bound");
        assert!(map.bind("Bad", InputKey::Space).is_err());
        assert!(map.add_action("jump").is_err(), "duplicate");
        assert!(matches!(
            map.remove_action(actions::SPRINT),
            Err(CoreError::BuiltinAction { .. })
        ));
        assert!(matches!(
            map.unbind("nope", None),
            Err(CoreError::UnknownAction { .. })
        ));

        map.bind(actions::TOGGLE_HELP, InputKey::W).unwrap();
        let conflicts = map.conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].0, InputKey::W);
        assert_eq!(
            conflicts[0].1,
            [actions::MOVE_FORWARD, actions::TOGGLE_HELP]
        );
        map.save(&p).unwrap();
        let issues = validate_input(&p);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "input-key-conflict");

        map.unbind(actions::MOVE_FORWARD, Some(InputKey::W))
            .unwrap();
        map.reset_builtins();
        assert_eq!(map.keys(actions::TOGGLE_HELP), [InputKey::H]);
        assert_eq!(
            map.keys(actions::MOVE_FORWARD),
            [InputKey::W, InputKey::ArrowUp]
        );
        assert_eq!(map.keys("jump"), [InputKey::Space], "project actions kept");
        map.remove_action("jump").unwrap();
        assert!(map.action("jump").is_none());
    }
}
