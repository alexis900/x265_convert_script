//! Persistent TSV conversion history and title/episode derivation.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
/// One recorded conversion outcome with timing and size fields.
pub struct HistoryEntry {
    pub timestamp: u64,
    pub status: String,
    pub elapsed_secs: u64,
    pub input_size: u64,
    pub output_size: u64,
    pub input: String,
    pub output: String,
}

impl HistoryEntry {
    pub fn new(
        status: &str,
        elapsed_secs: u64,
        input_size: u64,
        output_size: u64,
        input: &Path,
        output: &Path,
    ) -> Self {
        Self {
            timestamp: unix_now(),
            status: status.to_string(),
            elapsed_secs,
            input_size,
            output_size,
            input: input.to_string_lossy().into_owned(),
            output: output.to_string_lossy().into_owned(),
        }
    }

    fn to_line(&self) -> String {
        [
            self.timestamp.to_string(),
            sanitize_field(&self.status),
            self.elapsed_secs.to_string(),
            self.input_size.to_string(),
            self.output_size.to_string(),
            sanitize_field(&self.input),
            sanitize_field(&self.output),
        ]
        .join("\t")
    }

    fn from_line(line: &str) -> Option<Self> {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() == 6 {
            return Some(Self {
                timestamp: parts[0].parse().ok()?,
                status: parts[1].to_string(),
                elapsed_secs: parts[2].parse().ok()?,
                input_size: 0,
                output_size: parts[3].parse().ok()?,
                input: parts[4].to_string(),
                output: parts[5].to_string(),
            });
        }
        if parts.len() != 7 {
            return None;
        }
        Some(Self {
            timestamp: parts[0].parse().ok()?,
            status: parts[1].to_string(),
            elapsed_secs: parts[2].parse().ok()?,
            input_size: parts[3].parse().ok()?,
            output_size: parts[4].parse().ok()?,
            input: parts[5].to_string(),
            output: parts[6].to_string(),
        })
    }

    pub fn to_json(&self) -> String {
        let (title, subtitle) = display_title_for_path(&self.input);
        format!(
            "{{\"timestamp\":{},\"status\":\"{}\",\"elapsed_secs\":{},\"input_size\":{},\"output_size\":{},\"input\":\"{}\",\"output\":\"{}\",\"title\":\"{}\",\"subtitle\":\"{}\"}}",
            self.timestamp,
            json_escape(&self.status),
            self.elapsed_secs,
            self.input_size,
            self.output_size,
            json_escape(&self.input),
            json_escape(&self.output),
            json_escape(&title),
            json_escape(&subtitle),
        )
    }
}

/// Derive a display title and episode subtitle from a media path.
pub fn display_title_for_path(path: &str) -> (String, String) {
    if path.is_empty() {
        return (String::new(), String::new());
    }
    let file_name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parts: Vec<String> = Path::new(path)
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    if let Some(index) = parts.iter().position(|part| part == "Series") {
        if let Some(show) = parts.get(index + 1) {
            let title = strip_year(show);
            let folder_season = parts
                .get(index + 2)
                .and_then(|value| value.strip_prefix("Temporada "))
                .and_then(|value| value.trim().parse::<u32>().ok());
            let subtitle = match parse_episode(&file_name) {
                Some((season, episode)) => format!("T{:02}E{:02}", season, episode),
                None => folder_season
                    .map(|season| format!("Temporada {season}"))
                    .unwrap_or_default(),
            };
            return (title, subtitle);
        }
    }
    if let Some(index) = parts.iter().position(|part| part == "Peliculas") {
        if let Some(movie) = parts.get(index + 1) {
            return (movie.clone(), String::new());
        }
    }
    (strip_codec_tokens(&file_name), String::new())
}

fn strip_year(value: &str) -> String {
    if let Some(open) = value.rfind(" (") {
        if let Some(year) = value[open + 2..].strip_suffix(')') {
            if year.len() == 4 && year.chars().all(|character| character.is_ascii_digit()) {
                return value[..open].trim().to_string();
            }
        }
    }
    value.to_string()
}

fn parse_episode(file_name: &str) -> Option<(u32, u32)> {
    let lower = file_name.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('s') {
        let mut split = rest.splitn(2, 'e');
        let season = split
            .next()?
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>();
        let episode = split
            .next()?
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>();
        if !season.is_empty() && !episode.is_empty() {
            return Some((season.parse().ok()?, episode.parse().ok()?));
        }
    }
    let mut chars = lower.chars().peekable();
    let mut season = String::new();
    while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
        season.push(chars.next()?);
    }
    if chars.next() != Some('x') {
        return None;
    }
    let mut episode = String::new();
    while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
        episode.push(chars.next()?);
    }
    if season.is_empty() || episode.is_empty() {
        return None;
    }
    Some((season.parse().ok()?, episode.parse().ok()?))
}

fn strip_codec_tokens(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    for suffix in [".h264", ".h265", ".x264", ".x265", ".hevc"] {
        if let Some(index) = lower.find(suffix) {
            if index > 0 {
                return value[..index].to_string();
            }
        }
    }
    value.to_string()
}

/// Path of the TSV history file for a log file.
pub fn history_path_from_log_file(log_file: &Path) -> PathBuf {
    let file_name = log_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log".to_string());
    log_file.with_file_name(format!("{file_name}.history"))
}

/// Path of the TSV history file derived from a progress path.
pub fn history_path_from_progress(progress_file: &Path) -> PathBuf {
    let file_name = progress_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log.progress".to_string());
    let base = file_name
        .strip_suffix(".progress")
        .unwrap_or(file_name.as_str());
    progress_file.with_file_name(format!("{base}.history"))
}

/// Append a history entry as TSV.
pub fn record(log_file: &Path, entry: &HistoryEntry) -> Result<(), String> {
    let path = history_path_from_log_file(log_file);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "Could not create history directory {}: {error}",
                    parent.display()
                )
            })?;
        }
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| format!("Could not open history {}: {error}", path.display()))?;
    writeln!(file, "{}", entry.to_line())
        .map_err(|error| format!("Could not write history {}: {error}", path.display()))
}

/// Load valid history entries in chronological order.
pub fn load(path: &Path) -> Vec<HistoryEntry> {
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    contents
        .lines()
        .filter_map(HistoryEntry::from_line)
        .collect()
}

/// Load the newest history entries as JSON items for the web API.
pub fn load_json_items(path: &Path, limit: usize) -> String {
    let entries = load(path);
    let items: Vec<String> = entries
        .iter()
        .rev()
        .take(limit)
        .map(HistoryEntry::to_json)
        .collect();
    format!("{{\"items\":[{}]}}", items.join(","))
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Export all history entries as CSV.
pub fn load_csv(path: &Path) -> String {
    let mut out =
        String::from("timestamp,status,elapsed_secs,input_size,output_size,input,output\n");
    for entry in load(path) {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            entry.timestamp,
            csv_field(&entry.status),
            entry.elapsed_secs,
            entry.input_size,
            entry.output_size,
            csv_field(&entry.input),
            csv_field(&entry.output),
        ));
    }
    out
}

/// Current Unix timestamp in seconds.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn sanitize_field(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

/// Escape a string for inclusion in JSON output.
pub fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("x265-history-test-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn records_and_loads_entries_in_reverse_for_api() {
        let dir = temp_dir();
        let log_file = dir.join("main.log");
        let first = HistoryEntry {
            timestamp: 100,
            status: "ok".to_string(),
            elapsed_secs: 42,
            input_size: 4096,
            output_size: 1024,
            input: "/tv/17x01.h264.mkv".to_string(),
            output: "/tv/17x01.x265.mkv".to_string(),
        };
        let second = HistoryEntry {
            timestamp: 200,
            status: "failed".to_string(),
            elapsed_secs: 3,
            input_size: 2048,
            output_size: 0,
            input: "/tv/17x02.h264.mkv".to_string(),
            output: "/tv/17x02.x265.mkv".to_string(),
        };
        record(&log_file, &first).unwrap();
        record(&log_file, &second).unwrap();
        let history = history_path_from_log_file(&log_file);
        assert_eq!(load(&history), vec![first, second.clone()]);
        let json = load_json_items(&history, 10);
        assert!(json.find("17x02").unwrap() < json.find("17x01").unwrap());
        assert!(json.contains("\"status\":\"failed\""));
        assert!(json.contains("\"input_size\":4096"));
        assert!(json.contains("\"output_size\":1024"));
        let progress = dir.join("main.log.progress");
        assert_eq!(
            history_path_from_progress(&progress),
            dir.join("main.log.history")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn exports_csv_with_escaped_fields() {
        let dir = temp_dir();
        let log_file = dir.join("main.log");
        let entry = HistoryEntry {
            timestamp: 10,
            status: "container".to_string(),
            elapsed_secs: 5,
            input_size: 100,
            output_size: 90,
            input: "/tv/Show, \"Special\"/ep.mkv".to_string(),
            output: "/tv/Show, \"Special\"/ep.x264.mkv".to_string(),
        };
        record(&log_file, &entry).unwrap();
        let csv = load_csv(&history_path_from_log_file(&log_file));
        assert!(
            csv.starts_with("timestamp,status,elapsed_secs,input_size,output_size,input,output\n")
        );
        assert!(csv.contains("\"\"Special\"\""));
        assert!(csv.contains(",container,5,100,90,"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn escapes_json_and_ignores_bad_lines() {
        let dir = temp_dir();
        let path = dir.join("bad.history");
        fs::write(&path, "not-a-valid-line\n").unwrap();
        assert!(load(&path).is_empty());
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn derives_series_and_movie_titles() {
        assert_eq!(
            display_title_for_path(
                "/mnt/4TB/Multimedia/Series/La que se avecina (2007)/Temporada 17/17x03.h264.mkv"
            ),
            ("La que se avecina".to_string(), "T17E03".to_string())
        );
        assert_eq!(
            display_title_for_path(
                "/mnt/4TB/Multimedia/Series/Futurama (1999)/Temporada 10/10x01.AVC.mkv"
            ),
            ("Futurama".to_string(), "T10E01".to_string())
        );
        assert_eq!(
            display_title_for_path("/mnt/4TB/Multimedia/Series/Los Simpson/Cortos/S00E66.mkv"),
            ("Los Simpson".to_string(), "T00E66".to_string())
        );
        assert_eq!(
            display_title_for_path("/mnt/4TB/Multimedia/Peliculas/Red (2022)/Red (2022).x265.mkv"),
            ("Red (2022)".to_string(), String::new())
        );
    }
}
