use crate::logging::LogLevel;
use crate::paths;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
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
    pub audio_bitrate: String,
    pub pix_fmt: String,
    pub tune: String,
    pub extra_opts: String,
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

        let values = parse_values_file(&prefs_path, &BTreeMap::new())?;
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
            audio_bitrate: String::new(),
            pix_fmt: String::new(),
            tune: String::new(),
            extra_opts: String::new(),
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
            .get("LOG_LEVEL")
            .and_then(|v| LogLevel::parse(v))
            .unwrap_or(LogLevel::Debug);
        self.sleep_time = map
            .get("SLEEP_TIME")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(10);
        self.audio_bitrate = map.get("AUDIO_BITRATE").cloned().unwrap_or_default();
        self.pix_fmt = map.get("PIX_FMT").cloned().unwrap_or_default();
        self.tune = map.get("TUNE").cloned().unwrap_or_default();
        self.extra_opts = map.get("EXTRA_OPTS").cloned().unwrap_or_default();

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
        self.input_file = None;
    }

    pub fn set_input_file(&mut self, file: &Path) {
        self.input_file = Some(file.to_path_buf());
        if self.backup_dir_is_default {
            let parent = file
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            self.backup_dir = parent.join("backup");
        }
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

pub fn parse_values_file(
    path: &Path,
    base: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let mut values = base.clone();
    for (line_number, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((key, raw_value)) = line.split_once('=') else {
            return Err(format!(
                "Invalid configuration line {}:{}: {}",
                path.display(),
                line_number + 1,
                raw_line
            ));
        };
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(format!(
                "Invalid configuration key {}:{}: {}",
                path.display(),
                line_number + 1,
                key
            ));
        }
        let (value, should_expand) = parse_raw_value(raw_value);
        let value = if should_expand {
            expand_variables(&value, &values)
        } else {
            value
        };
        values.insert(key.to_string(), value);
    }
    Ok(values)
}

fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_raw_value(raw: &str) -> (String, bool) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut value = String::new();
        let mut escaped = false;
        for c in rest.chars() {
            if escaped {
                value.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                return (value, true);
            } else {
                value.push(c);
            }
        }
        return (value, true);
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return (rest[..end].to_string(), false);
        }
        return (rest.to_string(), false);
    }
    // Strip an unquoted comment that starts after whitespace.
    let mut value = String::new();
    let mut previous_whitespace = false;
    for c in trimmed.chars() {
        if c == '#' && (value.is_empty() || previous_whitespace) {
            break;
        }
        previous_whitespace = c.is_whitespace();
        value.push(c);
    }
    (value.trim_end().to_string(), true)
}

pub fn expand_variables(input: &str, values: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '$' {
            result.push(chars[i]);
            i += 1;
            continue;
        }
        if i + 1 < chars.len() && chars[i + 1] == '{' {
            if let Some(relative_end) = chars[i + 2..].iter().position(|c| *c == '}') {
                let end = i + 2 + relative_end;
                let expression: String = chars[i + 2..end].iter().collect();
                let (name, default) = match expression.split_once(":-") {
                    Some((name, default)) => (name, Some(default)),
                    None => (expression.as_str(), None),
                };
                let looked_up = lookup_variable(name, values);
                match looked_up {
                    Some(value) if !value.is_empty() => result.push_str(&value),
                    _ => {
                        if let Some(default) = default {
                            result.push_str(&expand_variables(default, values));
                        }
                    }
                }
                i = end + 1;
                continue;
            }
        }
        if i + 1 < chars.len() && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            let mut end = i + 2;
            while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            let name: String = chars[i + 1..end].iter().collect();
            if let Some(value) = lookup_variable(&name, values) {
                result.push_str(&value);
            }
            i = end;
            continue;
        }
        result.push('$');
        i += 1;
    }
    result
}

fn lookup_variable(name: &str, values: &BTreeMap<String, String>) -> Option<String> {
    if let Some(value) = values.get(name) {
        return Some(value.clone());
    }
    env::var(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_inline(text: &str) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let (key, raw) = trimmed.split_once('=').unwrap();
            let (value, expand) = parse_raw_value(raw);
            let value = if expand {
                expand_variables(&value, &map)
            } else {
                value
            };
            map.insert(key.trim().to_string(), value);
        }
        map
    }

    #[test]
    fn expands_defaults_and_references() {
        let map = parse_inline(
            r#"
ACTUAL_DIR="/mnt/4TB/Multimedia"
BACKUP_DIR="${ACTUAL_DIR}/backup"
LOG_LEVEL="${X265_TEST_UNSET_LEVEL:-DEBUG}"
EXTRA_OPTS="-x265-params profile=main"
"#,
        );
        assert_eq!(map["ACTUAL_DIR"], "/mnt/4TB/Multimedia");
        assert_eq!(map["BACKUP_DIR"], "/mnt/4TB/Multimedia/backup");
        assert_eq!(map["LOG_LEVEL"], "DEBUG");
        assert_eq!(map["EXTRA_OPTS"], "-x265-params profile=main");
    }

    #[test]
    fn parses_single_quotes_without_expansion() {
        let (value, expand) = parse_raw_value("'${HOME}$x'");
        assert_eq!(value, "${HOME}$x");
        assert!(!expand);
    }

    #[test]
    fn strips_unquoted_comments() {
        let (value, _) = parse_raw_value("mkv # container");
        assert_eq!(value, "mkv");
    }
}
