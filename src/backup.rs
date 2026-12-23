//! Backup creation, restoration helpers and temporary-file cleanup.

use crate::config::Config;
use crate::logging;
use std::ffi::c_uint;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

unsafe extern "C" {
    fn getuid() -> c_uint;
}

/// Replicates the Bash path flattening: drop leading '/', replace '/' with "__",
/// append ".bak" inside the backup directory.
pub fn backup_path_for_file(file: &Path, backup_dir: &Path) -> PathBuf {
    let mut safe = file.to_string_lossy().into_owned();
    if let Some(stripped) = safe.strip_prefix('/') {
        safe = stripped.to_string();
    }
    safe = safe.replace('/', "__");
    backup_dir.join(format!("{safe}.bak"))
}

/// Copy an input file into the backup directory before conversion.
pub fn backup_file(file: &Path, backup_dir: &Path) -> Result<PathBuf, String> {
    let backup_path = backup_path_for_file(file, backup_dir);
    if let Err(error) = fs::create_dir_all(backup_dir) {
        let message = format!(
            "Could not create backup directory: {}",
            backup_dir.display()
        );
        logging::error(&message);
        return Err(format!("{message}: {error}"));
    }
    if let Err(error) = fs::copy(file, &backup_path) {
        logging::error(format_args!("Backup failed for: {}", file.display()).to_string());
        return Err(format!("Backup failed for {}: {error}", file.display()));
    }
    logging::info(format!("Backup created for: {}", file.display()));
    Ok(backup_path)
}

/// Remove the backup copy associated with an input file.
pub fn delete_backup(file: &Path, backup_dir: &Path) -> Result<(), String> {
    let backup_path = backup_path_for_file(file, backup_dir);
    if !backup_path.is_file() {
        return Ok(());
    }
    if let Err(error) = fs::remove_file(&backup_path) {
        logging::error(format!("Could not delete backup for: {}", file.display()));
        return Err(format!(
            "Could not delete backup {}: {error}",
            backup_path.display()
        ));
    }
    logging::info(format!("Backup deleted for: {}", file.display()));
    Ok(())
}

/// Remove leftover estimation directories and temporary part files.
pub fn cleanup_temp_files(_cfg: &Config) {
    let tmp_root = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    if let Ok(entries) = fs::read_dir(&tmp_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            if !name.starts_with("tmp_h265_part_") || !name.ends_with(".mkv") {
                continue;
            }
            let is_file = entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false);
            if is_file {
                logging::info("Cleaning up temporary files...");
                let _ = fs::remove_file(&path);
            }
        }
    }

    let current_uid = unsafe { getuid() };
    if let Ok(entries) = fs::read_dir(&tmp_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            if !name.starts_with("x265_estimate.") {
                continue;
            }
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            let owned = entry
                .metadata()
                .map(|meta| meta.uid() == current_uid)
                .unwrap_or(false);
            if is_dir && owned {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }
    logging::info("Temporary files cleaned up.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("x265-backup-test-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn builds_flat_backup_path() {
        let path = backup_path_for_file(
            Path::new("/mnt/4TB/Multimedia/Series/Chapter 1.mkv"),
            Path::new("/tmp/backup"),
        );
        assert_eq!(
            path,
            PathBuf::from("/tmp/backup/mnt__4TB__Multimedia__Series__Chapter 1.mkv.bak")
        );
    }

    #[test]
    fn creates_and_deletes_backup() {
        let dir = temp_dir();
        let source = dir.join("video.mkv");
        let backup_dir = dir.join("backup");
        fs::write(&source, b"content").unwrap();
        let backup = backup_file(&source, &backup_dir).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), b"content");
        delete_backup(&source, &backup_dir).unwrap();
        assert!(!backup.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
