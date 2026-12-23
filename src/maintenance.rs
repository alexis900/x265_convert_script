//! Automatic maintenance: orphan backups, stale generated files, old logs and temp dirs.

use crate::config::Config;
use crate::logging;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CleanupReport {
    pub orphan_backups: u64,
    pub stale_outputs: u64,
    pub old_files: u64,
    pub temp_dirs: u64,
    pub trash_expired: u64,
    pub bytes_freed: u64,
    pub bytes_trashed: u64,
}

impl CleanupReport {
    pub fn total_removed(&self) -> u64 {
        self.orphan_backups
            + self.stale_outputs
            + self.old_files
            + self.temp_dirs
            + self.trash_expired
    }
}

fn age_secs(modified: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default()
        .as_secs()
}

/// Reconstruct the original path encoded in a flat `.bak` backup file name.
pub fn decode_backup_name(file_name: &str) -> Option<PathBuf> {
    let stem = file_name.strip_suffix(".bak")?;
    if stem.is_empty() {
        return None;
    }
    Some(PathBuf::from(format!("/{}", stem.replace("__", "/"))))
}

/// Remove backups whose original input file no longer exists.
pub fn cleanup_orphan_backups(backup_dir: &Path) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(backup_dir) else {
        return (0, 0);
    };
    let mut removed = 0;
    let mut bytes = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".bak") {
            continue;
        }
        let Some(original) = decode_backup_name(&name) else {
            continue;
        };
        if original.exists() {
            continue;
        }
        if let Ok(metadata) = entry.metadata() {
            if metadata.is_file() && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
                bytes += metadata.len();
            }
        }
    }
    (removed, bytes)
}

fn has_double_codec_token(name: &str) -> bool {
    let tokens: Vec<&str> = name.split('.').collect();
    let codec_tokens = ["h264", "h265", "x264", "x265", "hevc"];
    let mut count = 0;
    for token in &tokens[..tokens.len().saturating_sub(1)] {
        if codec_tokens.contains(&token.to_ascii_lowercase().as_str()) {
            count += 1;
        }
    }
    count >= 2
}

/// Derive the source path for a malformed generated output such as
/// `episode.h264.x265.mkv` -> `episode.h264.mkv` (or `...x265.nfo` -> `.h264.nfo`).
fn source_for_double_output(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy();
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 4 {
        return None;
    }
    let codec_tokens = ["h264", "h265", "x264", "x265", "hevc"];
    let mut index = None;
    for position in (1..parts.len() - 1).rev() {
        if codec_tokens.contains(&parts[position].to_ascii_lowercase().as_str()) {
            index = Some(position);
            break;
        }
    }
    let index = index?;
    let mut rebuilt: Vec<&str> = parts.clone();
    rebuilt.remove(index);
    path.parent().map(|parent| parent.join(rebuilt.join(".")))
}

/// Move malformed legacy generated outputs like `episode.h264.x265.mkv` to trash,
/// but only when their source file still exists (never touch the only copy).
pub fn cleanup_stale_outputs(root: &Path, min_age_secs: u64, trash_dir: &Path) -> (u64, u64) {
    fn walk(dir: &Path, min_age: u64, trash_dir: &Path, removed: &mut u64, bytes: &mut u64) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if entry.file_name() != "backup" && entry.file_name() != ".trash" {
                    walk(&path, min_age, trash_dir, removed, bytes);
                }
            } else if file_type.is_file() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !has_double_codec_token(&name) {
                    continue;
                }
                let Some(source) = source_for_double_output(&path) else {
                    continue;
                };
                if !source.is_file() {
                    continue;
                }
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                if age_secs(metadata.modified().unwrap_or(SystemTime::now())) < min_age {
                    continue;
                }
                if crate::trash::move_to_trash_dir(trash_dir, &path).is_ok() {
                    *removed += 1;
                    *bytes += metadata.len();
                }
            }
        }
    }
    let mut removed = 0;
    let mut bytes = 0;
    walk(root, min_age_secs, trash_dir, &mut removed, &mut bytes);
    (removed, bytes)
}

/// Remove `.old` files older than `max_age_secs` in the given directories.
pub fn cleanup_old_files(dirs: &[PathBuf], max_age_secs: u64) -> (u64, u64) {
    let mut removed = 0;
    let mut bytes = 0;
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".old") {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file()
                || age_secs(metadata.modified().unwrap_or(SystemTime::now())) < max_age_secs
            {
                continue;
            }
            if fs::remove_file(entry.path()).is_ok() {
                removed += 1;
                bytes += metadata.len();
            }
        }
    }
    (removed, bytes)
}

/// Remove old estimation temp directories from a temp root.
pub fn cleanup_temp_dirs_in(tmp_root: &Path, min_age_secs: u64) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(tmp_root) else {
        return (0, 0);
    };
    let uid = unsafe { getuid() };
    let mut removed = 0;
    let mut bytes = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("x265_estimate.") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_dir() || metadata.uid() != uid {
            continue;
        }
        if age_secs(metadata.modified().unwrap_or(SystemTime::now())) < min_age_secs {
            continue;
        }
        let size = dir_size(&entry.path());
        if fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
            bytes += size;
        }
    }
    (removed, bytes)
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            entry
                .metadata()
                .map(|metadata| {
                    if metadata.is_dir() {
                        dir_size(&entry.path())
                    } else {
                        metadata.len()
                    }
                })
                .unwrap_or(0)
        })
        .sum()
}

unsafe extern "C" {
    fn getuid() -> u32;
}

/// Run all cleanup tasks. `include_library` enables legacy output scanning.
pub fn cleanup_all(cfg: &Config, include_library: bool) -> CleanupReport {
    let mut report = CleanupReport::default();
    let (count, bytes) = cleanup_orphan_backups(&cfg.backup_dir);
    report.orphan_backups += count;
    report.bytes_freed += bytes;

    let old_days = cfg.cleanup_old_days.max(1) * 86_400;
    let mut old_dirs = Vec::new();
    for path in [&cfg.log_file, &cfg.ffmpeg_log_file, &cfg.remaining_log] {
        if let Some(parent) = path.parent() {
            old_dirs.push(parent.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            old_dirs.push(parent.to_path_buf());
        }
    }
    let (count, bytes) = cleanup_old_files(&old_dirs, old_days);
    report.old_files += count;
    report.bytes_freed += bytes;

    let tmp_root = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let (count, bytes) = cleanup_temp_dirs_in(&tmp_root, 3_600);
    report.temp_dirs += count;
    report.bytes_freed += bytes;

    if include_library && !cfg.actual_dir.as_os_str().is_empty() {
        let (count, bytes) = cleanup_stale_outputs(&cfg.actual_dir, 3_600, &cfg.trash_dir);
        report.stale_outputs += count;
        report.bytes_trashed += bytes;
    }
    let (count, bytes) = crate::trash::cleanup_trash(cfg);
    report.trash_expired += count;
    report.bytes_freed += bytes;
    if report.total_removed() > 0 {
        logging::info(format!(
            "Maintenance cleanup: {} backups huérfanos, {} salidas a papelera, {} .old, {} temporales, {} caducados de papelera ({} bytes liberados)",
            report.orphan_backups,
            report.stale_outputs,
            report.old_files,
            report.temp_dirs,
            report.trash_expired,
            report.bytes_freed
        ));
    }
    report
}

/// Format a report for CLI output.
pub fn report_summary(report: &CleanupReport) -> String {
    format!(
        "orphan_backups={} stale_outputs={} old_files={} temp_dirs={} trash_expired={} bytes_freed={} bytes_trashed={}",
        report.orphan_backups,
        report.stale_outputs,
        report.old_files,
        report.temp_dirs,
        report.trash_expired,
        report.bytes_freed,
        report.bytes_trashed
    )
}

/// Convert days to seconds helper for tests.
pub fn days(days: u64) -> Duration {
    Duration::from_secs(days * 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("x265-maint-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn backdate(path: &Path, secs: u64) {
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn removes_only_orphan_backups() {
        let root = temp_dir("backup");
        let backup = root.join("backup");
        fs::create_dir_all(&backup).unwrap();
        let existing = root.join("existing.mkv");
        fs::write(&existing, b"data").unwrap();
        let keep_name = format!(
            "{}.bak",
            existing
                .to_string_lossy()
                .trim_start_matches('/')
                .replace('/', "__")
        );
        fs::write(backup.join(&keep_name), b"data").unwrap();
        let orphan = backup.join("tmp__missing__file.mkv.bak");
        fs::write(&orphan, b"old").unwrap();
        let (removed, _) = cleanup_orphan_backups(&backup);
        assert_eq!(removed, 1);
        assert!(!orphan.exists());
        assert!(backup.join(keep_name).is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removes_stale_double_codec_outputs_only_when_source_exists() {
        let root = temp_dir("stale");
        let source = root.join("episode.h264.mkv");
        fs::write(&source, b"source").unwrap();
        let stale = root.join("episode.h264.x265.mkv");
        fs::write(&stale, b"broken").unwrap();
        backdate(&stale, 7200);
        let orphan = root.join("legacy");
        fs::create_dir_all(&orphan).unwrap();
        let only_copy = orphan.join("old.h264.x265.mkv");
        fs::write(&only_copy, b"valid old output").unwrap();
        backdate(&only_copy, 7200);
        let fresh = root.join("fresh.h264.x265.mkv");
        fs::write(&fresh, b"new").unwrap();
        let trash = root.join("trash");
        let (removed, moved_bytes) = cleanup_stale_outputs(&root, 3600, &trash);
        assert_eq!(removed, 1);
        assert_eq!(moved_bytes, 6);
        assert!(!stale.exists());
        assert!(fresh.exists());
        assert!(only_copy.exists());
        assert!(fs::read_dir(&trash)
            .unwrap()
            .flatten()
            .any(|e| e.path().is_file()));
        let old = root.join("app.log.old");
        fs::write(&old, b"log").unwrap();
        backdate(&old, 8 * 86_400);
        let (removed, _) = cleanup_old_files(std::slice::from_ref(&root), 7 * 86_400);
        assert_eq!(removed, 1);
        assert!(!old.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removes_old_temp_dirs_and_decodes_backup_names() {
        assert_eq!(
            decode_backup_name("mnt__4TB__video.mkv.bak"),
            Some(PathBuf::from("/mnt/4TB/video.mkv"))
        );
        assert_eq!(decode_backup_name("bad.txt"), None);
        let root = temp_dir("tmp");
        let tmp_dir = root.join("x265_estimate.123.0.0");
        fs::create_dir_all(&tmp_dir).unwrap();
        fs::write(tmp_dir.join("part.mkv"), b"temp").unwrap();
        let dir_file = File::open(&tmp_dir).unwrap();
        dir_file
            .set_modified(SystemTime::now() - Duration::from_secs(7200))
            .unwrap();
        let (removed, bytes) = cleanup_temp_dirs_in(&root, 3600);
        assert_eq!(removed, 1);
        assert_eq!(bytes, 4);
        assert!(!tmp_dir.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_summary_and_days() {
        let report = CleanupReport {
            orphan_backups: 1,
            stale_outputs: 2,
            old_files: 3,
            temp_dirs: 4,
            trash_expired: 5,
            bytes_freed: 6,
            bytes_trashed: 7,
        };
        assert_eq!(report.total_removed(), 15);
        assert!(report_summary(&report).contains("temp_dirs=4"));
        assert_eq!(days(2), Duration::from_secs(172_800));
    }
}
