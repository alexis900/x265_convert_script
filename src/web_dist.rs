//! Serve the static Astro build (`web/dist`) when available.

use crate::paths;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Directory containing the built Astro frontend.
pub fn web_root() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("X265_WEB_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }
    let candidate = paths::share_path().join("web/dist");
    if candidate.is_dir() {
        return Some(candidate);
    }
    if let Ok(cwd) = env::current_dir() {
        let fallback = cwd.join("web/dist");
        if fallback.is_dir() {
            return Some(fallback);
        }
    }
    None
}

fn safe_relative(path: &str) -> Option<PathBuf> {
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(PathBuf::from("index.html"));
    }
    let mut relative = PathBuf::new();
    for component in Path::new(trimmed).components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(relative)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn candidates(relative: &Path) -> Vec<PathBuf> {
    let mut list = vec![relative.to_path_buf()];
    if relative.extension().is_none() {
        let mut html = relative.as_os_str().to_os_string();
        html.push(".html");
        list.push(PathBuf::from(html));
        list.push(relative.join("index.html"));
    }
    list
}

/// Load a static file from a specific dist root.
pub fn load_from_root(root: &Path, path: &str) -> Option<(String, Vec<u8>)> {
    let relative = safe_relative(path)?;
    for candidate in candidates(&relative) {
        let full = root.join(&candidate);
        if !full.is_file() {
            continue;
        }
        if !full.starts_with(root) {
            continue;
        }
        if let Ok(bytes) = fs::read(&full) {
            return Some((content_type(&candidate).to_string(), bytes));
        }
    }
    None
}

/// Load a static file from the configured React/Vite dist directory.
/// Unknown extensionless routes fall back to the SPA `index.html`.
pub fn load(path: &str) -> Option<(String, Vec<u8>)> {
    let root = web_root()?;
    if let Some(found) = load_from_root(&root, path) {
        return Some(found);
    }
    if !path.contains('.') {
        return load_from_root(&root, "/");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn loads_html_and_assets_and_rejects_traversal() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!("x265-web-dist-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("_astro")).unwrap();
        fs::write(root.join("index.html"), "<h1>ok</h1>").unwrap();
        fs::write(root.join("historial.html"), "<h1>hist</h1>").unwrap();
        fs::write(root.join("_astro/app.css"), "body{}").unwrap();
        let (ct, body) = load_from_root(&root, "/").unwrap();
        assert!(ct.starts_with("text/html"));
        assert_eq!(body, b"<h1>ok</h1>");
        let (_, body) = load_from_root(&root, "/historial").unwrap();
        assert_eq!(body, b"<h1>hist</h1>");
        let (ct, _) = load_from_root(&root, "/_astro/app.css").unwrap();
        assert!(ct.starts_with("text/css"));
        assert!(load_from_root(&root, "/../etc/passwd").is_none());
        let fallback_root = root.clone();
        fs::write(fallback_root.join("index.html"), "<h1>spa</h1>").unwrap();
        assert_eq!(
            load_from_root(&fallback_root, "/").unwrap().1,
            b"<h1>spa</h1>"
        );
        let _ = fs::remove_dir_all(root);
    }
}
