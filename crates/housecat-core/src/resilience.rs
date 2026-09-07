//! File logging and crash diagnostics.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use log::{LevelFilter, Log, Metadata, Record};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const APPROVED_LOG_TARGETS: &[&str] = &["housecat", "housecat_lib"];

fn approved_log_target(target: &str) -> bool {
    APPROVED_LOG_TARGETS
        .iter()
        .any(|prefix| target == *prefix || target.starts_with(&format!("{prefix}::")))
}

pub struct FileLogger {
    file: Mutex<std::fs::File>,
    path: PathBuf,
}

impl FileLogger {
    pub fn initialize(data_dir: &Path) -> std::io::Result<Arc<Self>> {
        let log_dir = data_dir.join("logs");
        fs::create_dir_all(&log_dir)?;
        let path = log_dir.join("housecat.log");
        if path
            .metadata()
            .map(|m| m.len() > MAX_LOG_BYTES)
            .unwrap_or(false)
        {
            let old = log_dir.join("housecat.log.1");
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&path, old);
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Arc::new(Self {
            file: Mutex::new(file),
            path,
        }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn record_crash(&self, _info: &str) {
        // Panic payloads can include customer content or filesystem paths.
        // Persist only a fixed category; the payload remains process-local.
        self.write_line("ERROR", "PANIC: application panic");
    }
    fn write_line(&self, level: &str, message: &str) {
        if let Ok(mut file) = self.file.lock() {
            let line = format!("{} [{}] {}\n", chrono::Utc::now().to_rfc3339(), level, message);
            if file.metadata().map(|m| m.len() + line.len() as u64 > MAX_LOG_BYTES).unwrap_or(false) {
                let rotated = self.path.with_extension("log.1");
                let _ = fs::remove_file(&rotated);
                let _ = fs::rename(&self.path, &rotated);
                if let Ok(new_file) = OpenOptions::new().create(true).append(true).open(&self.path) {
                    *file = new_file;
                }
            }
            let _ = file.write_all(line.as_bytes());
        }
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) && approved_log_target(record.target()) {
            self.write_line(record.level().as_str(), &record.args().to_string());
        }
    }
    fn flush(&self) {}
}

pub fn install_panic_hook(logger: Arc<FileLogger>) {
    std::panic::set_hook(Box::new(move |panic| {
        let location = panic
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".into());
        logger.record_crash(&format!(
            "at {location}: {}",
            panic_message(panic.payload())
        ));
    }));
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".into())
}

pub fn logs_directory(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

pub fn init_logging(data_dir: &Path) -> std::io::Result<Arc<FileLogger>> {
    let logger = FileLogger::initialize(data_dir)?;
    log::set_max_level(LevelFilter::Info);
    log::set_boxed_logger(Box::new(logger.clone()))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    install_panic_hook(logger.clone());
    Ok(logger)
}

pub fn install_fallback_panic_hook() {
    std::panic::set_hook(Box::new(|_panic| {
        // The file logger may be unavailable, so retain only a fixed marker;
        // panic payloads can contain customer text and filesystem paths.
        eprintln!("HouseCat panic: application panic");
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn writes_and_rotates_log_files() {
        let dir = tempdir().unwrap();
        let logger = FileLogger::initialize(dir.path()).unwrap();
        logger.write_line("ERROR", &"x".repeat(MAX_LOG_BYTES as usize));
        logger.write_line("ERROR", "command failed");
        assert!(logger.path().exists());
        assert!(logger.path().with_extension("log.1").exists());
        assert!(fs::read_to_string(logger.path())
            .unwrap()
            .contains("command failed"));
    }

    #[test]
    fn panic_records_are_written() {
        let dir = tempdir().unwrap();
        let logger = FileLogger::initialize(dir.path()).unwrap();
        logger.record_crash("test panic with C:/private/SENTINEL_SECRET");
        assert!(fs::read_to_string(logger.path())
            .unwrap()
            .contains("PANIC: application panic"));
    }

    #[test]
    fn panic_diagnostics_do_not_persist_payloads() {
        let dir = tempdir().unwrap();
        let logger = FileLogger::initialize(dir.path()).unwrap();
        logger.record_crash("PANIC_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE");
        let contents = fs::read_to_string(logger.path()).unwrap();
        assert!(!contents.contains("PANIC_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE"));
    }

    #[test]
    fn drops_foreign_log_targets_before_persisting_them() {
        let dir = tempdir().unwrap();
        let logger = FileLogger::initialize(dir.path()).unwrap();
        let sentinel = "FOREIGN_TARGET_SECRET_SOURCE_TEXT";
        // Keep the format arguments temporary inline; Rust 1.88 rejects storing
        // a `format_args!` value that borrows a local string.
        let record = Record::builder()
            .args(format_args!("FOREIGN_TARGET_SECRET_SOURCE_TEXT"))
            .level(log::Level::Error)
            .target("foreign::target")
            .build();

        logger.log(&record);

        let contents = fs::read_to_string(logger.path()).unwrap();
        assert!(!contents.contains(sentinel));
        assert!(!contents.contains("foreign::target"));
    }
}
