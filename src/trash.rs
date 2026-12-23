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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    pub name: String,
    pub original: String,
    pub size: u64,
    pub modified: u64,
}

/// Decode the original absolute path from a trashed filename.
pub fn decode_original(name: &str) -> Option<PathBuf> {
    let (_, flat) = name.split_once("__")?;
    if flat.is_empty() {
        return None;
    }
    Some(PathBuf::from(format!("/{}", flat.replace("__", "/"))))
}

fn safe_trash_name(name: &str) -> Option<&str> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return None;
    }
    Some(name)
}

/// List trashed files sorted by most recently modified.
pub fn list(cfg: &Config) -> Vec<TrashItem> {
    let Ok(entries) = fs::read_dir(&cfg.trash_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let original = decode_original(&name)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        items.push(TrashItem {
            name,
            original,
            size: metadata.len(),
            modified,
        });
    }
    items.sort_by_key(|right| std::cmp::Reverse(right.modified));
    items
}

fn move_file(source: &Path, destination: &Path) -> Result<(), String> {
    if fs::rename(source, destination).is_ok() {
        return Ok(());
    }
    fs::copy(source, destination)
        .map_err(|error| format!("Could not restore {}: {error}", destination.display()))?;
    fs::remove_file(source).map_err(|error| {
        format!(
            "Could not remove trashed copy {}: {error}",
            source.display()
        )
    })
}

/// Restore a trashed file to its original path.
pub fn restore(cfg: &Config, name: &str) -> Result<PathBuf, String> {
    let name = safe_trash_name(name).ok_or_else(|| "Invalid trash file name".to_string())?;
    let source = cfg.trash_dir.join(name);
    if !source.is_file() {
        return Err("Trashed file does not exist".to_string());
    }
    let original =
        decode_original(name).ok_or_else(|| "Could not decode original path".to_string())?;
    if original.exists() {
        return Err(format!(
            "Original path already exists: {}",
            original.display()
        ));
    }
    if let Some(parent) = original.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    move_file(&source, &original)?;
    logging::info(format!(
        "Restored from trash: {} -> {}",
        source.display(),
        original.display()
    ));
    Ok(original)
}

/// Permanently delete a file from trash.
pub fn delete(cfg: &Config, name: &str) -> Result<(), String> {
    let name = safe_trash_name(name).ok_or_else(|| "Invalid trash file name".to_string())?;
    let source = cfg.trash_dir.join(name);
    if !source.is_file() {
        return Err("Trashed file does not exist".to_string());
    }
    fs::remove_file(&source).map_err(|error| format!("Could not delete trashed file: {error}"))?;
    logging::info(format!("Deleted from trash: {}", source.display()));
    Ok(())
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
    fn decodes_lists_restores_and_deletes_trash_items() {
        let root = temp_dir("ui");
        let original = root.join("source").join("episode.h264.mkv");
        let trash = root.join("trash");
        fs::create_dir_all(&trash).unwrap();
        let trashed = root.join("input").join("episode.h264.mkv");
        fs::create_dir_all(trashed.parent().unwrap()).unwrap();
        fs::write(&trashed, b"episode-data").unwrap();
        let moved = move_to_trash_dir(&trash, &trashed).unwrap();
        let name = moved.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(decode_original(&name), Some(trashed.clone()));
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.trash_dir = trash.clone();
        let items = list(&cfg);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original, trashed.to_string_lossy());
        assert_eq!(items[0].size, 12);
        assert!(restore(&cfg, "bad/name").is_err());
        let restored = restore(&cfg, &name).unwrap();
        assert_eq!(restored, trashed);
        assert_eq!(fs::read(&trashed).unwrap(), b"episode-data");
        assert!(list(&cfg).is_empty());
        let moved_again = move_to_trash_dir(&trash, &trashed).unwrap();
        delete(&cfg, &moved_again.file_name().unwrap().to_string_lossy()).unwrap();
        assert!(!moved_again.exists());
        let _ = original;
        fs::remove_dir_all(root).unwrap();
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
