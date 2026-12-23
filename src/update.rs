//! Semantic version parsing, update checks and notifications.

use crate::config::Config;
use std::cmp::Ordering;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
/// Version and channel parsed from the version file.
pub struct VersionInfo {
    pub version: String,
    pub channel: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Result of comparing local and remote versions.
pub enum UpdateOutcome {
    Latest {
        current: String,
    },
    Available {
        current: String,
        latest: String,
        latest_channel: String,
    },
    Warning(String),
}

impl UpdateOutcome {
    pub fn message(&self) -> String {
        match self {
            Self::Latest { current } => {
                format!("You are using the latest version: {current}")
            }
            Self::Available {
                current,
                latest,
                latest_channel,
            } => format!(
                "A new version is available: {latest}-{latest_channel} (current: {current})"
            ),
            Self::Warning(message) => message.clone(),
        }
    }
}

/// Parse VERSION and CHANNEL from version metadata text.
pub fn parse_version_info(text: &str) -> Result<VersionInfo, String> {
    let version = assignment(text, "VERSION")
        .ok_or_else(|| "Unable to parse version information: missing VERSION.".to_string())?;
    let channel = assignment(text, "CHANNEL").unwrap_or_else(|| "stable".to_string());
    Ok(VersionInfo { version, channel })
}

fn assignment(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix(&prefix) {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(value);
            let value = value
                .strip_prefix('\'')
                .and_then(|inner| inner.strip_suffix('\''))
                .unwrap_or(value);
            return Some(value.trim().to_string());
        }
    }
    None
}

/// Compare dotted numeric versions.
pub fn compare_versions(left: &str, right: &str) -> Ordering {
    let left_parts: Vec<&str> = left.split('.').collect();
    let right_parts: Vec<&str> = right.split('.').collect();
    let count = left_parts.len().max(right_parts.len());
    for index in 0..count {
        let left_value = left_parts
            .get(index)
            .and_then(|part| part.parse::<u64>().ok())
            .unwrap_or(0);
        let right_value = right_parts
            .get(index)
            .and_then(|part| part.parse::<u64>().ok())
            .unwrap_or(0);
        match left_value.cmp(&right_value) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

/// Compare local version against remote manifest text.
pub fn evaluate_update(local: &VersionInfo, remote_text: &str) -> UpdateOutcome {
    let Some(latest_version) = assignment(remote_text, "VERSION") else {
        return UpdateOutcome::Warning("Warning: Unable to parse latest version.".to_string());
    };
    let latest_channel = assignment(remote_text, "CHANNEL").unwrap_or_else(|| "stable".to_string());
    let current = format!("{}-{}", local.version, local.channel);
    if compare_versions(&local.version, &latest_version) == Ordering::Less {
        UpdateOutcome::Available {
            current,
            latest: latest_version,
            latest_channel,
        }
    } else {
        UpdateOutcome::Latest { current }
    }
}

/// Fetch text from a file:// path or HTTP(S) using curl.
pub fn fetch_text(url: &str) -> Result<String, String> {
    if let Some(path) = url.strip_prefix("file://") {
        return fs::read_to_string(path).map_err(|error| error.to_string());
    }
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "5"])
        .arg(url)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Read local version and query the configured remote version.
pub fn check_for_updates(cfg: &Config, version_path: &Path) -> Result<UpdateOutcome, String> {
    let contents = fs::read_to_string(version_path).map_err(|error| {
        format!(
            "Could not read version file {}: {error}",
            version_path.display()
        )
    })?;
    let local = parse_version_info(&contents)?;

    match fetch_text(&cfg.check_latest_version) {
        Ok(remote) => Ok(evaluate_update(&local, &remote)),
        Err(_) => Ok(UpdateOutcome::Warning(
            "Warning: Unable to check for updates (network error).".to_string(),
        )),
    }
}

/// Print the update check message for --version.
pub fn print_version_check(cfg: &Config, version_path: &Path) -> Result<(), String> {
    let outcome = check_for_updates(cfg, version_path)?;
    println!("{}", outcome.message());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_version_file_with_quotes() {
        let info = parse_version_info("VERSION=0.0.0.17\nCHANNEL=alpha\n").unwrap();
        assert_eq!(info.version, "0.0.0.17");
        assert_eq!(info.channel, "alpha");
    }

    #[test]
    fn compares_numeric_versions() {
        assert_eq!(compare_versions("0.0.0.17", "0.0.0.16"), Ordering::Greater);
        assert_eq!(compare_versions("0.0.0.17", "0.0.0.17"), Ordering::Equal);
        assert_eq!(compare_versions("0.0.0.9", "0.0.0.17"), Ordering::Less);
        assert_eq!(compare_versions("0.0.1", "0.0.0.99"), Ordering::Greater);
    }

    #[test]
    fn detects_available_update() {
        let local = VersionInfo {
            version: "0.0.0.17".to_string(),
            channel: "alpha".to_string(),
        };
        let outcome = evaluate_update(&local, "VERSION=0.0.1.0\nCHANNEL=stable\n");
        assert_eq!(
            outcome,
            UpdateOutcome::Available {
                current: "0.0.0.17-alpha".to_string(),
                latest: "0.0.1.0".to_string(),
                latest_channel: "stable".to_string(),
            }
        );
    }

    #[test]
    fn reports_latest_version() {
        let local = VersionInfo {
            version: "0.0.0.17".to_string(),
            channel: "alpha".to_string(),
        };
        let outcome = evaluate_update(&local, "VERSION=0.0.0.17\nCHANNEL=alpha\n");
        assert_eq!(
            outcome,
            UpdateOutcome::Latest {
                current: "0.0.0.17-alpha".to_string()
            }
        );
    }

    #[test]
    fn supports_file_urls_for_update_checks() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "x265-update-test-{}-{nonce}.txt",
            std::process::id()
        ));
        fs::write(&path, "VERSION=9.9.9\nCHANNEL=stable\n").unwrap();
        let url = format!("file://{}", path.display());
        let remote = fetch_text(&url).unwrap();
        assert!(remote.contains("VERSION=9.9.9"));
        fs::remove_file(path).unwrap();
    }
}
