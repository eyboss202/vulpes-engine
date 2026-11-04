//! Validation of user-provided names and project-relative paths.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

/// Maximum length of a project or asset display name, in characters.
pub const MAX_NAME_LEN: usize = 100;

const FORBIDDEN_FILE_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validates a display name (project or asset name) and returns it trimmed.
pub fn validate_display_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    let invalid = |reason: &str| CoreError::InvalidName {
        name: name.to_string(),
        reason: reason.to_string(),
    };
    if trimmed.is_empty() {
        return Err(invalid("the name must not be empty"));
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(invalid(&format!(
            "the name must be at most {MAX_NAME_LEN} characters"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(invalid("the name must not contain control characters"));
    }
    Ok(trimmed.to_string())
}

/// Validates a name that will be used as a file or folder name on every
/// supported platform, and returns it trimmed.
pub fn validate_file_stem(name: &str) -> Result<String> {
    let trimmed = validate_display_name(name)?;
    let invalid = |reason: String| CoreError::InvalidName {
        name: name.to_string(),
        reason,
    };
    if let Some(c) = trimmed.chars().find(|c| FORBIDDEN_FILE_CHARS.contains(c)) {
        return Err(invalid(format!(
            "the character '{c}' is not allowed in file names"
        )));
    }
    if trimmed.ends_with('.') || trimmed.starts_with('.') {
        return Err(invalid(
            "file names must not start or end with a dot".to_string(),
        ));
    }
    let upper = trimmed.to_ascii_uppercase();
    let base = upper.split('.').next().unwrap_or_default();
    if WINDOWS_RESERVED.contains(&base) {
        return Err(invalid(format!(
            "'{trimmed}' is a reserved file name on Windows"
        )));
    }
    Ok(trimmed)
}

/// A path relative to a project root, stored with `/` separators.
///
/// It never contains `..`, is never absolute and never empty, so joining it
/// to the project root always yields a path inside the project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProjectPath(String);

impl ProjectPath {
    /// Parses and normalizes a project-relative path (`\` is accepted as a
    /// separator; `.` components are removed).
    pub fn new(path: &str) -> Result<Self> {
        let invalid = |reason: &str| CoreError::InvalidProjectPath {
            path: path.to_string(),
            reason: reason.to_string(),
        };
        let unified = path.replace('\\', "/");
        if unified.starts_with('/') || Path::new(path).is_absolute() || has_drive_prefix(&unified) {
            return Err(invalid("paths must be relative to the project folder"));
        }
        let mut parts = Vec::new();
        for part in unified.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(invalid("paths must not leave the project folder ('..')")),
                p if p.chars().any(char::is_control) => {
                    return Err(invalid("paths must not contain control characters"));
                }
                p => parts.push(p),
            }
        }
        if parts.is_empty() {
            return Err(invalid("the path is empty"));
        }
        Ok(ProjectPath(parts.join("/")))
    }

    /// Converts an absolute (or root-relative) filesystem path inside `root`
    /// into a project path.
    pub fn from_fs(root: &Path, path: &Path) -> Result<Self> {
        let rel = path
            .strip_prefix(root)
            .map_err(|_| CoreError::InvalidProjectPath {
                path: path.display().to_string(),
                reason: "the file is outside the project folder".to_string(),
            })?;
        let mut parts = Vec::new();
        for c in rel.components() {
            match c {
                Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
                Component::CurDir => {}
                _ => {
                    return Err(CoreError::InvalidProjectPath {
                        path: path.display().to_string(),
                        reason: "the file is outside the project folder".to_string(),
                    });
                }
            }
        }
        ProjectPath::new(&parts.join("/"))
    }

    /// The path as stored (forward slashes).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Joins this path to a project root.
    pub fn to_fs(&self, root: &Path) -> PathBuf {
        let mut p = root.to_path_buf();
        for part in self.0.split('/') {
            p.push(part);
        }
        p
    }

    /// The final component (file name).
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }
}

fn has_drive_prefix(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

impl TryFrom<String> for ProjectPath {
    type Error = CoreError;
    fn try_from(value: String) -> Result<Self> {
        ProjectPath::new(&value)
    }
}

impl From<ProjectPath> for String {
    fn from(value: ProjectPath) -> Self {
        value.0
    }
}

impl fmt::Display for ProjectPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        assert_eq!(validate_display_name("  Red Brick ").unwrap(), "Red Brick");
        assert!(validate_display_name("   ").is_err());
        assert!(validate_display_name("a\nb").is_err());
        assert!(validate_display_name(&"x".repeat(MAX_NAME_LEN + 1)).is_err());
    }

    #[test]
    fn file_stems() {
        assert_eq!(
            validate_file_stem("Steel Plate 2").unwrap(),
            "Steel Plate 2"
        );
        for bad in [
            "a/b", "a\\b", "a:b", "what?", "con", "LPT1.txt", ".hidden", "end.",
        ] {
            assert!(validate_file_stem(bad).is_err(), "{bad} must be rejected");
        }
    }

    #[test]
    fn project_paths_normalize() {
        let p = ProjectPath::new("assets\\textures/./brick.png").unwrap();
        assert_eq!(p.as_str(), "assets/textures/brick.png");
        assert_eq!(p.file_name(), "brick.png");
    }

    #[test]
    fn project_paths_reject_escapes() {
        for bad in [
            "../x.png",
            "assets/../../x",
            "/etc/passwd",
            "C:/x.png",
            "",
            "./",
        ] {
            assert!(ProjectPath::new(bad).is_err(), "{bad} must be rejected");
        }
    }

    #[test]
    fn project_path_round_trips_through_fs() {
        let root = Path::new("/tmp/proj");
        let p = ProjectPath::new("assets/a.png").unwrap();
        let fs_path = p.to_fs(root);
        assert_eq!(ProjectPath::from_fs(root, &fs_path).unwrap(), p);
        assert!(ProjectPath::from_fs(root, Path::new("/tmp/other/a.png")).is_err());
    }

    #[test]
    fn project_path_serde() {
        #[derive(Serialize, Deserialize)]
        struct W {
            p: ProjectPath,
        }
        let w: W = toml::from_str("p = 'assets/x.png'").unwrap();
        assert_eq!(w.p.as_str(), "assets/x.png");
        assert!(toml::from_str::<W>("p = '../x.png'").is_err());
    }
}
