//! Safe saving: a failed save never corrupts the existing file.
//!
//! Procedure (ADR 0004):
//! 1. If the target exists, copy it to `<target>.bak`.
//! 2. Write the new contents to a temporary file in the same directory,
//!    flush and `fsync` it.
//! 3. Atomically rename the temporary file over the target.
//! 4. Best-effort `fsync` of the directory (Unix), then delete the backup.
//!
//! If any step fails, the target is untouched (or, at worst, the backup is
//! left next to it) and the temporary file is removed.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, Result};

/// Suffix of the backup kept while a save is in progress.
pub const BACKUP_SUFFIX: &str = ".bak";

/// Returns the backup path used while saving `target`.
pub fn backup_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(BACKUP_SUFFIX);
    target.with_file_name(name)
}

/// Atomically replaces (or creates) `target` with `contents`.
pub fn atomic_write(target: &Path, contents: &[u8]) -> Result<()> {
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !dir.is_dir() {
        fs::create_dir_all(dir).map_err(|e| CoreError::io("create directory", dir, e))?;
    }

    let backup = backup_path(target);
    let had_previous = target.is_file();
    if had_previous {
        fs::copy(target, &backup).map_err(|e| CoreError::io("back up", target, e))?;
    }

    let file_name = target.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(
        ".{file_name}.{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));

    let result = write_and_rename(&tmp, target, contents);
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        // The rename is atomic, so the target still holds the previous
        // contents and the backup is redundant. It is kept only in the
        // unexpected case that the target vanished.
        if had_previous && target.exists() {
            let _ = fs::remove_file(&backup);
        }
        return result;
    }

    sync_dir(dir);
    if had_previous {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}

fn write_and_rename(tmp: &Path, target: &Path, contents: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(|e| CoreError::io("create temporary file", tmp, e))?;
    file.write_all(contents)
        .map_err(|e| CoreError::io("write", tmp, e))?;
    file.flush().map_err(|e| CoreError::io("flush", tmp, e))?;
    file.sync_all().map_err(|e| CoreError::io("sync", tmp, e))?;
    drop(file);
    fs::rename(tmp, target).map_err(|e| CoreError::io("replace", target, e))
}

#[cfg(unix)]
fn sync_dir(dir: &Path) {
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) {
    // Directory handles cannot be synced this way on Windows; the rename is
    // still atomic (MoveFileEx with MOVEFILE_REPLACE_EXISTING).
}

/// Returns `true` if `path` is a temporary or backup file produced by
/// [`atomic_write`]. Scanners and file watchers ignore these.
pub fn is_save_artifact(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (name.starts_with('.') && name.ends_with(".tmp")) || name.ends_with(BACKUP_SUFFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.toml");
        atomic_write(&target, b"hello").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"hello");
        assert!(!backup_path(&target).exists());
    }

    #[test]
    fn replaces_existing_file_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.toml");
        fs::write(&target, b"old").unwrap();
        atomic_write(&target, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(leftovers, vec![std::ffi::OsString::from("a.toml")]);
    }

    #[test]
    fn creates_missing_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("x/y/a.toml");
        atomic_write(&target, b"1").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"1");
    }

    #[test]
    fn failed_save_keeps_original() {
        let dir = tempfile::tempdir().unwrap();
        // Target is a directory: the rename must fail, and the directory
        // (the "existing file") must survive untouched.
        let target = dir.path().join("occupied");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep.txt"), b"keep").unwrap();
        let err = atomic_write(&target, b"new");
        assert!(err.is_err());
        assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"keep");
        let tmp_left = fs::read_dir(dir.path())
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!tmp_left, "temporary file must be removed after failure");
    }

    #[test]
    fn recognizes_save_artifacts() {
        assert!(is_save_artifact(Path::new("dir/.a.toml.123.tmp")));
        assert!(is_save_artifact(Path::new("dir/a.toml.bak")));
        assert!(!is_save_artifact(Path::new("dir/a.toml")));
    }
}
