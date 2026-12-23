//! HTTP API for the trash page: list, restore and delete trashed files.

use crate::config::Config;
use crate::history::json_escape;
use crate::json::{self, Json};
use crate::paths;
use crate::trash;

fn unauthorized(expected: &str, query: &str) -> bool {
    if expected.is_empty() {
        return false;
    }
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "token").then_some(value)
    }) != Some(expected)
}

fn error(code: u16, message: &str) -> (u16, String) {
    (
        code,
        format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(message)),
    )
}

fn items_json(items: &[trash::TrashItem]) -> String {
    let entries: Vec<String> = items
        .iter()
        .map(|item| {
            format!(
                "{{\"name\":\"{}\",\"original\":\"{}\",\"size\":{},\"modified\":{}}}",
                json_escape(&item.name),
                json_escape(&item.original),
                item.size,
                item.modified
            )
        })
        .collect();
    format!("{{\"items\":[{}]}}", entries.join(","))
}

/// Handle `/trash` listing and `/trash/restore` / `/trash/delete` actions.
pub fn handle(
    method: &str,
    path: &str,
    query: &str,
    body: &str,
    expected_token: &str,
) -> Option<(u16, String)> {
    if method == "GET" && (path == "/trash" || path == "/api/trash") {
        let cfg = match Config::load(&paths::share_path()) {
            Ok(cfg) => cfg,
            Err(message) => return Some(error(500, &message)),
        };
        return Some((200, items_json(&trash::list(&cfg))));
    }
    if method != "POST" || !matches!(path, "/trash/restore" | "/trash/delete") {
        return None;
    }
    if unauthorized(expected_token, query) {
        return Some(error(401, "unauthorized"));
    }
    let payload = match json::parse(body) {
        Ok(value) => value,
        Err(message) => return Some(error(400, &format!("invalid JSON: {message}"))),
    };
    let Some(name) = payload.get("name").and_then(Json::as_str) else {
        return Some(error(400, "missing name"));
    };
    let cfg = match Config::load(&paths::share_path()) {
        Ok(cfg) => cfg,
        Err(message) => return Some(error(500, &message)),
    };
    if path == "/trash/restore" {
        match trash::restore(&cfg, name) {
            Ok(original) => Some((
                200,
                format!(
                    "{{\"ok\":true,\"path\":\"{}\"}}",
                    json_escape(&original.to_string_lossy())
                ),
            )),
            Err(message) => Some(error(400, &message)),
        }
    } else {
        match trash::delete(&cfg, name) {
            Ok(()) => Some((200, "{\"ok\":true}".to_string())),
            Err(message) => Some(error(400, &message)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_trash_actions() {
        let (code, _) = handle("POST", "/trash/restore", "token=bad", "{}", "secret").unwrap();
        assert_eq!(code, 401);
        let (code, _) = handle("POST", "/trash/delete", "token=secret", "{}", "secret").unwrap();
        assert_eq!(code, 400);
        assert!(handle("POST", "/other", "", "", "secret").is_none());
    }
}
