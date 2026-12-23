//! Web-editable configuration options stored in config/local.conf.

use crate::config::Config;
use crate::controls::{flag_value, is_paused};
use crate::json::Json;
use std::fs;
use std::path::Path;

fn json_field(payload: &Json, key: &str) -> Option<String> {
    match payload.get(key)? {
        Json::String(value) => Some(value.clone()),
        Json::Bool(value) => Some(value.to_string()),
        Json::Number(value) => Some(value.clone()),
        _ => None,
    }
}

fn json_escape(value: &str) -> String {
    crate::history::json_escape(value)
}

fn parse_bool_field(label: &str, value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(format!("Invalid boolean for {label}: {value}")),
    }
}

fn parse_number_field(label: &str, value: &str, min: u64, max: u64) -> Result<u64, String> {
    let parsed = value
        .trim()
        .parse::<u64>()
        .map_err(|_| format!("Invalid {label}: {value}"))?;
    if parsed < min || parsed > max {
        return Err(format!("{label} must be between {min} and {max}"));
    }
    Ok(parsed)
}

fn validate_languages(value: &str) -> Result<String, String> {
    let mut langs = Vec::new();
    for part in value.split(|c: char| c == ',' || c.is_whitespace()) {
        let lang = part.trim().to_ascii_lowercase();
        if lang.is_empty() {
            continue;
        }
        if lang.len() < 2 || lang.len() > 8 || !lang.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(format!("Invalid subtitle language: {part}"));
        }
        langs.push(lang);
    }
    Ok(langs.join(","))
}

fn validate_audio_bitrate(value: &str) -> Result<String, String> {
    let text = value.trim().to_ascii_lowercase();
    if text.is_empty() {
        return Ok(String::new());
    }
    let (number, suffix) = match text.strip_suffix('k') {
        Some(number) => (number, true),
        None => (text.as_str(), false),
    };
    let parsed = number
        .parse::<u64>()
        .map_err(|_| format!("Invalid audio bitrate: {value}"))?;
    if suffix {
        if !(16..=1024).contains(&parsed) {
            return Err("Audio bitrate must be between 16k and 1024k".to_string());
        }
        Ok(format!("{parsed}k"))
    } else {
        if !(16000..=1024000).contains(&parsed) {
            return Err("Audio bitrate must be between 16000 and 1024000 bps".to_string());
        }
        Ok(parsed.to_string())
    }
}

fn validate_extra_opts(value: &str) -> Result<String, String> {
    let text = value.trim();
    if text.len() > 500 || text.chars().any(|c| c.is_control()) {
        return Err("Invalid EXTRA_OPTS value".to_string());
    }
    Ok(text.to_string())
}

/// Current configurable values exposed to the web controls.
pub fn settings_json(cfg: &Config) -> String {
    let nvenc_preset = flag_value(&cfg.quality_args, "-preset").unwrap_or("p4");
    let nvenc_cq = flag_value(&cfg.quality_args, "-cq").unwrap_or("23");
    let include_langs = cfg.subtitle_include_langs.join(",");
    let exclude_langs = cfg.subtitle_exclude_langs.join(",");
    let extensions = cfg
        .include_extensions
        .as_ref()
        .map(|values| values.join(","))
        .unwrap_or_default();
    let max_age = cfg.values.get("MAX_FILE_AGE").cloned().unwrap_or_default();
    format!(
        concat!(
            "{{\"preset\":\"{}\",\"crf\":\"{}\",\"nvenc_preset\":\"{}\",\"nvenc_cq\":\"{}\",",
            "\"audio_codec\":\"{}\",\"audio_bitrate\":\"{}\",\"audio_order\":\"{}\",\"audio_exclude_latin\":{},",
            "\"pix_fmt\":\"{}\",\"tune\":\"{}\",",
            "\"extra_opts\":\"{}\",\"parallel\":{},\"sleep_time\":{},\"max_cpu_percent\":{},",
            "\"min_free_space_mb\":{},\"min_file_size_mb\":{},\"max_file_size_mb\":{},\"max_file_age\":\"{}\",",
            "\"subtitle_include_langs\":\"{}\",\"subtitle_exclude_langs\":\"{}\",\"include_extensions\":\"{}\",",
            "\"auto_cleanup_orphans\":{},\"cleanup_old_days\":{},\"trash_retention_days\":{},",
            "\"watch_stable_seconds\":{},\"notify_on_completion\":{},\"auto_update_check\":{},",
            "\"upload_max_mb\":{},\"ffmpeg_log_level\":\"{}\",\"script_log_level\":\"{}\",\"paused\":{}}}"
        ),
        json_escape(&cfg.preset),
        json_escape(&cfg.crf),
        json_escape(nvenc_preset),
        json_escape(nvenc_cq),
        json_escape(&cfg.audio_codec),
        json_escape(&cfg.audio_bitrate),
        json_escape(&cfg.audio_order.join(",")),
        cfg.audio_exclude_latin,
        json_escape(&cfg.pix_fmt),
        json_escape(&cfg.tune),
        json_escape(&cfg.extra_opts),
        cfg.parallel,
        cfg.sleep_time,
        cfg.max_cpu_percent,
        cfg.min_free_space_mb,
        cfg.min_file_size_bytes / (1024 * 1024),
        cfg.max_file_size_bytes.unwrap_or(0) / (1024 * 1024),
        json_escape(&max_age),
        json_escape(&include_langs),
        json_escape(&exclude_langs),
        json_escape(&extensions),
        cfg.auto_cleanup_orphans,
        cfg.cleanup_old_days,
        cfg.trash_retention_days,
        cfg.watch_stable_seconds,
        cfg.notify_on_completion,
        cfg.auto_update_check,
        cfg.upload_max_mb,
        json_escape(&cfg.ffmpeg_log_level),
        json_escape(cfg.log_level.as_str()),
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
    if value == "auto" && label == "CRF" {
        return Ok(0);
    }
    let parsed = value
        .parse::<u8>()
        .map_err(|_| format!("Invalid {label}: {value}"))?;
    if parsed > 51 {
        return Err(format!("{label} must be between 0 and 51"));
    }
    Ok(parsed)
}

fn validate_choice(label: &str, value: &str, choices: &[&str]) -> Result<String, String> {
    if choices.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!("Invalid {label}: {value}"))
    }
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

/// Validate and write the expanded web settings into config/local.conf.
pub fn update_settings(share_path: &Path, cfg: &Config, payload: &Json) -> Result<(), String> {
    let preset_raw = json_field(payload, "preset").unwrap_or_else(|| cfg.preset.clone());
    let preset = validate_preset(preset_raw.trim())?;
    let crf_raw = json_field(payload, "crf").unwrap_or_else(|| cfg.crf.clone());
    let crf = validate_quality_value("CRF", crf_raw.trim())?;
    let nvenc_preset_raw = json_field(payload, "nvenc_preset").unwrap_or_else(|| {
        flag_value(&cfg.quality_args, "-preset")
            .unwrap_or("p4")
            .to_string()
    });
    let nvenc_preset = validate_nvenc_preset(nvenc_preset_raw.trim())?;
    let nvenc_cq_raw = json_field(payload, "nvenc_cq").unwrap_or_else(|| {
        flag_value(&cfg.quality_args, "-cq")
            .unwrap_or("23")
            .to_string()
    });
    let cq_number = validate_quality_value("NVENC CQ", nvenc_cq_raw.trim())?;
    let crf_text = if crf_raw.trim() == "auto" {
        "auto".to_string()
    } else {
        crf.to_string()
    };

    let audio_codec_raw =
        json_field(payload, "audio_codec").unwrap_or_else(|| cfg.audio_codec.clone());
    let audio_codec = validate_choice(
        "AUDIO_CODEC",
        audio_codec_raw.trim(),
        &[
            "copy", "aac", "ac3", "eac3", "opus", "libopus", "mp3", "flac",
        ],
    )?;
    let audio_bitrate = validate_audio_bitrate(
        &json_field(payload, "audio_bitrate").unwrap_or_else(|| cfg.audio_bitrate.clone()),
    )?;
    let audio_order = validate_languages(
        &json_field(payload, "audio_order").unwrap_or_else(|| cfg.audio_order.join(",")),
    )?;
    let audio_exclude_latin = parse_bool_field(
        "AUDIO_EXCLUDE_LATIN",
        &json_field(payload, "audio_exclude_latin")
            .unwrap_or_else(|| cfg.audio_exclude_latin.to_string()),
    )?;
    let pix_fmt_raw = json_field(payload, "pix_fmt").unwrap_or_else(|| cfg.pix_fmt.clone());
    let pix_fmt = validate_choice(
        "PIX_FMT",
        pix_fmt_raw.trim(),
        &[
            "",
            "yuv420p",
            "yuv420p10le",
            "yuv422p10le",
            "yuv444p",
            "yuv444p10le",
            "p010le",
        ],
    )?;
    let tune_raw = json_field(payload, "tune").unwrap_or_else(|| cfg.tune.clone());
    let tune = validate_choice(
        "TUNE",
        tune_raw.trim(),
        &["", "hq", "fastdecode", "zerolatency", "grain", "animation"],
    )?;
    let extra_opts = validate_extra_opts(
        &json_field(payload, "extra_opts").unwrap_or_else(|| cfg.extra_opts.clone()),
    )?;

    let parallel = parse_number_field(
        "PARALLEL",
        &json_field(payload, "parallel").unwrap_or_else(|| cfg.parallel.to_string()),
        1,
        8,
    )?;
    let sleep_time = parse_number_field(
        "SLEEP_TIME",
        &json_field(payload, "sleep_time").unwrap_or_else(|| cfg.sleep_time.to_string()),
        1,
        3600,
    )?;
    let max_cpu_percent = parse_number_field(
        "MAX_CPU_PERCENT",
        &json_field(payload, "max_cpu_percent").unwrap_or_else(|| cfg.max_cpu_percent.to_string()),
        0,
        100,
    )?;
    let min_free_space_mb = parse_number_field(
        "MIN_FREE_SPACE_MB",
        &json_field(payload, "min_free_space_mb")
            .unwrap_or_else(|| cfg.min_free_space_mb.to_string()),
        0,
        1_048_576,
    )?;
    let min_file_size_mb = parse_number_field(
        "MIN_FILE_SIZE_MB",
        &json_field(payload, "min_file_size_mb")
            .unwrap_or_else(|| (cfg.min_file_size_bytes / (1024 * 1024)).to_string()),
        0,
        1_048_576,
    )?;
    let max_file_size_mb = parse_number_field(
        "MAX_FILE_SIZE_MB",
        &json_field(payload, "max_file_size_mb")
            .unwrap_or_else(|| (cfg.max_file_size_bytes.unwrap_or(0) / (1024 * 1024)).to_string()),
        0,
        1_048_576,
    )?;
    if min_file_size_mb > 0 && max_file_size_mb > 0 && min_file_size_mb > max_file_size_mb {
        return Err("MIN_FILE_SIZE_MB cannot exceed MAX_FILE_SIZE_MB".to_string());
    }
    let max_file_age = json_field(payload, "max_file_age")
        .unwrap_or_else(|| cfg.values.get("MAX_FILE_AGE").cloned().unwrap_or_default());
    let max_file_age = max_file_age.trim().to_string();
    if !max_file_age.is_empty() {
        crate::filters::parse_age_seconds(&max_file_age)?;
    }
    let include_langs = validate_languages(
        &json_field(payload, "subtitle_include_langs")
            .unwrap_or_else(|| cfg.subtitle_include_langs.join(",")),
    )?;
    let exclude_langs = validate_languages(
        &json_field(payload, "subtitle_exclude_langs")
            .unwrap_or_else(|| cfg.subtitle_exclude_langs.join(",")),
    )?;
    let extensions_raw = json_field(payload, "include_extensions").unwrap_or_else(|| {
        cfg.include_extensions
            .as_ref()
            .map(|values| values.join(","))
            .unwrap_or_default()
    });
    let extensions = if extensions_raw.trim().is_empty() {
        String::new()
    } else {
        crate::filters::parse_extensions(&extensions_raw)?.join(",")
    };
    let auto_cleanup = parse_bool_field(
        "AUTO_CLEANUP_ORPHANS",
        &json_field(payload, "auto_cleanup_orphans")
            .unwrap_or_else(|| cfg.auto_cleanup_orphans.to_string()),
    )?;
    let cleanup_old_days = parse_number_field(
        "CLEANUP_OLD_DAYS",
        &json_field(payload, "cleanup_old_days")
            .unwrap_or_else(|| cfg.cleanup_old_days.to_string()),
        1,
        3650,
    )?;
    let trash_retention_days = parse_number_field(
        "TRASH_RETENTION_DAYS",
        &json_field(payload, "trash_retention_days")
            .unwrap_or_else(|| cfg.trash_retention_days.to_string()),
        1,
        3650,
    )?;
    let watch_stable_seconds = parse_number_field(
        "WATCH_STABLE_SECONDS",
        &json_field(payload, "watch_stable_seconds")
            .unwrap_or_else(|| cfg.watch_stable_seconds.to_string()),
        0,
        3600,
    )?;
    let notify_on_completion = parse_bool_field(
        "NOTIFY_ON_COMPLETION",
        &json_field(payload, "notify_on_completion")
            .unwrap_or_else(|| cfg.notify_on_completion.to_string()),
    )?;
    let auto_update_check = parse_bool_field(
        "AUTO_UPDATE_CHECK",
        &json_field(payload, "auto_update_check")
            .unwrap_or_else(|| cfg.auto_update_check.to_string()),
    )?;
    let upload_max_mb = parse_number_field(
        "UPLOAD_MAX_MB",
        &json_field(payload, "upload_max_mb").unwrap_or_else(|| cfg.upload_max_mb.to_string()),
        1,
        102_400,
    )?;
    let ffmpeg_log_level_raw =
        json_field(payload, "ffmpeg_log_level").unwrap_or_else(|| cfg.ffmpeg_log_level.clone());
    let ffmpeg_log_level = validate_choice(
        "FFMPEG_LOG_LEVEL",
        ffmpeg_log_level_raw.trim(),
        &[
            "quiet", "panic", "fatal", "error", "warning", "info", "verbose", "debug", "trace",
        ],
    )?;
    let script_log_raw = json_field(payload, "script_log_level")
        .unwrap_or_else(|| cfg.log_level.as_str().to_string());
    let script_log_level = validate_choice(
        "SCRIPT_LOG_LEVEL",
        &script_log_raw.trim().to_ascii_uppercase(),
        &["DEBUG", "INFO", "WARNING", "ERROR"],
    )?;

    let quality = format!("-preset {nvenc_preset} -tune hq -rc vbr -cq {cq_number} -b:v 0");
    let updates: Vec<(&str, String)> = vec![
        ("PRESET", preset.to_string()),
        ("CRF", crf_text),
        ("QUALITY_ARGS", quality),
        ("AUDIO_CODEC", audio_codec),
        ("AUDIO_BITRATE", audio_bitrate),
        ("AUDIO_ORDER", audio_order),
        ("AUDIO_EXCLUDE_LATIN", audio_exclude_latin.to_string()),
        ("PIX_FMT", pix_fmt),
        ("TUNE", tune),
        ("EXTRA_OPTS", extra_opts),
        ("PARALLEL", parallel.to_string()),
        ("SLEEP_TIME", sleep_time.to_string()),
        ("MAX_CPU_PERCENT", max_cpu_percent.to_string()),
        ("MIN_FREE_SPACE_MB", min_free_space_mb.to_string()),
        ("MIN_FILE_SIZE_MB", min_file_size_mb.to_string()),
        ("MAX_FILE_SIZE_MB", max_file_size_mb.to_string()),
        ("MAX_FILE_AGE", max_file_age),
        ("SUBTITLE_INCLUDE_LANGS", include_langs),
        ("SUBTITLE_EXCLUDE_LANGS", exclude_langs),
        ("INCLUDE_EXTENSIONS", extensions),
        ("AUTO_CLEANUP_ORPHANS", auto_cleanup.to_string()),
        ("CLEANUP_OLD_DAYS", cleanup_old_days.to_string()),
        ("TRASH_RETENTION_DAYS", trash_retention_days.to_string()),
        ("WATCH_STABLE_SECONDS", watch_stable_seconds.to_string()),
        ("NOTIFY_ON_COMPLETION", notify_on_completion.to_string()),
        ("AUTO_UPDATE_CHECK", auto_update_check.to_string()),
        ("UPLOAD_MAX_MB", upload_max_mb.to_string()),
        ("FFMPEG_LOG_LEVEL", ffmpeg_log_level),
        ("SCRIPT_LOG_LEVEL", script_log_level),
    ];
    let config_dir = share_path.join("config");
    fs::create_dir_all(&config_dir)
        .map_err(|error| format!("Could not create config directory: {error}"))?;
    let local = config_dir.join("local.conf");
    let mut lines: Vec<String> = fs::read_to_string(&local)
        .unwrap_or_default()
        .lines()
        .map(ToString::to_string)
        .collect();
    for (key, value) in &updates {
        set_config_value(&mut lines, key, value);
    }
    fs::write(&local, format!("{}\n", lines.join("\n")))
        .map_err(|error| format!("Could not write {}: {error}", local.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "x265-settings-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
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
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let payload = crate::json::parse(
            r#"{"preset":"slow","crf":"21","nvenc_preset":"p5","nvenc_cq":"20",
            "audio_codec":"aac","audio_bitrate":"192k","audio_order":"spa, eng",
            "audio_exclude_latin":"false","pix_fmt":"yuv420p10le","tune":"grain",
            "extra_opts":"-movflags +faststart","parallel":"4","sleep_time":"15",
            "max_cpu_percent":"80","min_free_space_mb":"512","min_file_size_mb":"50",
            "max_file_size_mb":"1000","max_file_age":"30d","subtitle_include_langs":"spa, eng",
            "subtitle_exclude_langs":"fre","include_extensions":".MKV, mp4",
            "auto_cleanup_orphans":"false","cleanup_old_days":"14","trash_retention_days":"30",
            "watch_stable_seconds":"5","notify_on_completion":"false","auto_update_check":"true",
            "upload_max_mb":"4096","ffmpeg_log_level":"warning","script_log_level":"info"}"#,
        )
        .unwrap();
        update_settings(&root, &cfg, &payload).unwrap();
        let text = fs::read_to_string(root.join("config/local.conf")).unwrap();
        assert!(text.contains("SONARR_API_KEY=\"secret\""));
        assert!(text.contains("PRESET=\"slow\""));
        assert!(text.contains("CRF=\"21\""));
        assert!(text.contains("QUALITY_ARGS=\"-preset p5 -tune hq -rc vbr -cq 20 -b:v 0\""));
        assert!(text.contains("AUDIO_CODEC=\"aac\""));
        assert!(text.contains("AUDIO_BITRATE=\"192k\""));
        assert!(text.contains("AUDIO_ORDER=\"spa,eng\""));
        assert!(text.contains("AUDIO_EXCLUDE_LATIN=\"false\""));
        assert!(text.contains("PIX_FMT=\"yuv420p10le\""));
        assert!(text.contains("EXTRA_OPTS=\"-movflags +faststart\""));
        assert!(text.contains("PARALLEL=\"4\""));
        assert!(text.contains("SUBTITLE_INCLUDE_LANGS=\"spa,eng\""));
        assert!(text.contains("INCLUDE_EXTENSIONS=\"mkv,mp4\""));
        assert!(text.contains("AUTO_CLEANUP_ORPHANS=\"false\""));
        assert!(text.contains("SCRIPT_LOG_LEVEL=\"INFO\""));
        assert!(text.contains("MAX_FILE_AGE=\"30d\""));
        let bad = crate::json::parse(r#"{"preset":"bogus"}"#).unwrap();
        assert!(update_settings(&root, &cfg, &bad).is_err());
        let bad = crate::json::parse(r#"{"crf":"99"}"#).unwrap();
        assert!(update_settings(&root, &cfg, &bad).is_err());
        let bad = crate::json::parse(r#"{"nvenc_preset":"p9"}"#).unwrap();
        assert!(update_settings(&root, &cfg, &bad).is_err());
        let bad =
            crate::json::parse(r#"{"min_file_size_mb":"20","max_file_size_mb":"10"}"#).unwrap();
        assert!(update_settings(&root, &cfg, &bad).is_err());
        fs::remove_dir_all(root).unwrap();
        cfg.crf = "22".to_string();
    }

    #[test]
    fn exposes_current_settings_json() {
        let cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let json = settings_json(&cfg);
        assert!(json.contains("\"preset\""));
        assert!(json.contains("\"nvenc_preset\""));
    }
}
