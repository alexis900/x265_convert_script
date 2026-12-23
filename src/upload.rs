//! Streaming upload endpoint (`POST /upload`) for adding new episodes from the web.

use crate::config::Config;
use crate::history::json_escape;
use crate::hooks::{self, HookConfig};
use crate::http_util::{self, RequestHead};
use crate::paths;
use std::fs::{self, File};
use std::io::Write;
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "m4v", "wmv", "flv", "webm", "ts", "mpg", "mpeg",
];

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    index += 3;
                } else {
                    out.push(b'%');
                    index += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| decode(value))
    })
}

fn error(code: u16, message: &str) -> (u16, String) {
    let _ = code;
    (
        0,
        format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(message)),
    )
}

fn fail(code: u16, message: &str) -> (u16, String) {
    let (_, body) = error(code, message);
    (code, body)
}

fn valid_filename(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') || name.contains('/') || name.contains('\\') {
        return false;
    }
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    VIDEO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
}

fn resolve_target(cfg: &Config, subdir: &str, name: &str) -> Result<PathBuf, String> {
    if !valid_filename(name) {
        return Err(format!("Nombre de archivo no válido: {name}"));
    }
    fs::create_dir_all(&cfg.upload_dir)
        .map_err(|error| format!("No se pudo crear UPLOAD_DIR: {error}"))?;
    let root = fs::canonicalize(&cfg.upload_dir)
        .map_err(|error| format!("No se pudo resolver UPLOAD_DIR: {error}"))?;
    let mut target_dir = root.clone();
    if !subdir.trim().is_empty() {
        let relative = Path::new(subdir.trim());
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err("Subcarpeta no permitida".to_string());
        }
        target_dir = root.join(relative);
        fs::create_dir_all(&target_dir)
            .map_err(|error| format!("No se pudo crear la carpeta destino: {error}"))?;
        let canonical = fs::canonicalize(&target_dir)
            .map_err(|error| format!("No se pudo resolver la carpeta destino: {error}"))?;
        if !canonical.starts_with(&root) {
            return Err("La carpeta destino sale de UPLOAD_DIR".to_string());
        }
        target_dir = canonical;
    }
    Ok(target_dir.join(name))
}

/// Receive one streamed upload, save it under UPLOAD_DIR and trigger conversion.
pub fn receive(
    stream: &mut TcpStream,
    head: &RequestHead,
    hook_config: &HookConfig,
) -> (u16, String) {
    let cfg = match Config::load(&paths::share_path()) {
        Ok(cfg) => cfg,
        Err(message) => return fail(500, &message),
    };
    let expected = if cfg.upload_token.trim().is_empty() {
        hook_config.token.as_str()
    } else {
        cfg.upload_token.trim()
    };
    let token = query_param(&head.query, "token").unwrap_or_default();
    if !expected.is_empty() && token != expected {
        return fail(401, "unauthorized");
    }
    let name = query_param(&head.query, "name").unwrap_or_default();
    let subdir = query_param(&head.query, "subdir").unwrap_or_default();
    let target = match resolve_target(&cfg, &subdir, &name) {
        Ok(path) => path,
        Err(message) => return fail(400, &message),
    };
    if target.exists() {
        return fail(409, "El archivo ya existe en esa carpeta");
    }
    let Some(content_length) = http_util::content_length(head) else {
        return fail(411, "Falta Content-Length");
    };
    let max_bytes = cfg.upload_max_mb.saturating_mul(1024 * 1024);
    if content_length as u64 > max_bytes {
        return fail(413, "Archivo demasiado grande");
    }
    if content_length == 0 {
        return fail(400, "Archivo vacío");
    }
    let parent = target.parent().unwrap_or(&cfg.upload_dir);
    let temp_name = format!(".uploading-{}-{name}", std::process::id());
    let temp = parent.join(temp_name);
    let mut file = match File::create(&temp) {
        Ok(file) => file,
        Err(error) => {
            return fail(
                500,
                &format!("No se pudo crear el archivo temporal: {error}"),
            )
        }
    };
    let mut received = 0usize;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let initial = head.leftover.len().min(content_length);
    if initial > 0 {
        if let Err(error) = file.write_all(&head.leftover[..initial]) {
            let _ = fs::remove_file(&temp);
            return fail(500, &format!("Error escribiendo archivo: {error}"));
        }
        received = initial;
    }
    let mut buffer = [0u8; 65536];
    while received < content_length {
        let read = match std::io::Read::read(stream, &mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => {
                let _ = fs::remove_file(&temp);
                return fail(500, &format!("Error recibiendo datos: {error}"));
            }
        };
        let take = read.min(content_length - received);
        if let Err(error) = file.write_all(&buffer[..take]) {
            let _ = fs::remove_file(&temp);
            return fail(500, &format!("Error escribiendo archivo: {error}"));
        }
        received += take;
    }
    let _ = file.flush();
    drop(file);
    if received != content_length {
        let _ = fs::remove_file(&temp);
        return fail(400, "Subida incompleta");
    }
    if let Err(error) = fs::rename(&temp, &target) {
        let _ = fs::remove_file(&temp);
        return fail(
            500,
            &format!("No se pudo guardar el archivo final: {error}"),
        );
    }
    match hooks::trigger_conversion(hook_config, &target) {
        Ok(pid) => (
            200,
            format!(
                "{{\"ok\":true,\"path\":\"{}\",\"size\":{content_length},\"pid\":{pid}}}",
                json_escape(&target.to_string_lossy())
            ),
        ),
        Err(message) => fail(
            500,
            &format!(
                "Archivo guardado en {} pero no se pudo iniciar la conversión: {message}",
                target.display()
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_query_and_validates_names_and_subdirs() {
        assert_eq!(decode("10x04.mp4%20x"), "10x04.mp4 x");
        assert!(valid_filename("10x04.mp4"));
        assert!(valid_filename("10x04.MKV"));
        assert!(!valid_filename("../10x04.mp4"));
        assert!(!valid_filename("10x04.txt"));
        assert!(!valid_filename(".hidden.mp4"));
        assert_eq!(
            query_param("token=abc&name=10x04.mp4&subdir=Series%2FLa%20que", "name").as_deref(),
            Some("10x04.mp4")
        );
        let cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut cfg = cfg;
        let dir = std::env::temp_dir().join(format!("x265-upload-test-{}", std::process::id()));
        cfg.upload_dir = dir.clone();
        let target = resolve_target(&cfg, "Series/Show", "ep.mp4").unwrap();
        assert!(target.ends_with("Series/Show/ep.mp4"));
        assert!(resolve_target(&cfg, "../outside", "ep.mp4").is_err());
        assert!(resolve_target(&cfg, "", "../ep.mp4").is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
