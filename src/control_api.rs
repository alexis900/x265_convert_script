//! HTTP control endpoints (`/settings`, `/control/*`) for status_server.

use crate::config::Config;
use crate::controls;
use crate::history::json_escape;
use crate::json::{self, Json};
use crate::paths;

fn token_from_query(query: &str) -> Option<&str> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "token").then_some(value)
    })
}

fn authorized(query: &str, expected: &str) -> bool {
    expected.is_empty() || token_from_query(query) == Some(expected)
}

fn error(code: u16, message: &str) -> Option<(u16, String)> {
    Some((
        code,
        format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(message)),
    ))
}

fn string_field<'a>(payload: &'a Json, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(Json::as_str)
}

/// Handle GET `/settings` and POST `/control/*`; returns None for other routes.
pub fn handle(
    method: &str,
    path: &str,
    query: &str,
    body: &str,
    expected_token: &str,
) -> Option<(u16, String)> {
    if method == "GET" && path == "/settings" {
        let cfg = Config::load(&paths::share_path()).ok()?;
        return Some((200, controls::settings_json(&cfg)));
    }
    if method != "POST"
        || !matches!(
            path,
            "/control/pause" | "/control/resume" | "/control/stop" | "/control/settings"
        )
    {
        return None;
    }
    if !authorized(query, expected_token) {
        return error(401, "unauthorized");
    }
    let cfg = match Config::load(&paths::share_path()) {
        Ok(cfg) => cfg,
        Err(message) => return error(500, &message),
    };
    match path {
        "/control/pause" | "/control/resume" => {
            let paused = path == "/control/pause";
            match controls::set_paused(&cfg, paused) {
                Ok(()) => Some((200, format!("{{\"ok\":true,\"paused\":{paused}}}"))),
                Err(message) => error(500, &message),
            }
        }
        "/control/stop" => {
            let stopped = controls::stop_converters();
            Some((200, format!("{{\"ok\":true,\"stopped\":{stopped}}}")))
        }
        "/control/settings" => {
            let payload = match json::parse(body) {
                Ok(value) => value,
                Err(message) => return error(400, &format!("invalid JSON: {message}")),
            };
            let preset = string_field(&payload, "preset").unwrap_or("");
            let crf = string_field(&payload, "crf").unwrap_or("");
            let nvenc_preset = string_field(&payload, "nvenc_preset").unwrap_or("");
            let nvenc_cq = string_field(&payload, "nvenc_cq").unwrap_or("");
            match controls::update_settings(
                &paths::share_path(),
                preset,
                crf,
                nvenc_preset,
                nvenc_cq,
            ) {
                Ok(()) => Some((
                    200,
                    format!(
                        "{{\"ok\":true,\"settings\":{}}}",
                        controls::settings_json(&Config::load(&paths::share_path()).unwrap_or(cfg))
                    ),
                )),
                Err(message) => error(400, &message),
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unauthorized_control_requests() {
        let (code, body) = handle("POST", "/control/pause", "token=bad", "", "secret").unwrap();
        assert_eq!(code, 401);
        assert!(body.contains("unauthorized"));
        assert!(handle("GET", "/settings", "", "", "secret").is_some());
        assert!(handle("GET", "/status", "", "", "secret").is_none());
    }
}
