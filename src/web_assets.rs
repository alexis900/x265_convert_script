//! Embedded multi-page web assets served by status_server.

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".html") || path == "/" {
        "text/html; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else {
        "application/javascript; charset=utf-8"
    }
}

fn embedded(path: &str) -> Option<&'static str> {
    let body = match path {
        "/" => include_str!("bin/web/status.html"),
        "/historial" => include_str!("bin/web/historial.html"),
        "/estadisticas" => include_str!("bin/web/estadisticas.html"),
        "/controles" => include_str!("bin/web/controles.html"),
        "/salud" => include_str!("bin/web/salud.html"),
        "/registros" => include_str!("bin/web/registros.html"),
        "/ajustes" => include_str!("bin/web/ajustes.html"),
        "/subir" => include_str!("bin/web/subir.html"),
        "/style.css" => include_str!("bin/web/style.css"),
        "/common.js" => include_str!("bin/web/common.js"),
        "/status.js" => include_str!("bin/web/status.js"),
        "/history.js" => include_str!("bin/web/history.js"),
        "/stats.js" => include_str!("bin/web/stats.js"),
        "/controls.js" => include_str!("bin/web/controls.js"),
        "/health.js" => include_str!("bin/web/health.js"),
        "/logs.js" => include_str!("bin/web/logs.js"),
        "/upload.js" => include_str!("bin/web/upload.js"),
        _ => return None,
    };
    Some(body)
}

fn is_page(path: &str) -> bool {
    matches!(
        path,
        "/" | "/historial"
            | "/estadisticas"
            | "/controles"
            | "/salud"
            | "/registros"
            | "/ajustes"
            | "/subir"
    )
}

/// Return `(content_type, body)` for an embedded page or static asset.
pub fn asset(path: &str) -> Option<(&'static str, &'static str)> {
    let normalized = if path == "/" {
        "/"
    } else {
        path.trim_end_matches('/')
    };
    let body = embedded(normalized)?;
    let kind = if is_page(normalized) {
        "text/html; charset=utf-8"
    } else {
        content_type(normalized)
    };
    Some((kind, body))
}

/// HTTP status line for numeric status codes used by API handlers.
pub fn status_text(code: u16) -> &'static str {
    match code {
        200 => "200 OK",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        500 => "500 Internal Server Error",
        _ => "200 OK",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_all_pages_and_assets() {
        for path in [
            "/",
            "/historial",
            "/estadisticas",
            "/controles",
            "/salud",
            "/registros",
            "/ajustes",
            "/subir",
            "/upload.js",
            "/style.css",
            "/common.js",
            "/status.js",
        ] {
            let (content_type, body) =
                asset(path).unwrap_or_else(|| panic!("missing asset {path}"));
            assert!(!body.is_empty());
            if is_page(path) {
                assert_eq!(
                    content_type, "text/html; charset=utf-8",
                    "wrong type for {path}"
                );
            }
        }
        assert!(asset("/history").is_none());
        assert_eq!(status_text(404), "404 Not Found");
    }
}
