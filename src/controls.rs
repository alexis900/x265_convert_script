//! Runtime controls: pause/resume queue, stop current conversions and web settings.

use crate::config::Config;
use crate::signals;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Path of the pause flag file.
pub fn pause_path(cfg: &Config) -> PathBuf {
    cfg.control_dir.join("pause")
}

/// Return true while the queue is paused.
pub fn is_paused(cfg: &Config) -> bool {
    pause_path(cfg).is_file()
}

/// Pause or resume processing by creating/removing the pause flag.
pub fn set_paused(cfg: &Config, paused: bool) -> Result<(), String> {
    if paused {
        fs::create_dir_all(&cfg.control_dir).map_err(|error| {
            format!(
                "Could not create control directory {}: {error}",
                cfg.control_dir.display()
            )
        })?;
        fs::write(pause_path(cfg), b"paused\n")
            .map_err(|error| format!("Could not create pause flag: {error}"))
    } else {
        match fs::remove_file(pause_path(cfg)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("Could not remove pause flag: {error}")),
        }
    }
}

/// Block while paused, waking up periodically to check signals or resume.
pub fn wait_if_paused(cfg: &Config) {
    let mut logged = false;
    while is_paused(cfg) {
        if signals::triggered().is_some() {
            return;
        }
        if !logged {
            crate::logging::info("Queue paused; waiting for resume...");
            logged = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn proc_comm(pid: &str) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|value| value.trim().to_string())
}

/// Send SIGTERM to all running `convert_x265` processes.
pub fn stop_converters() -> usize {
    let Ok(entries) = fs::read_dir("/proc") else {
        return 0;
    };
    let mut stopped = 0;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if proc_comm(&pid).as_deref() == Some("convert_x265")
            && signals::send_signal(pid.parse::<u32>().unwrap_or(0), 15)
        {
            stopped += 1;
        }
    }
    stopped
}

/// Extract the value following a flag in a quality args list.
pub fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let index = args.iter().position(|item| item == flag)?;
    args.get(index + 1).map(String::as_str)
}

/// Current configurable values exposed to the web controls.
pub fn settings_json(cfg: &Config) -> String {
    let nvenc_preset = flag_value(&cfg.quality_args, "-preset").unwrap_or("p4");
    let nvenc_cq = flag_value(&cfg.quality_args, "-cq").unwrap_or("23");
    format!(
        "{{\"preset\":\"{}\",\"crf\":\"{}\",\"nvenc_preset\":\"{}\",\"nvenc_cq\":\"{}\",\"paused\":{}}}",
        crate::history::json_escape(&cfg.preset),
        crate::history::json_escape(&cfg.crf),
        crate::history::json_escape(nvenc_preset),
        crate::history::json_escape(nvenc_cq),
        is_paused(cfg)
    )
}

fn validate_preset(value: &str) -> Result<&str, String> {
    const PRESETS: &[&str] = &[
        "auto",
        "ultrafast",
        "superfast",
        "veryfast",
        "faster",
        "fast",
        "medium",
        "slow",
        "slower",
        "veryslow",
    ];
    if PRESETS.contains(&value) {
        Ok(value)
    } else {
        Err(format!("Invalid x265 preset: {value}"))
    }
}

fn validate_nvenc_preset(value: &str) -> Result<&str, String> {
    if matches!(value, "p1" | "p2" | "p3" | "p4" | "p5" | "p6" | "p7") {
        Ok(value)
    } else {
        Err(format!("Invalid NVENC preset: {value} (use p1-p7)"))
    }
}

fn validate_quality_value(label: &str, value: &str) -> Result<u8, String> {
    let parsed = value
        .parse::<u8>()
        .map_err(|_| format!("Invalid {label}: {value}"))?;
    if parsed > 51 {
        return Err(format!("{label} must be between 0 and 51"));
    }
    Ok(parsed)
}

fn set_config_value(lines: &mut Vec<String>, key: &str, value: &str) {
    let prefix = format!("{key}=");
    let new_line = format!("{key}=\"{value}\"");
    let mut replaced = false;
    let mut output = Vec::with_capacity(lines.len() + 1);
    for line in lines.drain(..) {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') && trimmed.starts_with(&prefix) {
            if !replaced {
                output.push(new_line.clone());
                replaced = true;
            }
        } else {
            output.push(line);
        }
    }
    if !replaced {
        output.push(new_line);
    }
    *lines = output;
}

/// Update PRESET, CRF and NVENC QUALITY_ARGS in the local overrides file.
pub fn update_settings(
    share_path: &Path,
    preset: &str,
    crf: &str,
    nvenc_preset: &str,
    nvenc_cq: &str,
) -> Result<(), String> {
    let preset = validate_preset(preset.trim())?;
    let crf_number = validate_quality_value("CRF", crf.trim())?;
    let nvenc_preset = validate_nvenc_preset(nvenc_preset.trim())?;
    let cq_number = validate_quality_value("NVENC CQ", nvenc_cq.trim())?;
    let config_dir = share_path.join("config");
    fs::create_dir_all(&config_dir)
        .map_err(|error| format!("Could not create config directory: {error}"))?;
    let local = config_dir.join("local.conf");
    let mut lines: Vec<String> = fs::read_to_string(&local)
        .unwrap_or_default()
        .lines()
        .map(ToString::to_string)
        .collect();
    set_config_value(&mut lines, "PRESET", preset);
    set_config_value(&mut lines, "CRF", &crf_number.to_string());
    let quality = format!("-preset {nvenc_preset} -tune hq -rc vbr -cq {cq_number} -b:v 0");
    set_config_value(&mut lines, "QUALITY_ARGS", &quality);
    fs::write(&local, format!("{}\n", lines.join("\n")))
        .map_err(|error| format!("Could not write {}: {error}", local.display()))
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
        let path = std::env::temp_dir().join(format!(
            "x265-controls-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn pause_flag_roundtrip_and_flag_value() {
        let dir = temp_dir("pause");
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.control_dir = dir.clone();
        assert!(!is_paused(&cfg));
        set_paused(&cfg, true).unwrap();
        assert!(is_paused(&cfg));
        set_paused(&cfg, false).unwrap();
        assert!(!is_paused(&cfg));
        let args = vec![
            "-preset".to_string(),
            "p5".to_string(),
            "-cq".to_string(),
            "21".to_string(),
        ];
        assert_eq!(flag_value(&args, "-preset"), Some("p5"));
        assert_eq!(flag_value(&args, "-cq"), Some("21"));
        assert_eq!(flag_value(&args, "-b:v"), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn updates_web_settings_preserving_other_keys() {
        let root = temp_dir("settings");
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(
            root.join("config/local.conf"),
            "SONARR_API_KEY=\"secret\"\nPRESET=\"medium\"\n",
        )
        .unwrap();
        update_settings(&root, "slow", "21", "p5", "20").unwrap();
        let text = fs::read_to_string(root.join("config/local.conf")).unwrap();
        assert!(text.contains("SONARR_API_KEY=\"secret\""));
        assert!(text.contains("PRESET=\"slow\""));
        assert!(text.contains("CRF=\"21\""));
        assert!(text.contains("QUALITY_ARGS=\"-preset p5 -tune hq -rc vbr -cq 20 -b:v 0\""));
        assert!(update_settings(&root, "bogus", "21", "p5", "20").is_err());
        assert!(update_settings(&root, "slow", "99", "p5", "20").is_err());
        assert!(update_settings(&root, "slow", "21", "p9", "20").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exposes_current_settings_json() {
        let cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let json = settings_json(&cfg);
        assert!(json.contains("\"preset\""));
        assert!(json.contains("\"nvenc_preset\""));
    }
}
