//! Sonarr/Radarr webhook handling and conversion triggering.
//!
//! Accepts `POST /hooks/sonarr` and `POST /hooks/radarr` with the standard
//! Sonarr/Radarr Webhook JSON payload on `Download` events. Paths from the
//! containers are translated to host paths through `--map-path FROM=TO`.

use crate::history::json_escape;
use crate::json::{self, Json};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static SLOT_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Configuration used to process webhook-triggered conversions.
#[derive(Debug, Clone)]
pub struct HookConfig {
    pub token: String,
    pub plugins: Vec<String>,
    pub map_paths: Vec<(String, String)>,
    pub converter_bin: Option<PathBuf>,
    pub converter_log: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookEvent {
    Download(String),
    Ignore(String),
}

fn query_token(query: &str) -> Option<&str> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "token").then_some(value)
    })
}

fn authorized(config: &HookConfig, query: &str) -> bool {
    config.token.is_empty() || query_token(query) == Some(config.token.as_str())
}

fn string_field<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Json::as_str)
}

/// Extract the imported file path from a Sonarr/Radarr webhook payload.
pub fn parse_event(kind: &str, payload: &Json) -> Result<HookEvent, String> {
    let event = string_field(payload, "eventType").unwrap_or("");
    if event == "Test" {
        return Ok(HookEvent::Ignore("Test".to_string()));
    }
    if event != "Download" {
        return Ok(HookEvent::Ignore(event.to_string()));
    }
    let (file_key, root_key) = if kind == "radarr" {
        ("movieFile", "movie")
    } else {
        ("episodeFile", "series")
    };
    let file = payload.get(file_key);
    let root = payload
        .get(root_key)
        .and_then(|item| string_field(item, "path"))
        .unwrap_or("");
    if let Some(direct) = file.and_then(|item| string_field(item, "path")) {
        if !direct.trim().is_empty() {
            return Ok(HookEvent::Download(direct.to_string()));
        }
    }
    if let Some(relative) = file.and_then(|item| string_field(item, "relativePath")) {
        if Path::new(relative).is_absolute() {
            return Ok(HookEvent::Download(relative.to_string()));
        }
        if !root.is_empty() {
            return Ok(HookEvent::Download(
                Path::new(root)
                    .join(relative)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
    }
    Err(format!("{kind} webhook payload has no imported file path"))
}

/// Translate a container path prefix to its host path.
pub fn map_path(raw: &str, maps: &[(String, String)]) -> PathBuf {
    for (from, to) in maps {
        let from = from.trim_end_matches('/');
        if raw == from || raw.starts_with(&format!("{from}/")) {
            let rest = raw[from.len()..].trim_start_matches('/');
            return Path::new(to).join(rest);
        }
    }
    PathBuf::from(raw)
}

fn converter_binary(config: &HookConfig) -> PathBuf {
    if let Some(path) = &config.converter_bin {
        return path.clone();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let sibling = parent.join("convert_x265");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from("convert_x265")
}

fn next_slot() -> usize {
    90 + (SLOT_COUNTER.fetch_add(1, Ordering::Relaxed) % 900) as usize
}

fn spawn_conversion(config: &HookConfig, input: &Path) -> Result<u32, String> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.converter_log)
        .map_err(|error| format!("Could not open converter log: {error}"))?;
    let stderr = log
        .try_clone()
        .map_err(|error| format!("Could not clone log handle: {error}"))?;
    let mut command = Command::new(converter_binary(config));
    command
        .arg("--input")
        .arg(input)
        .arg("--worker-slot")
        .arg(next_slot().to_string());
    for plugin in &config.plugins {
        command.arg("--plugin").arg(plugin);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|error| format!("Could not start convert_x265: {error}"))?;
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

fn json_response(accepted: bool, extra: &str) -> String {
    format!("{{\"accepted\":{accepted}{extra}}}")
}

/// Handle one webhook request and return `(status_code, json_body)`.
pub fn handle_webhook(config: &HookConfig, kind: &str, query: &str, body: &str) -> (u16, String) {
    if !authorized(config, query) {
        return (401, json_response(false, ",\"error\":\"unauthorized\""));
    }
    let payload = match json::parse(body) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("invalid JSON: {error}");
            return (
                400,
                json_response(false, &format!(",\"error\":\"{}\"", json_escape(&message))),
            );
        }
    };
    match parse_event(kind, &payload) {
        Ok(HookEvent::Ignore(reason)) => {
            let why = if reason.is_empty() { "event" } else { &reason };
            (
                200,
                json_response(false, &format!(",\"ignored\":\"{}\"", json_escape(why))),
            )
        }
        Ok(HookEvent::Download(raw)) => {
            let mapped = map_path(&raw, &config.map_paths);
            if !mapped.is_file() {
                let message = format!(
                    "imported file not found on host: {} (from {raw})",
                    mapped.display()
                );
                return (
                    404,
                    json_response(false, &format!(",\"error\":\"{}\"", json_escape(&message))),
                );
            }
            match spawn_conversion(config, &mapped) {
                Ok(pid) => (
                    200,
                    json_response(
                        true,
                        &format!(
                            ",\"path\":\"{}\",\"pid\":{pid}",
                            json_escape(&mapped.to_string_lossy())
                        ),
                    ),
                ),
                Err(error) => (
                    500,
                    json_response(false, &format!(",\"error\":\"{}\"", json_escape(&error))),
                ),
            }
        }
        Err(error) => (
            400,
            json_response(false, &format!(",\"error\":\"{}\"", json_escape(&error))),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn config() -> HookConfig {
        HookConfig {
            token: "secret".to_string(),
            plugins: Vec::new(),
            map_paths: vec![
                ("/tv".to_string(), "/host/tv".to_string()),
                ("/movies".to_string(), "/host/movies".to_string()),
            ],
            converter_bin: Some(PathBuf::from("/bin/true")),
            converter_log: std::env::temp_dir().join("x265-hook-test.log"),
        }
    }

    #[test]
    fn extracts_sonarr_and_radarr_paths() {
        let sonarr = json::parse(
            r#"{"eventType":"Download","series":{"path":"/tv/Show"},"episodeFile":{"relativePath":"Season 1/ep.mkv"}}"#,
        )
        .unwrap();
        assert_eq!(
            parse_event("sonarr", &sonarr).unwrap(),
            HookEvent::Download("/tv/Show/Season 1/ep.mkv".to_string())
        );
        let radarr = json::parse(
            r#"{"eventType":"Download","movie":{"path":"/movies/Film"},"movieFile":{"path":"/movies/Film/Film.mkv"}}"#,
        )
        .unwrap();
        assert_eq!(
            parse_event("radarr", &radarr).unwrap(),
            HookEvent::Download("/movies/Film/Film.mkv".to_string())
        );
        let test = json::parse(r#"{"eventType":"Test"}"#).unwrap();
        assert_eq!(
            parse_event("sonarr", &test).unwrap(),
            HookEvent::Ignore("Test".into())
        );
    }

    #[test]
    fn maps_container_paths() {
        assert_eq!(
            map_path("/tv/Show/S01E01.mkv", &config().map_paths),
            PathBuf::from("/host/tv/Show/S01E01.mkv")
        );
        assert_eq!(
            map_path("/movies/Film.mkv", &config().map_paths),
            PathBuf::from("/host/movies/Film.mkv")
        );
        assert_eq!(
            map_path("/other/file.mkv", &config().map_paths),
            PathBuf::from("/other/file.mkv")
        );
    }

    #[test]
    fn rejects_bad_token_and_accepts_download() {
        let mut cfg = config();
        let (status, body) = handle_webhook(&cfg, "sonarr", "token=bad", r#"{"eventType":"Test"}"#);
        assert_eq!(status, 401);
        assert!(body.contains("unauthorized"));
        let (status, body) =
            handle_webhook(&cfg, "sonarr", "token=secret", r#"{"eventType":"Test"}"#);
        assert_eq!(status, 200);
        assert!(body.contains("ignored"));
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = std::env::temp_dir().join(format!("x265-hook-{nonce}.mkv"));
        std::fs::write(&file, b"x").unwrap();
        cfg.map_paths = vec![(
            "/tv".to_string(),
            std::env::temp_dir().to_string_lossy().into_owned(),
        )];
        let payload = format!(
            r#"{{"eventType":"Download","series":{{"path":"/tv"}},"episodeFile":{{"path":"/tv/{}"}}}}"#,
            file.file_name().unwrap().to_string_lossy()
        );
        let (status, body) = handle_webhook(&cfg, "sonarr", "token=secret", &payload);
        assert_eq!(status, 200, "body: {body}");
        assert!(body.contains("accepted\":true"));
        let _ = std::fs::remove_file(file);
    }
}
