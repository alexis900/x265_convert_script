//! Validation of permissions and available disk space before conversion.

use crate::config::Config;
use crate::logging;
use std::ffi::CString;
use std::fs;
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;

const R_OK: c_int = 4;
const W_OK: c_int = 2;

#[repr(C)]
struct StatvfsHead {
    f_bsize: u64,
    f_frsize: u64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    rest: [u64; 16],
}

unsafe extern "C" {
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn statvfs(path: *const c_char, buf: *mut c_void) -> c_int;
}

fn path_cstring(path: &Path) -> Result<CString, String> {
    CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| format!("Path contains NUL byte: {}", path.display()))
}

/// Return free bytes on the filesystem containing `path`.
pub fn free_space_bytes(path: &Path) -> Result<u64, String> {
    let c_path = path_cstring(path)?;
    let mut storage = [0u64; 32];
    let result = unsafe { statvfs(c_path.as_ptr(), storage.as_mut_ptr().cast::<c_void>()) };
    if result != 0 {
        return Err(format!(
            "Could not query filesystem space for {}: {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    let head = unsafe { &*(storage.as_ptr().cast::<StatvfsHead>()) };
    let block_size = if head.f_frsize > 0 {
        head.f_frsize
    } else {
        head.f_bsize
    };
    Ok(block_size.saturating_mul(head.f_bavail))
}

fn can_access(path: &Path, mode: c_int) -> bool {
    let Ok(c_path) = path_cstring(path) else {
        return false;
    };
    unsafe { access(c_path.as_ptr(), mode) == 0 }
}

fn nearest_existing_dir(path: &Path) -> Result<&Path, String> {
    let mut current = path;
    loop {
        if current.is_dir() {
            return Ok(current);
        }
        match current.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => current = parent,
            _ => {
                return Err(format!(
                    "No existing parent directory for {}",
                    path.display()
                ))
            }
        }
    }
}

/// Validate input readability, output/backup writability and free space.
pub fn validate_file(file: &Path, output_dir: Option<&Path>, cfg: &Config) -> Result<(), String> {
    if !file.is_file() {
        return Err(format!("Input file does not exist: {}", file.display()));
    }
    if !can_access(file, R_OK) {
        return Err(format!("Input file is not readable: {}", file.display()));
    }
    let target_dir = match output_dir {
        Some(dir) => dir,
        None => file.parent().unwrap_or_else(|| Path::new(".")),
    };
    let existing = nearest_existing_dir(target_dir)?;
    if !can_access(existing, W_OK) {
        return Err(format!(
            "Output directory is not writable: {}",
            existing.display()
        ));
    }
    let backup_existing = nearest_existing_dir(&cfg.backup_dir)?;
    if !can_access(backup_existing, W_OK) {
        return Err(format!(
            "Backup directory is not writable: {}",
            backup_existing.display()
        ));
    }
    if cfg.min_free_space_mb > 0 {
        let required = cfg.min_free_space_mb.saturating_mul(1024 * 1024);
        let free = free_space_bytes(existing)?;
        if free < required {
            let message = format!(
                "Insufficient disk space in {}: {} MiB free, {} MiB required",
                existing.display(),
                free / (1024 * 1024),
                cfg.min_free_space_mb
            );
            logging::error(&message);
            return Err(message);
        }
    }
    Ok(())
}

/// Ensure a directory exists and is writable.
pub fn ensure_writable_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .map_err(|error| format!("Could not create directory {}: {error}", dir.display()))?;
    if !can_access(dir, W_OK) {
        return Err(format!("Directory is not writable: {}", dir.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "x265-validation-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn reports_free_space() {
        let dir = temp_dir("space");
        let free = free_space_bytes(&dir).unwrap();
        assert!(free > 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_missing_input_and_unwritable_output() {
        let dir = temp_dir("perm");
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.backup_dir = dir.join("backup");
        cfg.min_free_space_mb = 0;
        let missing = dir.join("missing.mkv");
        assert!(validate_file(&missing, None, &cfg)
            .unwrap_err()
            .contains("does not exist"));
        let input = dir.join("video.mkv");
        fs::write(&input, b"data").unwrap();
        let readonly = dir.join("readonly");
        fs::create_dir_all(&readonly).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o555)).unwrap();
        let result = validate_file(&input, Some(&readonly), &cfg);
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.unwrap_err().contains("not writable"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_high_free_space_requirement() {
        let dir = temp_dir("low");
        let input = dir.join("video.mkv");
        fs::write(&input, b"data").unwrap();
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.backup_dir = dir.join("backup");
        cfg.min_free_space_mb = u64::MAX / (1024 * 1024);
        let error = validate_file(&input, None, &cfg).unwrap_err();
        assert!(error.contains("Insufficient disk space"));
        cfg.min_free_space_mb = 0;
        validate_file(&input, None, &cfg).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
