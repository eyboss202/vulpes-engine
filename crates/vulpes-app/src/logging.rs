//! Logging setup shared by every Vulpes binary: `tracing` events go to
//! stderr, to a per-application log file in the OS data directory, and to
//! an in-memory buffer that GUI log panels display.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;

use crate::dirs::AppDirs;
use crate::launch::AppId;

/// Log files larger than this are moved to `<name>.old.log` at startup.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
/// How many records the in-memory buffer keeps.
const BUFFER_CAPACITY: usize = 2000;
/// Default filter when `RUST_LOG` is not set.
const DEFAULT_FILTER: &str =
    "info,wgpu_core=warn,wgpu_hal=warn,naga=warn,eframe=warn,egui_wgpu=warn";

/// One captured log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    /// When the record was emitted.
    pub time: SystemTime,
    /// Severity.
    pub level: Level,
    /// Module path / target.
    pub target: String,
    /// Message, with structured fields appended as `key=value`.
    pub message: String,
}

/// Shared, bounded buffer of recent log records.
#[derive(Debug, Clone, Default)]
pub struct LogBuffer {
    inner: Arc<Mutex<VecDeque<LogRecord>>>,
}

impl LogBuffer {
    /// Copies out the buffered records, oldest first.
    pub fn snapshot(&self) -> Vec<LogRecord> {
        self.inner
            .lock()
            .map(|b| b.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Removes all buffered records.
    pub fn clear(&self) {
        if let Ok(mut b) = self.inner.lock() {
            b.clear();
        }
    }

    fn push(&self, record: LogRecord) {
        if let Ok(mut b) = self.inner.lock() {
            if b.len() == BUFFER_CAPACITY {
                b.pop_front();
            }
            b.push_back(record);
        }
    }
}

impl<S: Subscriber> Layer<S> for LogBuffer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        self.push(LogRecord {
            time: SystemTime::now(),
            level: *event.metadata().level(),
            target: event.metadata().target().to_string(),
            message: visitor.finish(),
        });
    }
}

#[derive(Default)]
struct MessageVisitor {
    message: String,
    fields: Vec<String>,
}

impl MessageVisitor {
    fn finish(mut self) -> String {
        for f in self.fields {
            if !self.message.is_empty() {
                self.message.push(' ');
            }
            self.message.push_str(&f);
        }
        self.message
    }
}

impl Visit for MessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            self.fields.push(format!("{}={value}", field.name()));
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            self.fields.push(format!("{}={value:?}", field.name()));
        }
    }
}

/// Keeps logging alive; drop it only at process exit (flushes the file).
#[derive(Debug)]
pub struct LoggingGuard {
    _file_guard: Option<tracing_appender::non_blocking::WorkerGuard>,
    /// Records for GUI log panels.
    pub buffer: LogBuffer,
    /// The log file, if it could be opened.
    pub log_file: Option<PathBuf>,
}

/// Initializes logging for `app`. Safe to call once per process; later
/// calls return a guard with a fresh buffer but do not reinstall the
/// subscriber.
pub fn init(app: AppId, dirs: &AppDirs) -> LoggingGuard {
    let buffer = LogBuffer::default();
    let log_path = dirs.log_file(app);
    let file = open_log_file(&log_path);
    let (file_writer, file_guard) = match file {
        Some(f) => {
            let (w, g) = tracing_appender::non_blocking(f);
            (Some(w), Some(g))
        }
        None => (None, None),
    };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_target(false);
    let file_layer = file_writer.map(|w| {
        tracing_subscriber::fmt::layer()
            .with_writer(w)
            .with_ansi(false)
    });
    let installed = tracing_subscriber::registry()
        .with(filter)
        .with(stderr_layer)
        .with(file_layer)
        .with(buffer.clone())
        .try_init()
        .is_ok();
    if installed {
        tracing::info!(
            version = vulpes_core::ENGINE_VERSION,
            log = %log_path.display(),
            "{} starting",
            app.display_name()
        );
    }
    LoggingGuard {
        _file_guard: file_guard,
        buffer,
        log_file: (installed && log_path.is_file()).then_some(log_path),
    }
}

fn open_log_file(path: &std::path::Path) -> Option<fs::File> {
    let dir = path.parent()?;
    fs::create_dir_all(dir).ok()?;
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_captures_messages_and_fields() {
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::registry().with(buffer.clone());
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(asset = "x", "texture missing");
        });
        let records = buffer.snapshot();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].level, Level::WARN);
        assert_eq!(records[0].message, "texture missing asset=x");
        buffer.clear();
        assert!(buffer.snapshot().is_empty());
    }

    #[test]
    fn buffer_is_bounded() {
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::registry().with(buffer.clone());
        tracing::subscriber::with_default(subscriber, || {
            for i in 0..BUFFER_CAPACITY + 10 {
                tracing::info!("{i}");
            }
        });
        let records = buffer.snapshot();
        assert_eq!(records.len(), BUFFER_CAPACITY);
        assert_eq!(records[0].message, "10");
    }
}
