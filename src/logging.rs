//! Leveled logging with terminal colors and automatic file rotation.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_SIZE: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
/// Severity levels ordered from debug to error.
pub enum LogLevel {
    Debug = 0,
    Info = 1,
    Warning = 2,
    Error = 3,
}

impl LogLevel {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "DEBUG" => Some(Self::Debug),
            "INFO" => Some(Self::Info),
            "WARNING" => Some(Self::Warning),
            "ERROR" => Some(Self::Error),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }
}

struct Logger {
    file: PathBuf,
    level: LogLevel,
}

static LOGGER: Mutex<Option<Logger>> = Mutex::new(None);

/// Initialize the global logger with a file path and level.
pub fn init(file: PathBuf, level: LogLevel) {
    if let Some(parent) = file.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    if let Ok(mut guard) = LOGGER.lock() {
        *guard = Some(Logger { file, level });
    }
}

/// Change the global logger level at runtime.
pub fn set_level(level: LogLevel) {
    if let Ok(mut guard) = LOGGER.lock() {
        if let Some(logger) = guard.as_mut() {
            logger.level = level;
        }
    }
}

/// Return the configured global log level.
pub fn current_level() -> LogLevel {
    LOGGER
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|logger| logger.level))
        .unwrap_or(LogLevel::Debug)
}

/// Log a DEBUG message.
pub fn debug(message: impl AsRef<str>) {
    log(LogLevel::Debug, message);
}

/// Log an INFO message.
pub fn info(message: impl AsRef<str>) {
    log(LogLevel::Info, message);
}

/// Log a WARNING message.
pub fn warning(message: impl AsRef<str>) {
    log(LogLevel::Warning, message);
}

/// Log an ERROR message.
pub fn error(message: impl AsRef<str>) {
    log(LogLevel::Error, message);
}

/// Write a leveled log line to stdout and the configured file.
pub fn log(level: LogLevel, message: impl AsRef<str>) {
    write_log(level, message.as_ref(), false, None);
}

/// Write a leveled log line to stderr and the configured file.
pub fn log_err(level: LogLevel, message: impl AsRef<str>) {
    write_log(level, message.as_ref(), true, None);
}

/// Log to stdout and to an explicit file (used by check_x265's remaining log).
pub fn log_file(level: LogLevel, message: impl AsRef<str>, file: &Path) {
    write_log(level, message.as_ref(), false, Some(file));
}

fn write_log(level: LogLevel, message: &str, to_stderr: bool, explicit_file: Option<&Path>) {
    let (default_file, configured_level) = match LOGGER.lock() {
        Ok(guard) => guard
            .as_ref()
            .map(|logger| (Some(logger.file.clone()), logger.level))
            .unwrap_or((None, LogLevel::Debug)),
        Err(_) => (None, LogLevel::Debug),
    };

    if level < configured_level {
        return;
    }

    let line = format_line(level, message);

    if to_stderr {
        let mut err = std::io::stderr().lock();
        let colored = colorize(level, &line, std::io::stderr().is_terminal());
        let _ = writeln!(err, "{colored}");
    } else {
        let mut out = std::io::stdout().lock();
        let colored = colorize(level, &line, std::io::stdout().is_terminal());
        let _ = writeln!(out, "{colored}");
    }

    if let Some(file) = explicit_file.or(default_file.as_deref()) {
        if let Some(parent) = file.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        rotate_if_needed(file, MAX_LOG_SIZE);
        if let Ok(mut handle) = OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(handle, "{line}");
        }
    }
}

fn format_line(level: LogLevel, message: &str) -> String {
    format!("[{}] [{}] {}", timestamp(), level.as_str(), message)
}

fn colorize(level: LogLevel, line: &str, terminal: bool) -> String {
    if !terminal {
        return line.to_string();
    }
    let code = match level {
        LogLevel::Debug => "36",
        LogLevel::Info => "32",
        LogLevel::Warning => "33",
        LogLevel::Error => "31",
    };
    format!("\x1b[{code}m{line}\x1b[0m")
}

fn rotated_path(file: &Path) -> PathBuf {
    let mut value: OsString = file.as_os_str().to_os_string();
    value.push(".old");
    PathBuf::from(value)
}

fn rotate_if_needed(file: &Path, limit: u64) {
    let Ok(metadata) = fs::metadata(file) else {
        return;
    };
    if metadata.len() < limit {
        return;
    }
    let old = rotated_path(file);
    let _ = fs::remove_file(&old);
    let _ = fs::rename(file, old);
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_levels() {
        assert_eq!(LogLevel::parse("DEBUG"), Some(LogLevel::Debug));
        assert_eq!(LogLevel::parse("INFO"), Some(LogLevel::Info));
        assert_eq!(LogLevel::parse("WARNING"), Some(LogLevel::Warning));
        assert_eq!(LogLevel::parse("ERROR"), Some(LogLevel::Error));
        assert_eq!(LogLevel::parse("info"), None);
    }

    #[test]
    fn formats_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    }

    #[test]
    fn formats_and_colors_levels() {
        let line = format_line(LogLevel::Warning, "careful");
        assert!(line.contains("[WARNING] careful"));
        assert_eq!(colorize(LogLevel::Error, "x", false), "x");
        assert_eq!(colorize(LogLevel::Error, "x", true), "\x1b[31mx\x1b[0m");
        assert_eq!(colorize(LogLevel::Debug, "x", true), "\x1b[36mx\x1b[0m");
        assert_eq!(colorize(LogLevel::Info, "x", true), "\x1b[32mx\x1b[0m");
        assert_eq!(colorize(LogLevel::Warning, "x", true), "\x1b[33mx\x1b[0m");
    }

    #[test]
    fn rotates_log_when_limit_reached() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("x265-log-rotate-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("main.log");
        fs::write(&file, b"old-content").unwrap();
        rotate_if_needed(&file, 4);
        assert!(!file.exists());
        assert_eq!(fs::read(rotated_path(&file)).unwrap(), b"old-content");
        fs::write(&file, b"new").unwrap();
        rotate_if_needed(&file, 100);
        assert!(file.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
