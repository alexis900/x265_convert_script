//! Recycle-bin style trashing for replaced originals and obsolete outputs.

use crate::config::Config;
use crate::logging;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn flatten(path: &Path) -> String {
    let mut text = path.to_string_lossy().into_owned();
    if let Some(stripped) = text.strip_prefix('/') {
        text = stripped.to_string();
    }
    text.replace('/', "__")
}

fn timestamp_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

/// Move a file to the configured trash directory, creating it if needed.
pub fn move_to_trash_dir(trash_dir: &Path, path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }
    fs::create_dir_all(trash_dir).map_err(|error| {
        format!(
            "Could not create trash directory {}: {error}",
            trash_dir.display()
        )
    })?;
    let stamp = timestamp_nanos();
    let name = format!("{stamp}__{}", flatten(path));
    let target = trash_dir.join(name);
    if fs::rename(path, &target).is_err() {
        // Cross-filesystem fallback: copy content and metadata, then remove original.
        fs::copy(path, &target)
            .map_err(|error| format!("Could not move {} to trash: {error}", path.display()))?;
        fs::remove_file(path).map_err(|error| {
            format!(
                "Could not remove original after trashing {}: {error}",
                path.display()
            )
        })?;
    }
    logging::info(format!(
        "Moved to trash: {} -> {}",
        path.display(),
        target.display()
    ));
    Ok(target)
}

/// Move a file to the configured trash directory.
pub fn move_to_trash(cfg: &Config, path: &Path) -> Result<PathBuf, String> {
    move_to_trash_dir(&cfg.trash_dir, path)
}

/// Hard-delete trashed files older than the retention period.
pub fn cleanup_trash(cfg: &Config) -> (u64, u64) {
    let retention = cfg.trash_retention_days.max(1) * 86_400;
    let Ok(entries) = fs::read_dir(&cfg.trash_dir) else {
        return (0, 0);
    };
    let mut removed = 0;
    let mut bytes = 0;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let age = metadata
            .modified()
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        if age < retention {
            continue;
        }
        if fs::remove_file(entry.path()).is_ok() {
            removed += 1;
            bytes += metadata.len();
        }
    }
    (removed, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = timestamp_nanos();
        let path =
            std::env::temp_dir().join(format!("x265-trash-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn moves_files_to_trash_and_expires_old_entries() {
        let root = temp_dir("move");
        let source = root.join("video.h264.mkv");
        fs::write(&source, b"content").unwrap();
        let trash = root.join("trash");
        let moved = move_to_trash_dir(&trash, &source).unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(&moved).unwrap(), b"content");
        assert!(moved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("video.h264.mkv"));

        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.trash_dir = trash.clone();
        cfg.trash_retention_days = 7;
        let file = fs::File::options().write(true).open(&moved).unwrap();
        file.set_modified(SystemTime::now() - std::time::Duration::from_secs(8 * 86_400))
            .unwrap();
        let (removed, bytes) = cleanup_trash(&cfg);
        assert_eq!(removed, 1);
        assert_eq!(bytes, 7);
        assert!(!moved.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
