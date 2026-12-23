//! Secure self-update: download, SHA-256 verification, backup and rollback.
//!
//! Update metadata can be provided by the remote version manifest
//! (`UPDATE_URL` / `UPDATE_SHA256`) or overridden by configuration keys
//! `UPDATE_URL` / `UPDATE_SHA256`. Updates are refused without a checksum.

use crate::config::Config;
use crate::logging;
use crate::sha256;
use crate::update;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
/// Where and with which checksum to fetch an update.
pub struct UpdateSpec {
    pub url: String,
    pub sha256: String,
}

fn manifest_value(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    text.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix(&prefix).map(|value| {
            value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string()
        })
    })
}

/// Parse optional update location/checksum from a version manifest.
pub fn parse_update_spec(text: &str) -> UpdateSpec {
    UpdateSpec {
        url: manifest_value(text, "UPDATE_URL").unwrap_or_default(),
        sha256: manifest_value(text, "UPDATE_SHA256")
            .unwrap_or_default()
            .to_ascii_lowercase(),
    }
}

/// Download `url` to `destination` (supports `file://` and http/https via curl).
pub fn download(url: &str, destination: &Path) -> Result<(), String> {
    if let Some(path) = url.strip_prefix("file://") {
        fs::copy(path, destination)
            .map(|_| ())
            .map_err(|error| format!("Could not copy update file {path}: {error}"))?;
        return Ok(());
    }
    let status = Command::new("curl")
        .args(["-fsSL", "--max-time", "60", "-o"])
        .arg(destination)
        .arg(url)
        .status()
        .map_err(|error| format!("Could not execute curl: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Could not download update from {url} (curl status {})",
            status.code().unwrap_or(-1)
        ))
    }
}

/// Verify that the file contents match `expected_hex`.
pub fn verify_checksum(path: &Path, expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Invalid UPDATE_SHA256 checksum: {expected_hex}"));
    }
    let bytes = fs::read(path).map_err(|error| {
        format!(
            "Could not read downloaded update {}: {error}",
            path.display()
        )
    })?;
    let actual = sha256::hex(&bytes);
    if actual != expected {
        return Err(format!(
            "Update checksum mismatch: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

/// Path of the backup kept for rollback.
pub fn backup_path(current_exe: &Path) -> PathBuf {
    let mut value: OsString = current_exe.as_os_str().to_os_string();
    value.push(".old");
    PathBuf::from(value)
}

/// Replace `current_exe` with `new_binary`, keeping a backup for rollback.
pub fn install_with_backup(current_exe: &Path, new_binary: &Path) -> Result<PathBuf, String> {
    let backup = backup_path(current_exe);
    let parent = current_exe
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = parent.join(format!(
        ".{}.update.tmp",
        current_exe
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("x265")
    ));
    fs::copy(new_binary, &temp)
        .map_err(|error| format!("Could not stage update at {}: {error}", temp.display()))?;
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Could not chmod update: {error}"))?;
    if backup.exists() {
        fs::remove_file(&backup)
            .map_err(|error| format!("Could not remove old backup: {error}"))?;
    }
    fs::rename(current_exe, &backup)
        .map_err(|error| format!("Could not back up current executable: {error}"))?;
    if let Err(error) = fs::rename(&temp, current_exe) {
        let _ = fs::rename(&backup, current_exe);
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not install update: {error}"));
    }
    logging::info(format!(
        "Update installed at {}; backup: {}",
        current_exe.display(),
        backup.display()
    ));
    Ok(backup)
}

/// Restore the previous executable from its `.old` backup.
pub fn rollback(current_exe: &Path) -> Result<PathBuf, String> {
    let backup = backup_path(current_exe);
    if !backup.is_file() {
        return Err(format!("No update backup found at {}", backup.display()));
    }
    let parent = current_exe
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = parent.join(format!(
        ".{}.rollback.tmp",
        current_exe
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("x265")
    ));
    fs::copy(&backup, &temp).map_err(|error| format!("Could not stage rollback: {error}"))?;
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Could not chmod rollback: {error}"))?;
    fs::rename(&temp, current_exe).map_err(|error| format!("Could not roll back: {error}"))?;
    logging::info(format!("Rolled back executable to {}", backup.display()));
    Ok(backup)
}

/// Check for updates and apply them securely when configured.
pub fn perform_update(
    cfg: &Config,
    version_path: &Path,
    current_exe: &Path,
) -> Result<String, String> {
    let contents = fs::read_to_string(version_path).map_err(|error| {
        format!(
            "Could not read version file {}: {error}",
            version_path.display()
        )
    })?;
    let local = update::parse_version_info(&contents)?;
    let remote = update::fetch_text(&cfg.check_latest_version)?;
    match update::evaluate_update(&local, &remote) {
        update::UpdateOutcome::Latest { current } => {
            Ok(format!("You are using the latest version: {current}"))
        }
        update::UpdateOutcome::Warning(message) => Err(message),
        update::UpdateOutcome::Available {
            latest,
            latest_channel,
            ..
        } => {
            let spec = parse_update_spec(&remote);
            let url = if cfg.update_url.trim().is_empty() {
                spec.url
            } else {
                cfg.update_url.trim().to_string()
            };
            let expected = if cfg.update_sha256.trim().is_empty() {
                spec.sha256
            } else {
                cfg.update_sha256.trim().to_ascii_lowercase()
            };
            if url.is_empty() || expected.is_empty() {
                return Err(
                    "Update available but UPDATE_URL/UPDATE_SHA256 are not configured; refusing unverified update."
                        .to_string(),
                );
            }
            let temp = current_exe.with_extension("download.tmp");
            if let Some(parent) = temp.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let download_result = download(&url, &temp)
                .and_then(|()| verify_checksum(&temp, &expected))
                .and_then(|()| install_with_backup(current_exe, &temp));
            let _ = fs::remove_file(&temp);
            download_result?;
            Ok(format!(
                "Updated to {latest}-{latest_channel}; backup saved as {}",
                backup_path(current_exe).display()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "x265-selfupdate-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_manifest_update_spec() {
        let spec =
            parse_update_spec("VERSION=1.0.0\nUPDATE_URL=\"https://x/a\"\nUPDATE_SHA256=ABC\n");
        assert_eq!(spec.url, "https://x/a");
        assert_eq!(spec.sha256, "abc");
    }

    #[test]
    fn verifies_and_installs_with_rollback() {
        let dir = temp_dir("install");
        let current = dir.join("convert_x265");
        let new_file = dir.join("new");
        fs::write(&current, b"old-binary").unwrap();
        fs::write(&new_file, b"new-binary").unwrap();
        let checksum = sha256::hex(b"new-binary");
        verify_checksum(&new_file, &checksum).unwrap();
        assert!(verify_checksum(&new_file, &"0".repeat(64)).is_err());
        assert!(verify_checksum(&new_file, "bad").is_err());
        let backup = install_with_backup(&current, &new_file).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"new-binary");
        assert_eq!(fs::read(&backup).unwrap(), b"old-binary");
        rollback(&current).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"old-binary");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn downloads_file_urls() {
        let dir = temp_dir("download");
        let source = dir.join("source");
        let target = dir.join("target");
        fs::write(&source, b"payload").unwrap();
        download(&format!("file://{}", source.display()), &target).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"payload");
        fs::remove_dir_all(dir).unwrap();
    }
}
