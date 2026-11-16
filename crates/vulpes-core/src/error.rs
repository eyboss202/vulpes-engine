//! Error type shared by all core operations.

use std::io;
use std::path::PathBuf;

/// Result alias used throughout `vulpes-core`.
pub type Result<T, E = CoreError> = std::result::Result<T, E>;

/// Every failure a core operation can report. Messages are written for
/// end users: they say what happened and, where possible, what to do next.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("could not {action} '{}': {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("'{}' is not valid TOML: {message}", path.display())]
    Parse { path: PathBuf, message: String },

    #[error("could not serialize {what}: {message}")]
    Serialize { what: &'static str, message: String },

    #[error(
        "'{}' uses format version {found}, but this version of Vulpes only understands up to {supported}. \
         Update Vulpes to open it.",
        path.display()
    )]
    UnsupportedFormatVersion {
        path: PathBuf,
        found: u32,
        supported: u32,
    },

    #[error("'{}' is not a Vulpes project: no {manifest} found. Choose the project folder (the one containing {manifest}).", path.display(), manifest = crate::project::MANIFEST_FILE_NAME)]
    NotAProject { path: PathBuf },

    #[error("cannot create a project in '{}': {reason}", path.display())]
    ProjectLocation { path: PathBuf, reason: String },

    #[error("invalid name '{name}': {reason}")]
    InvalidName { name: String, reason: String },

    #[error("invalid project path '{path}': {reason}")]
    InvalidProjectPath { path: String, reason: String },

    #[error("'{}' is a {found} asset, expected a {expected} asset", path.display())]
    WrongAssetKind {
        path: PathBuf,
        expected: &'static str,
        found: String,
    },

    #[error("no asset with id {id} exists in this project")]
    AssetNotFound { id: String },

    #[error("'{}' is not a supported image (PNG or JPEG required): {message}", path.display())]
    InvalidImage { path: PathBuf, message: String },

    #[error("'{}' cannot be imported as a mesh: {message}", path.display())]
    InvalidMesh { path: PathBuf, message: String },

    #[error("file watching failed: {0}")]
    Watch(String),

    #[error("unknown key '{name}'; run 'vulpes input keys' to list the key names")]
    UnknownKey { name: String },

    #[error("no input action named '{name}'")]
    UnknownAction { name: String },

    #[error("'{name}' is a built-in action and cannot be removed; unbind its keys instead")]
    BuiltinAction { name: String },
}

impl CoreError {
    /// Builds an [`CoreError::Io`].
    pub fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        CoreError::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
