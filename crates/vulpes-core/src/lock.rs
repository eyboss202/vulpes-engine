//! Advisory per-asset locks (ADR 0004).
//!
//! When a tool opens an asset for editing it writes
//! `<project>/.vulpes/locks/<asset-id>.lock` containing its process id,
//! process start time and application name. Another tool that finds a live
//! lock warns the user and offers read-only mode. Locks whose process is no
//! longer running are stale and are removed.
//!
//! Locks are advisory: programs that do not know about them can still
//! modify files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::asset::AssetId;
use crate::error::{CoreError, Result};
use crate::project::DERIVED_DIR;

/// Directory (inside the project) holding lock files.
pub const LOCKS_DIR: &str = "locks";

/// Contents of a lock file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    /// Owning process id.
    pub pid: u32,
    /// Start time of the owning process (seconds since the Unix epoch), used
    /// to detect process-id reuse. 0 if unknown.
    #[serde(default)]
    pub process_start: u64,
    /// Display name of the owning application, e.g. "Material Studio".
    pub application: String,
    /// When the lock was taken (seconds since the Unix epoch).
    pub acquired_at: u64,
}

impl LockInfo {
    /// Lock information for the current process.
    pub fn for_current_process(application: &str) -> LockInfo {
        let pid = std::process::id();
        LockInfo {
            pid,
            process_start: process_start_time(pid).unwrap_or(0),
            application: application.to_string(),
            acquired_at: unix_now(),
        }
    }

    /// Whether this lock belongs to the current process.
    pub fn is_current_process(&self) -> bool {
        self.pid == std::process::id()
    }

    /// Whether the owning process still runs (same pid and start time).
    pub fn is_alive(&self) -> bool {
        match process_start_time(self.pid) {
            None => false,
            Some(start) => self.process_start == 0 || start == 0 || start == self.process_start,
        }
    }
}

/// Outcome of [`AssetLock::acquire`].
#[derive(Debug)]
pub enum LockOutcome {
    /// The lock was taken; it is released when the guard is dropped.
    Acquired(AssetLock),
    /// Another live process (or another editor in this process) holds it.
    HeldBy(LockInfo),
}

/// A held lock. Dropping it removes the lock file (if it is still ours).
#[derive(Debug)]
pub struct AssetLock {
    path: PathBuf,
    info: LockInfo,
    asset: AssetId,
    released: bool,
}

/// Path of the lock file for `asset` in the project at `project_root`.
pub fn lock_path(project_root: &Path, asset: AssetId) -> PathBuf {
    project_root
        .join(DERIVED_DIR)
        .join(LOCKS_DIR)
        .join(format!("{asset}.lock"))
}

/// Reads the current lock for `asset`, if any, removing it if it is stale.
pub fn current_lock(project_root: &Path, asset: AssetId) -> Result<Option<LockInfo>> {
    let path = lock_path(project_root, asset);
    match read_lock_file(&path)? {
        None => Ok(None),
        Some(Some(info)) if info.is_alive() => Ok(Some(info)),
        Some(_) => {
            remove_stale(&path);
            Ok(None)
        }
    }
}

impl AssetLock {
    /// Tries to lock `asset` for `application`.
    pub fn acquire(project_root: &Path, asset: AssetId, application: &str) -> Result<LockOutcome> {
        let path = lock_path(project_root, asset);
        let dir = path.parent().expect("lock path has a parent");
        fs::create_dir_all(dir).map_err(|e| CoreError::io("create directory", dir, e))?;
        let info = LockInfo::for_current_process(application);
        let text = toml::to_string(&info).map_err(|e| CoreError::Serialize {
            what: "lock",
            message: e.to_string(),
        })?;

        // Two attempts: the second one after removing a stale lock.
        for _ in 0..2 {
            match create_exclusive(&path, text.as_bytes()) {
                Ok(()) => {
                    tracing::debug!(%asset, "acquired asset lock");
                    return Ok(LockOutcome::Acquired(AssetLock {
                        path,
                        info,
                        asset,
                        released: false,
                    }));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    match read_lock_file(&path)? {
                        Some(Some(existing)) if existing.is_alive() => {
                            return Ok(LockOutcome::HeldBy(existing));
                        }
                        // Gone in the meantime, stale or unreadable: clean up, retry.
                        _ => remove_stale(&path),
                    }
                }
                Err(e) => return Err(CoreError::io("create lock", &path, e)),
            }
        }
        match read_lock_file(&path)? {
            Some(Some(existing)) => Ok(LockOutcome::HeldBy(existing)),
            _ => Err(CoreError::io(
                "create lock",
                &path,
                io::Error::other("the lock file keeps changing; try again"),
            )),
        }
    }

    /// Information written into the lock.
    pub fn info(&self) -> &LockInfo {
        &self.info
    }

    /// The locked asset.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Releases the lock now (also happens on drop).
    pub fn release(mut self) {
        self.release_inner();
    }

    fn release_inner(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        // Only delete the file if it is still ours.
        if let Ok(Some(Some(current))) = read_lock_file(&self.path)
            && current == self.info
        {
            let _ = fs::remove_file(&self.path);
            tracing::debug!(asset = %self.asset, "released asset lock");
        }
    }
}

impl Drop for AssetLock {
    fn drop(&mut self) {
        self.release_inner();
    }
}

/// Removes every stale lock in the project. Returns how many were removed.
pub fn cleanup_stale_locks(project_root: &Path) -> Result<usize> {
    let dir = project_root.join(DERIVED_DIR).join(LOCKS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(CoreError::io("read directory", dir, e)),
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "lock") {
            match read_lock_file(&path)? {
                Some(Some(info)) if info.is_alive() => {}
                Some(_) => {
                    remove_stale(&path);
                    removed += 1;
                }
                None => {}
            }
        }
    }
    Ok(removed)
}

/// `None`: no file. `Some(None)`: unreadable/corrupt. `Some(Some(info))`.
fn read_lock_file(path: &Path) -> Result<Option<Option<LockInfo>>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(toml::from_str(&text).ok())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CoreError::io("read lock", path, e)),
    }
}

fn remove_stale(path: &Path) {
    tracing::info!(path = %path.display(), "removing stale asset lock");
    let _ = fs::remove_file(path);
}

/// Creates `path` with `contents` only if it does not exist, so that other
/// processes never observe a half-written lock: the contents are written to
/// a temporary file that is then hard-linked into place (atomic, fails if
/// the target exists). Falls back to `create_new` where hard links are not
/// supported.
fn create_exclusive(path: &Path, contents: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&tmp, contents)?;
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            use std::io::Write;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            f.write_all(contents)
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Start time of process `pid`, or `None` if it does not exist.
///
/// If the process table cannot be queried at all, the process is assumed to
/// exist (start time 0 = unknown): a possibly-live lock is never removed.
fn process_start_time(pid: u32) -> Option<u64> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let Ok(mut sys) = System::new() else {
        tracing::warn!("cannot query running processes; treating lock owner as alive");
        return Some(0);
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    sys.process(pid).map(|p| p.start_time())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acquired(outcome: LockOutcome) -> AssetLock {
        match outcome {
            LockOutcome::Acquired(l) => l,
            LockOutcome::HeldBy(info) => panic!("expected to acquire, held by {info:?}"),
        }
    }

    #[test]
    fn acquire_conflict_and_release() {
        let dir = tempfile::tempdir().unwrap();
        let id = AssetId::new();
        let lock = acquired(AssetLock::acquire(dir.path(), id, "Material Studio").unwrap());
        assert!(lock_path(dir.path(), id).is_file());

        match AssetLock::acquire(dir.path(), id, "Vulpes Editor").unwrap() {
            LockOutcome::HeldBy(info) => {
                assert_eq!(info.application, "Material Studio");
                assert!(info.is_current_process());
            }
            LockOutcome::Acquired(_) => panic!("second acquire must report the holder"),
        }
        assert_eq!(
            current_lock(dir.path(), id).unwrap().unwrap().application,
            "Material Studio"
        );

        lock.release();
        assert!(!lock_path(dir.path(), id).exists());
        assert!(current_lock(dir.path(), id).unwrap().is_none());
        drop(acquired(
            AssetLock::acquire(dir.path(), id, "Vulpes Editor").unwrap(),
        ));
        assert!(!lock_path(dir.path(), id).exists(), "drop releases");
    }

    fn write_dead_lock(root: &Path, id: AssetId) {
        let path = lock_path(root, id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // PID u32::MAX - 1 is never a real process on supported systems.
        let info = LockInfo {
            pid: u32::MAX - 1,
            process_start: 1,
            application: "Ghost".into(),
            acquired_at: 1,
        };
        fs::write(&path, toml::to_string(&info).unwrap()).unwrap();
    }

    #[test]
    fn stale_lock_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let id = AssetId::new();
        write_dead_lock(dir.path(), id);
        let lock = acquired(AssetLock::acquire(dir.path(), id, "Material Studio").unwrap());
        assert_eq!(lock.info().application, "Material Studio");
    }

    #[test]
    fn corrupt_lock_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let id = AssetId::new();
        let path = lock_path(dir.path(), id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "garbage = [").unwrap();
        acquired(AssetLock::acquire(dir.path(), id, "X").unwrap());
    }

    #[test]
    fn pid_reuse_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let id = AssetId::new();
        let path = lock_path(dir.path(), id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut info = LockInfo::for_current_process("Old instance");
        if info.process_start == 0 {
            return; // start time unavailable on this platform; nothing to test
        }
        info.process_start -= 10; // same pid, different process
        fs::write(&path, toml::to_string(&info).unwrap()).unwrap();
        acquired(AssetLock::acquire(dir.path(), id, "New").unwrap());
    }

    #[test]
    fn cleanup_removes_only_stale() {
        let dir = tempfile::tempdir().unwrap();
        let live = AssetId::new();
        let _held = acquired(AssetLock::acquire(dir.path(), live, "Live").unwrap());
        write_dead_lock(dir.path(), AssetId::new());
        write_dead_lock(dir.path(), AssetId::new());
        assert_eq!(cleanup_stale_locks(dir.path()).unwrap(), 2);
        assert!(lock_path(dir.path(), live).is_file());
        assert_eq!(
            cleanup_stale_locks(tempfile::tempdir().unwrap().path()).unwrap(),
            0
        );
    }

    #[test]
    fn current_process_is_alive() {
        assert!(LockInfo::for_current_process("me").is_alive());
    }
}
