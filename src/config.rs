//! Runtime configuration loaded from preferences.conf, profiles and plugins.

use crate::filters;
use crate::logging::LogLevel;
use crate::paths;
use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
/// Resolved runtime configuration including paths, codecs, filters and features.
pub struct Config {
    pub share_path: PathBuf,
    pub src_path: PathBuf,
    pub actual_dir: PathBuf,
    pub input_file: Option<PathBuf>,
    pub log_file: PathBuf,
    pub ffmpeg_log_file: PathBuf,
    pub remaining_log: PathBuf,
    pub output_extension: String,
    pub debug: bool,
    pub check_latest_version: String,
    pub preset: String,
    pub crf: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub subtitle_codec: String,
    pub ffmpeg_log_level: String,
    pub backup_dir: PathBuf,
    pub backup_dir_is_default: bool,
    pub log_level: LogLevel,
    pub sleep_time: u64,
    pub parallel: usize,
    pub worker_slot: usize,
    pub audio_bitrate: String,
    pub audio_order: Vec<String>,
    pub audio_exclude_latin: bool,
    pub pix_fmt: String,
    pub tune: String,
    pub extra_opts: String,
    pub quality_args: Vec<String>,
    pub plugins: Vec<String>,
    pub output_dir: Option<PathBuf>,
    pub subtitle_include_langs: Vec<String>,
    pub subtitle_exclude_langs: Vec<String>,
    pub min_file_size_bytes: u64,
    pub max_file_size_bytes: Option<u64>,
    pub max_age_seconds: Option<u64>,
    pub include_extensions: Option<Vec<String>>,
    pub max_cpu_percent: u8,
    pub min_free_space_mb: u64,
    pub notify_url: String,
    pub telegram_bot_token: String,
    pub telegram_chat_id: String,
    pub notify_on_completion: bool,
    pub auto_update_check: bool,
    pub auto_cleanup_orphans: bool,
    pub cleanup_old_days: u64,
    pub trash_dir: PathBuf,
    pub trash_dir_is_default: bool,
    pub trash_retention_days: u64,
    pub control_dir: PathBuf,
    pub upload_dir: PathBuf,
    pub upload_token: String,
    pub upload_max_mb: u64,
    pub watch_stable_seconds: u64,
    pub watch_mode: bool,
    pub sonarr_url: String,
    pub sonarr_api_key: String,
    pub radarr_url: String,
    pub radarr_api_key: String,
    pub jellyfin_url: String,
    pub jellyfin_api_key: String,
    pub qbittorrent_url: String,
    pub update_url: String,
    pub update_sha256: String,
    pub values: BTreeMap<String, String>,
}

impl Config {
    pub fn load(share_path: &Path) -> Result<Self, String> {
        let prefs_path = paths::preferences_path(share_path);
        if !prefs_path.is_file() {
            return Err(format!(
                "preferences.conf not found in {}. Exiting...",
                prefs_path.display()
            ));
        }

        let mut values = parse_values_file(&prefs_path, &BTreeMap::new())?;
        let local_path = share_path.join("config/local.conf");
        if local_path.is_file() {
            values = parse_values_file(&local_path, &values)?;
        }
        let mut config = Self {
            share_path: share_path.to_path_buf(),
            src_path: share_path.join("src"),
            actual_dir: PathBuf::new(),
            input_file: None,
            log_file: PathBuf::new(),
            ffmpeg_log_file: PathBuf::new(),
            remaining_log: PathBuf::new(),
            output_extension: "mkv".to_string(),
            debug: false,
            check_latest_version:
                "https://raw.githubusercontent.com/alexis900/x265_convert_script/main/src/version"
                    .to_string(),
            preset: "medium".to_string(),
            crf: "22".to_string(),
            video_codec: "libx265".to_string(),
            audio_codec: "copy".to_string(),
            subtitle_codec: "srt".to_string(),
            ffmpeg_log_level: "error".to_string(),
            backup_dir: PathBuf::new(),
            backup_dir_is_default: true,
            log_level: LogLevel::Debug,
            sleep_time: 10,
            parallel: 1,
            worker_slot: 0,
            audio_bitrate: String::new(),
            audio_order: Vec::new(),
            audio_exclude_latin: true,
            pix_fmt: String::new(),
            tune: String::new(),
            extra_opts: String::new(),
            quality_args: Vec::new(),
            plugins: Vec::new(),
            output_dir: None,
            subtitle_include_langs: Vec::new(),
            subtitle_exclude_langs: Vec::new(),
            min_file_size_bytes: 0,
            max_file_size_bytes: None,
            max_age_seconds: None,
            include_extensions: None,
            max_cpu_percent: 0,
            min_free_space_mb: 256,
            notify_url: String::new(),
            telegram_bot_token: String::new(),
            telegram_chat_id: String::new(),
            notify_on_completion: true,
            auto_update_check: false,
            auto_cleanup_orphans: true,
            cleanup_old_days: 7,
            trash_dir: PathBuf::new(),
            trash_dir_is_default: true,
            trash_retention_days: 7,
            control_dir: PathBuf::new(),
            upload_dir: PathBuf::new(),
            upload_token: String::new(),
            upload_max_mb: 8192,
            watch_stable_seconds: 0,
            watch_mode: false,
            sonarr_url: String::new(),
            sonarr_api_key: String::new(),
            radarr_url: String::new(),
            radarr_api_key: String::new(),
            jellyfin_url: String::new(),
            jellyfin_api_key: String::new(),
            qbittorrent_url: String::new(),
            update_url: String::new(),
            update_sha256: String::new(),
            values,
        };
        config.rebuild();
        Ok(config)
    }

    pub fn apply_profile(&mut self, name: &str) -> Result<(), String> {
        let profile_file = paths::profiles_dir(&self.share_path).join(format!("{name}.conf"));
        if !profile_file.is_file() {
            return Err(format!(
                "Profile file not found: {}",
                profile_file.display()
            ));
        }
        let values = parse_values_file(&profile_file, &self.values)?;
        self.values = values;
        self.rebuild();
        Ok(())
    }

    fn rebuild(&mut self) {
        let map = &self.values;
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());

        self.actual_dir = PathBuf::from(map.get("ACTUAL_DIR").cloned().unwrap_or_default());
        self.log_file = PathBuf::from(
            map.get("LOG_FILE")
                .cloned()
                .unwrap_or_else(|| format!("{home}/.log/x265_convert_script.log")),
        );
        self.ffmpeg_log_file = PathBuf::from(
            map.get("FFMPEG_LOG_FILE")
                .cloned()
                .unwrap_or_else(|| format!("{home}/.log/ffmpeg.log")),
        );
        self.remaining_log = PathBuf::from(
            map.get("REMAINING_LOG")
                .cloned()
                .unwrap_or_else(|| format!("{home}/.log/remaining.log")),
        );
        self.output_extension = map
            .get("OUTPUT_EXTENSION")
            .cloned()
            .unwrap_or_else(|| "mkv".to_string());
        self.debug = map.get("DEBUG").map(|v| v == "true").unwrap_or(false);
        if let Some(value) = map.get("CHECK_LATESTS_VERSION") {
            self.check_latest_version = value.clone();
        }
        self.preset = map
            .get("PRESET")
            .cloned()
            .unwrap_or_else(|| "medium".to_string());
        self.crf = map.get("CRF").cloned().unwrap_or_else(|| "22".to_string());
        self.video_codec = map
            .get("VIDEO_CODEC")
            .cloned()
            .unwrap_or_else(|| "libx265".to_string());
        self.audio_codec = map
            .get("AUDIO_CODEC")
            .cloned()
            .unwrap_or_else(|| "copy".to_string());
        self.subtitle_codec = map
            .get("SUBTITLE_CODEC")
            .cloned()
            .unwrap_or_else(|| "srt".to_string());
        self.ffmpeg_log_level = map
            .get("FFMPEG_LOG_LEVEL")
            .cloned()
            .unwrap_or_else(|| "error".to_string());
        self.log_level = map
            .get("SCRIPT_LOG_LEVEL")
            .or_else(|| map.get("LOG_LEVEL"))
            .and_then(|v| LogLevel::parse(v))
            .unwrap_or(LogLevel::Debug);
        self.sleep_time = map
            .get("SLEEP_TIME")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(10);
        let parallel_enabled = map
            .get("ENABLE_PARALLEL_PROCESSING")
            .map(|value| {
                !matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "false" | "0" | "no" | "off"
                )
            })
            .unwrap_or(true);
        let parallel_value = map
            .get("PARALLEL")
            .or_else(|| map.get("MAX_PARALLEL_JOBS"))
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, 8);
        self.parallel = if parallel_enabled { parallel_value } else { 1 };
        self.audio_bitrate = map.get("AUDIO_BITRATE").cloned().unwrap_or_default();
        self.audio_order = parse_languages(map.get("AUDIO_ORDER"));
        self.audio_exclude_latin = map
            .get("AUDIO_EXCLUDE_LATIN")
            .map(|value| parse_flag(value, true))
            .unwrap_or(true);
        self.pix_fmt = map.get("PIX_FMT").cloned().unwrap_or_default();
        self.tune = map.get("TUNE").cloned().unwrap_or_default();
        self.extra_opts = map.get("EXTRA_OPTS").cloned().unwrap_or_default();
        self.quality_args = map
            .get("QUALITY_ARGS")
            .map(|value| value.split_whitespace().map(ToString::to_string).collect())
            .unwrap_or_default();
        self.plugins = map
            .get("PLUGINS")
            .map(|value| {
                value
                    .split(|character: char| character == ',' || character.is_whitespace())
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();

        self.output_dir = map
            .get("OUTPUT_DIR")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        self.subtitle_include_langs = parse_languages(map.get("SUBTITLE_INCLUDE_LANGS"));
        self.subtitle_exclude_langs = parse_languages(map.get("SUBTITLE_EXCLUDE_LANGS"));
        self.min_file_size_bytes = map
            .get("MIN_FILE_SIZE_MB")
            .and_then(|value| parse_megabytes(value))
            .unwrap_or(0);
        self.max_file_size_bytes = map
            .get("MAX_FILE_SIZE_MB")
            .and_then(|value| parse_megabytes(value))
            .filter(|value| *value > 0);
        self.max_age_seconds = map
            .get("MAX_FILE_AGE")
            .and_then(|value| filters::parse_age_seconds(value).ok());
        self.include_extensions = map
            .get("INCLUDE_EXTENSIONS")
            .and_then(|value| filters::parse_extensions(value).ok());
        self.max_cpu_percent = map
            .get("MAX_CPU_PERCENT")
            .and_then(|value| value.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .min(100);
        self.min_free_space_mb = map
            .get("MIN_FREE_SPACE_MB")
            .and_then(|value| parse_megabytes(value))
            .map(|bytes| bytes / (1024 * 1024))
            .unwrap_or(256);
        self.notify_url = map.get("NOTIFY_URL").cloned().unwrap_or_default();
        self.telegram_bot_token = map.get("TELEGRAM_BOT_TOKEN").cloned().unwrap_or_default();
        self.telegram_chat_id = map.get("TELEGRAM_CHAT_ID").cloned().unwrap_or_default();
        self.notify_on_completion = map
            .get("NOTIFY_ON_COMPLETION")
            .map(|value| parse_flag(value, true))
            .unwrap_or(true);
        self.auto_update_check = map
            .get("AUTO_UPDATE_CHECK")
            .map(|value| parse_flag(value, false))
            .unwrap_or(false);
        self.auto_cleanup_orphans = map
            .get("AUTO_CLEANUP_ORPHANS")
            .map(|value| parse_flag(value, true))
            .unwrap_or(true);
        self.cleanup_old_days = map
            .get("CLEANUP_OLD_DAYS")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(7)
            .max(1);
        let default_trash = if self.actual_dir.as_os_str().is_empty() {
            PathBuf::from(&home).join(".local/share/x265_convert/trash")
        } else {
            self.actual_dir.join(".trash")
        };
        match map.get("TRASH_DIR") {
            Some(value) if !value.trim().is_empty() => {
                let configured = PathBuf::from(value);
                self.trash_dir_is_default = configured == default_trash;
                self.trash_dir = configured;
            }
            _ => {
                self.trash_dir_is_default = true;
                self.trash_dir = default_trash;
            }
        }
        self.trash_retention_days = map
            .get("TRASH_RETENTION_DAYS")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(7)
            .max(1);
        self.control_dir = map
            .get("CONTROL_DIR")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".cache/x265_convert"));
        self.upload_dir = map
            .get("UPLOAD_DIR")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if self.actual_dir.as_os_str().is_empty() {
                    PathBuf::from(&home).join(".local/share/x265_convert/subidas")
                } else {
                    self.actual_dir.clone()
                }
            });
        self.upload_token = map.get("UPLOAD_TOKEN").cloned().unwrap_or_default();
        self.upload_max_mb = map
            .get("UPLOAD_MAX_MB")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(8192)
            .max(1);
        self.watch_stable_seconds = map
            .get("WATCH_STABLE_SECONDS")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        self.sonarr_url = map.get("SONARR_URL").cloned().unwrap_or_default();
        self.sonarr_api_key = map.get("SONARR_API_KEY").cloned().unwrap_or_default();
        self.radarr_url = map.get("RADARR_URL").cloned().unwrap_or_default();
        self.radarr_api_key = map.get("RADARR_API_KEY").cloned().unwrap_or_default();
        self.jellyfin_url = map.get("JELLYFIN_URL").cloned().unwrap_or_default();
        self.jellyfin_api_key = map.get("JELLYFIN_API_KEY").cloned().unwrap_or_default();
        self.qbittorrent_url = map.get("QBITTORRENT_URL").cloned().unwrap_or_default();
        self.update_url = map.get("UPDATE_URL").cloned().unwrap_or_default();
        self.update_sha256 = map.get("UPDATE_SHA256").cloned().unwrap_or_default();
        let default_backup = self.actual_dir.join("backup");
        match map.get("BACKUP_DIR") {
            Some(value) if !value.is_empty() => {
                let configured = PathBuf::from(value);
                self.backup_dir_is_default = configured == default_backup;
                self.backup_dir = configured;
            }
            _ => {
                self.backup_dir_is_default = true;
                self.backup_dir = default_backup;
            }
        }
    }

    pub fn set_input_dir(&mut self, dir: &Path) {
        self.actual_dir = dir.to_path_buf();
        if self.backup_dir_is_default {
            self.backup_dir = dir.join("backup");
        }
        if self.trash_dir_is_default {
            self.trash_dir = dir.join(".trash");
        }
        self.input_file = None;
    }

    pub fn set_input_file(&mut self, file: &Path) {
        self.input_file = Some(file.to_path_buf());
        let parent = file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if self.backup_dir_is_default {
            self.backup_dir = parent.join("backup");
        }
    }

    pub fn apply_plugin_override(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "VIDEO_CODEC" => self.video_codec = value.to_string(),
            "PRESET" => self.preset = value.to_string(),
            "CRF" => self.crf = value.to_string(),
            "AUDIO_CODEC" => self.audio_codec = value.to_string(),
            "SUBTITLE_CODEC" => self.subtitle_codec = value.to_string(),
            "OUTPUT_EXTENSION" => self.output_extension = value.to_string(),
            "FFMPEG_LOG_LEVEL" => self.ffmpeg_log_level = value.to_string(),
            "QUALITY_ARGS" => {
                // Explicit QUALITY_ARGS (for example from web settings/local.conf)
                // take precedence over a plugin default.
                if self
                    .values
                    .get("QUALITY_ARGS")
                    .is_none_or(|value| value.trim().is_empty())
                {
                    self.quality_args = value.split_whitespace().map(ToString::to_string).collect();
                }
            }
            _ => return Err(format!("Unsupported plugin setting: {key}")),
        }
        self.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    pub fn output_extension_no_dot(&self) -> &str {
        self.output_extension.trim_start_matches('.')
    }

    pub fn debug_profile_output(&self) {
        println!("PRESET: {}", self.preset);
        println!("CRF: {}", self.crf);
        println!("VIDEO_CODEC: {}", self.video_codec);
        println!("AUDIO_CODEC: {}", self.audio_codec);
        println!("AUDIO_BITRATE: {}", self.audio_bitrate);
        println!("SUBTITLE_CODEC: {}", self.subtitle_codec);
        println!("PIX_FMT: {}", self.pix_fmt);
        println!("TUNE: {}", self.tune);
        println!("EXTRA_OPTS: {}", self.extra_opts);
    }
}

fn parse_languages(value: Option<&String>) -> Vec<String> {
    value
        .map(|raw| {
            raw.split(|c: char| c == ',' || c.is_whitespace())
                .map(|part| part.trim().to_ascii_lowercase())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn parse_megabytes(value: &str) -> Option<u64> {
    let number = value.trim().parse::<f64>().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    Some((number * 1024.0 * 1024.0).round() as u64)
}

fn parse_flag(value: &str, default: bool) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

pub use crate::config_parser::{expand_variables, parse_values_file, parse_values_text};

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_advanced_configuration_options() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("x265-config-test-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(root.join("src/config")).unwrap();
        let prefs = r#"
ACTUAL_DIR="/videos"
OUTPUT_DIR="/out"
OUTPUT_EXTENSION="mkv"
SCRIPT_LOG_LEVEL="INFO"
FFMPEG_LOG_LEVEL="warning"
ENABLE_PARALLEL_PROCESSING="true"
MAX_PARALLEL_JOBS=4
SUBTITLE_INCLUDE_LANGS="eng, spa"
SUBTITLE_EXCLUDE_LANGS="fre"
MIN_FILE_SIZE_MB=50
MAX_FILE_SIZE_MB=1000
MAX_FILE_AGE="30d"
INCLUDE_EXTENSIONS="mkv,mp4"
MIN_FREE_SPACE_MB=128
MAX_CPU_PERCENT=75
NOTIFY_URL="https://ntfy.sh/test"
TELEGRAM_BOT_TOKEN="tok"
TELEGRAM_CHAT_ID="42"
NOTIFY_ON_COMPLETION="false"
AUTO_UPDATE_CHECK="true"
UPDATE_URL="https://example.com/convert_x265"
UPDATE_SHA256="abc"
PRESET="auto"
CRF="auto"
"#;
        std::fs::write(root.join("src/config/preferences.conf"), prefs).unwrap();
        let cfg = Config::load(&root).unwrap();
        assert_eq!(cfg.output_dir, Some(PathBuf::from("/out")));
        assert_eq!(cfg.log_level, LogLevel::Info);
        assert_eq!(cfg.ffmpeg_log_level, "warning");
        assert_eq!(cfg.parallel, 4);
        assert_eq!(cfg.subtitle_include_langs, vec!["eng", "spa"]);
        assert_eq!(cfg.subtitle_exclude_langs, vec!["fre"]);
        assert_eq!(cfg.min_file_size_bytes, 50 * 1024 * 1024);
        assert_eq!(cfg.max_file_size_bytes, Some(1000 * 1024 * 1024));
        assert_eq!(cfg.max_age_seconds, Some(30 * 86400));
        assert_eq!(
            cfg.include_extensions,
            Some(vec!["mkv".to_string(), "mp4".to_string()])
        );
        assert_eq!(cfg.min_free_space_mb, 128);
        assert_eq!(cfg.max_cpu_percent, 75);
        assert_eq!(cfg.notify_url, "https://ntfy.sh/test");
        assert_eq!(cfg.telegram_bot_token, "tok");
        assert_eq!(cfg.telegram_chat_id, "42");
        assert!(!cfg.notify_on_completion);
        assert!(cfg.auto_update_check);
        assert_eq!(cfg.update_url, "https://example.com/convert_x265");
        assert_eq!(cfg.update_sha256, "abc");
        assert_eq!(cfg.preset, "auto");
        assert_eq!(cfg.crf, "auto");
        std::fs::remove_dir_all(root).unwrap();
    }
}
