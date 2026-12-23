//! Diagnostic health payload for the status server (`/health`).

use crate::config::Config;
use crate::controls;
use crate::history::json_escape;
use crate::integrations;
use crate::stats;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn tool_version(tool: &str) -> Option<String> {
    let output = Command::new(tool).arg("-version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
    )
}

fn has_nvenc() -> bool {
    let Ok(output) = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout).contains("hevc_nvenc")
}

fn is_writable_path(path: &Path) -> bool {
    let mut current = path;
    loop {
        if current.exists() {
            return fs::metadata(current)
                .map(|metadata| metadata.permissions().mode() & 0o222 != 0)
                .unwrap_or(false);
        }
        match current.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => current = parent,
            _ => return false,
        }
    }
}

fn bool_json(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// Build the JSON document served by `/health`.
pub fn build_health_json(
    watch_dir: &Path,
    status_file: &Path,
    converter_log: &Path,
    cfg: Option<&Config>,
) -> String {
    let ffmpeg = tool_version("ffmpeg");
    let ffprobe = tool_version("ffprobe");
    let nvenc = has_nvenc();
    let watch_readable = fs::read_dir(watch_dir).is_ok();
    let backup_dir = cfg
        .map(|value| value.backup_dir.clone())
        .unwrap_or_else(|| watch_dir.join("backup"));
    let trash_dir = cfg
        .map(|value| value.trash_dir.clone())
        .unwrap_or_else(|| watch_dir.join(".trash"));
    let backup_writable = is_writable_path(&backup_dir);
    let trash_writable = is_writable_path(&trash_dir);
    let log_dir = converter_log.parent().unwrap_or_else(|| Path::new("."));
    let log_writable = is_writable_path(log_dir);
    let paused = cfg.map(controls::is_paused).unwrap_or(false);
    let disk = stats::disk_metrics(watch_dir);
    let disk_json = disk
        .as_ref()
        .map(|value| {
            format!(
                "{{\"total_bytes\":{},\"free_bytes\":{},\"used_percent\":{:.1}}}",
                value.total_bytes, value.free_bytes, value.used_percent
            )
        })
        .unwrap_or_else(|| "null".to_string());
    let services: Vec<String> = cfg
        .map(|config| {
            integrations::service_health(config)
                .into_iter()
                .map(|(name, health)| {
                    format!(
                        "\"{name}\":{{\"configured\":{},\"ok\":{},\"detail\":\"{}\"}}",
                        bool_json(health.configured),
                        bool_json(health.ok),
                        json_escape(&health.detail)
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let ffmpeg_ok = ffmpeg.is_some();
    let ffprobe_ok = ffprobe.is_some();
    let overall_ok = ffmpeg_ok && ffprobe_ok && watch_readable;
    let jellyfin_playing = cfg
        .and_then(integrations::jellyfin_playing)
        .map(|count| count.to_string())
        .unwrap_or_else(|| "null".to_string());
    format!(
        "{{\"ok\":{ok},\"ffmpeg\":{ffmpeg_ok},\"ffmpeg_version\":\"{ffmpeg_ver}\",\"ffprobe\":{ffprobe_ok},\"ffprobe_version\":\"{ffprobe_ver}\",\"nvenc\":{nvenc},\"watch_dir\":\"{watch}\",\"watch_readable\":{watch_read},\"backup_writable\":{backup_w},\"trash_writable\":{trash_w},\"log_writable\":{log_w},\"paused\":{paused},\"disk\":{disk},\"services\":{{{services}}},\"jellyfin_playing\":{jellyfin_playing},\"status_file\":\"{status}\"}}",
        ok = bool_json(overall_ok),
        ffmpeg_ok = bool_json(ffmpeg_ok),
        ffmpeg_ver = json_escape(ffmpeg.as_deref().unwrap_or("")),
        ffprobe_ok = bool_json(ffprobe_ok),
        ffprobe_ver = json_escape(ffprobe.as_deref().unwrap_or("")),
        nvenc = bool_json(nvenc),
        watch = json_escape(&watch_dir.to_string_lossy()),
        watch_read = bool_json(watch_readable),
        backup_w = bool_json(backup_writable),
        trash_w = bool_json(trash_writable),
        log_w = bool_json(log_writable),
        paused = bool_json(paused),
        disk = disk_json,
        services = services.join(","),
        status = json_escape(&status_file.to_string_lossy()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_json_contains_expected_sections() {
        let dir = std::env::temp_dir();
        let json = build_health_json(
            &dir,
            &dir.join("progress"),
            &dir.join("converter.log"),
            None,
        );
        assert!(json.contains("\"ffmpeg\":"));
        assert!(json.contains("\"ffprobe\":"));
        assert!(json.contains("\"nvenc\":"));
        assert!(json.contains("\"watch_readable\":true"));
        assert!(json.contains("\"services\":{}"));
    }
}
