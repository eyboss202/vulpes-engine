//! The launch contract between Vulpes applications (ADR 0004).
//!
//! - Every application is a separate executable located in the same
//!   directory as the running executable. The environment variable
//!   `VULPES_BIN_DIR` overrides that directory (useful during development,
//!   e.g. `VULPES_BIN_DIR=target/debug`).
//! - GUI applications accept `--project <path>` (project folder or its
//!   `vulpes-project.toml`) and `--asset <uuid>` (requires `--project`).
//! - Arguments are passed as separate argv entries (no shell), so paths
//!   with spaces are safe.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use vulpes_core::AssetId;

/// Environment variable overriding where sibling executables are found.
pub const BIN_DIR_ENV: &str = "VULPES_BIN_DIR";

/// The Vulpes applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppId {
    Hub,
    Editor,
    MaterialStudio,
    Player,
    Cli,
}

impl AppId {
    /// Executable name without platform suffix.
    pub fn executable_stem(self) -> &'static str {
        match self {
            AppId::Hub => "vulpes-hub",
            AppId::Editor => "vulpes-editor",
            AppId::MaterialStudio => "vulpes-material-studio",
            AppId::Player => "vulpes-player",
            AppId::Cli => "vulpes",
        }
    }

    /// Product name shown to users.
    pub fn display_name(self) -> &'static str {
        match self {
            AppId::Hub => "Vulpes Hub",
            AppId::Editor => "Vulpes Editor",
            AppId::MaterialStudio => "Material Studio",
            AppId::Player => "Vulpes Player",
            AppId::Cli => "Vulpes CLI",
        }
    }

    /// Executable file name on this platform.
    pub fn executable_name(self) -> String {
        format!("{}{}", self.executable_stem(), std::env::consts::EXE_SUFFIX)
    }
}

/// Arguments every GUI application accepts. Flatten into each binary's
/// `clap` parser with `#[command(flatten)]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, clap::Args)]
pub struct LaunchArgs {
    /// Project to open (the project folder or its vulpes-project.toml).
    #[arg(long, value_name = "PATH")]
    pub project: Option<PathBuf>,

    /// Asset to open inside the project, by UUID.
    #[arg(long, value_name = "UUID", requires = "project", value_parser = parse_asset_id)]
    pub asset: Option<AssetId>,
}

fn parse_asset_id(s: &str) -> Result<AssetId, String> {
    s.parse::<AssetId>().map_err(|e| e.to_string())
}

impl LaunchArgs {
    /// Launch arguments for a project.
    pub fn project(path: impl Into<PathBuf>) -> Self {
        LaunchArgs {
            project: Some(path.into()),
            asset: None,
        }
    }

    /// Launch arguments for an asset inside a project.
    pub fn asset(project: impl Into<PathBuf>, asset: AssetId) -> Self {
        LaunchArgs {
            project: Some(project.into()),
            asset: Some(asset),
        }
    }

    /// Converts back into command-line arguments.
    pub fn to_args(&self) -> Vec<OsString> {
        let mut args = Vec::new();
        if let Some(p) = &self.project {
            args.push("--project".into());
            args.push(p.clone().into_os_string());
        }
        if let Some(a) = &self.asset {
            args.push("--asset".into());
            args.push(a.to_string().into());
        }
        args
    }
}

/// Errors when launching another application.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error(
        "{app} was not found at '{}'. Reinstall Vulpes, or set {BIN_DIR_ENV} to the folder containing {exe}.",
        path.display()
    )]
    NotFound {
        app: &'static str,
        exe: String,
        path: PathBuf,
    },
    #[error("cannot determine the location of the running program: {0}")]
    CurrentExe(std::io::Error),
    #[error("could not start {app}: {source}")]
    Spawn {
        app: &'static str,
        #[source]
        source: std::io::Error,
    },
}

/// Directory where sibling executables are looked up.
pub fn bin_dir() -> Result<PathBuf, LaunchError> {
    if let Some(dir) = std::env::var_os(BIN_DIR_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let exe = std::env::current_exe().map_err(LaunchError::CurrentExe)?;
    Ok(exe.parent().unwrap_or(Path::new(".")).to_path_buf())
}

/// Path of the executable for `app` in `dir`.
pub fn executable_in(dir: &Path, app: AppId) -> PathBuf {
    dir.join(app.executable_name())
}

/// Locates the executable for `app`.
pub fn locate(app: AppId) -> Result<PathBuf, LaunchError> {
    let path = executable_in(&bin_dir()?, app);
    if path.is_file() {
        Ok(path)
    } else {
        Err(LaunchError::NotFound {
            app: app.display_name(),
            exe: app.executable_name(),
            path,
        })
    }
}

/// Starts other Vulpes applications. Abstracted so application models can
/// be tested with a fake.
pub trait Launcher {
    /// Starts `app` with `args`.
    fn launch(&self, app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError>;
    /// Where `app`'s executable is (or why it is unavailable).
    fn locate(&self, app: AppId) -> Result<PathBuf, LaunchError>;
}

/// Launches real sibling executables (ADR 0004).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn launch(&self, app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError> {
        spawn(app, args)
    }
    fn locate(&self, app: AppId) -> Result<PathBuf, LaunchError> {
        locate(app)
    }
}

/// Starts `app` with `args` as an independent process. Returns its pid.
///
/// The child is reaped by a background thread so it never becomes a
/// zombie; Vulpes applications do not wait for each other.
pub fn spawn(app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError> {
    let exe = locate(app)?;
    spawn_path(&exe, app, args)
}

/// Like [`spawn`], with an explicit executable path.
pub fn spawn_path(exe: &Path, app: AppId, args: &LaunchArgs) -> Result<u32, LaunchError> {
    tracing::info!(exe = %exe.display(), ?args, "launching {}", app.display_name());
    let mut child = Command::new(exe)
        .args(args.to_args())
        .stdin(Stdio::null())
        .spawn()
        .map_err(|source| LaunchError::Spawn {
            app: app.display_name(),
            source,
        })?;
    let pid = child.id();
    std::thread::Builder::new()
        .name(format!("reap-{pid}"))
        .spawn(move || {
            let status = child.wait();
            tracing::info!(pid, ?status, "child application exited");
        })
        .ok();
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Debug, Parser)]
    struct TestCli {
        #[command(flatten)]
        launch: LaunchArgs,
    }

    #[test]
    fn parses_project_and_asset() {
        let id = AssetId::new();
        let cli =
            TestCli::try_parse_from(["x", "--project", "/p/My Game", "--asset", &id.to_string()])
                .unwrap();
        assert_eq!(cli.launch, LaunchArgs::asset("/p/My Game", id));
    }

    #[test]
    fn no_arguments_is_valid() {
        let cli = TestCli::try_parse_from(["x"]).unwrap();
        assert_eq!(cli.launch, LaunchArgs::default());
    }

    #[test]
    fn asset_requires_project() {
        let id = AssetId::new().to_string();
        assert!(TestCli::try_parse_from(["x", "--asset", &id]).is_err());
    }

    #[test]
    fn invalid_uuid_is_rejected() {
        assert!(TestCli::try_parse_from(["x", "--project", "p", "--asset", "nope"]).is_err());
    }

    #[test]
    fn to_args_round_trips() {
        let args = LaunchArgs::asset("/a b/c", AssetId::new());
        let mut argv: Vec<OsString> = vec!["x".into()];
        argv.extend(args.to_args());
        assert_eq!(TestCli::try_parse_from(argv).unwrap().launch, args);
    }

    #[test]
    fn missing_executable_is_actionable() {
        let dir = tempfile::tempdir().unwrap();
        let path = executable_in(dir.path(), AppId::MaterialStudio);
        assert!(path.ends_with(AppId::MaterialStudio.executable_name()));
        let err = spawn_path(&path, AppId::MaterialStudio, &LaunchArgs::default()).unwrap_err();
        assert!(err.to_string().contains("Material Studio"), "{err}");
    }
}
