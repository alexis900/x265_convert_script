use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use x265_convert_script::hooks::{self, HookConfig};
use x265_convert_script::{
    config::Config,
    control_api, ffmpeg, health, history, http_util, paths,
    progress::{self, Progress},
    stats,
    status_options::{self, Options},
    xattrs,
};

static CODEC_CACHE: LazyLock<Mutex<HashMap<PathBuf, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn cached_codec(path: &Path) -> String {
    if let Ok(cache) = CODEC_CACHE.lock() {
        if let Some(codec) = cache.get(path) {
            return codec.clone();
        }
    }
    let codec = ffmpeg::detect_codec(path);
    if let Ok(mut cache) = CODEC_CACHE.lock() {
        cache.insert(path.to_path_buf(), codec.clone());
    }
    codec
}

#[derive(Default)]
struct QueueInfo {
    pending: usize,
    done: usize,
}

fn main() {
    if env::args().any(|arg| arg == "-h" || arg == "--help") {
        status_options::print_help();
        return;
    }
    let options = Arc::new(status_options::parse_options());
    let hook_config = Arc::new(HookConfig {
        token: options.hook_token.clone(),
        plugins: options.plugins.clone(),
        map_paths: options.map_paths.clone(),
        converter_bin: options.converter_bin.clone(),
        converter_log: options.converter_log.clone(),
    });
    let listener = match TcpListener::bind(&options.bind) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Could not bind {}: {error}", options.bind);
            std::process::exit(1);
        }
    };
    println!("Status server listening on http://{}", options.bind);
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let options = options.clone();
                let hook_config = hook_config.clone();
                std::thread::spawn(move || {
                    let _ = handle_connection(stream, &options, &hook_config);
                });
            }
            Err(error) => eprintln!("Connection error: {error}"),
        }
    }
}

fn status_text(code: u16) -> &'static str {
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

fn handle_connection(
    mut stream: TcpStream,
    options: &Options,
    hook_config: &HookConfig,
) -> std::io::Result<()> {
    let Some(request) = http_util::read_request(&mut stream) else {
        return Ok(());
    };
    let method = request.method.as_str();
    let path = request.path.as_str();
    let watch_dir = options.watch_dir.as_path();
    let status_file = options.status_file.as_path();
    let converter_log = options.converter_log.as_path();

    if method == "GET" && path == "/health" {
        let cfg = Config::load(&paths::share_path()).ok();
        let body = health::build_health_json(watch_dir, status_file, converter_log, cfg.as_ref());
        return http_util::write_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            &body,
        );
    }
    if let Some((code, body)) = control_api::handle(
        method,
        path,
        &request.query,
        &request.body,
        &hook_config.token,
    ) {
        return http_util::write_response(
            &mut stream,
            status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    if method == "POST" && path == "/retry" {
        let (code, body) =
            hooks::handle_retry(hook_config, &request.query, &request.body, watch_dir);
        return http_util::write_response(
            &mut stream,
            status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    if method == "POST" && (path == "/hooks/sonarr" || path == "/hooks/radarr") {
        let kind = if path.ends_with("sonarr") {
            "sonarr"
        } else {
            "radarr"
        };
        let (code, body) = hooks::handle_webhook(hook_config, kind, &request.query, &request.body);
        return http_util::write_response(
            &mut stream,
            status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    let (content_type, body) = if method == "GET" && (path == "/status" || path == "/api/status") {
        (
            "application/json; charset=utf-8",
            build_json(watch_dir, status_file, converter_log),
        )
    } else if method == "GET" && (path == "/history" || path == "/api/history") {
        let history_file = history::history_path_from_progress(status_file);
        (
            "application/json; charset=utf-8",
            history::load_json_items(&history_file, 200),
        )
    } else if method == "GET" && (path == "/history.csv" || path == "/api/history.csv") {
        let history_file = history::history_path_from_progress(status_file);
        return http_util::write_response(
            &mut stream,
            "200 OK",
            "text/csv; charset=utf-8",
            &history::load_csv(&history_file),
        );
    } else if method == "GET" && (path == "/logs" || path == "/api/logs") {
        let lines = tail_log_lines(converter_log, 150);
        let json_lines: Vec<String> = lines
            .iter()
            .map(|line| format!("\"{}\"", json_escape(line)))
            .collect();
        (
            "application/json; charset=utf-8",
            format!("{{\"lines\":[{}]}}", json_lines.join(",")),
        )
    } else if method == "GET" && (path == "/stats" || path == "/api/stats") {
        (
            "application/json; charset=utf-8",
            stats::build_stats_json(status_file),
        )
    } else if method == "GET" && path == "/style.css" {
        (
            "text/css; charset=utf-8",
            include_str!("status_web.css").to_string(),
        )
    } else if method == "GET" && path == "/app.js" {
        (
            "application/javascript; charset=utf-8",
            include_str!("status_web.js").to_string(),
        )
    } else if method == "GET" && path == "/" {
        ("text/html; charset=utf-8", HTML_PAGE.to_string())
    } else {
        let not_found = r#"{"error":"not found"}"#;
        return http_util::write_response(
            &mut stream,
            "404 Not Found",
            "application/json",
            not_found,
        );
    };

    http_util::write_response(&mut stream, "200 OK", content_type, &body)
}

fn build_json(watch_dir: &Path, status_file: &Path, converter_log: &Path) -> String {
    let active_status_file = progress::latest_progress_file(status_file);
    let mut progress = progress::read_progress(&active_status_file);
    let now = unix_now();
    let age = progress
        .updated_at
        .map(|updated| now.saturating_sub(updated));
    let running = converter_running();
    if progress::is_stale_complete(&progress, age) {
        progress = Progress::default();
    }
    let estimate_path = progress::estimate_path_from_progress(&active_status_file);
    let estimate = progress::read_estimate(&estimate_path)
        .filter(|state| !progress.path.is_empty() && state.input == progress.path);
    let input_size = if !progress.path.is_empty() && Path::new(&progress.path).exists() {
        fs::metadata(&progress.path)
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    } else {
        estimate
            .as_ref()
            .map(|state| state.original_size)
            .unwrap_or(0)
    };
    let estimated_size = estimate
        .as_ref()
        .map(|state| state.estimated_size)
        .unwrap_or(0);
    let output_size = current_output_path(&progress)
        .and_then(|path| fs::metadata(path).ok())
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let eta_seconds = if running && progress.stage == "convirtiendo" {
        compute_eta_seconds(
            progress.percent,
            &progress.speed,
            probe_duration(Path::new(&progress.path)),
        )
    } else {
        0
    };
    let exclude_output =
        if running && !progress.path.is_empty() && Path::new(&progress.path).exists() {
            current_output_path(&progress)
        } else {
            None
        };
    let queue = count_queue(watch_dir, exclude_output.as_deref());
    let last_log = tail_line(converter_log);
    let age = progress
        .updated_at
        .map(|updated| now.saturating_sub(updated));
    let status = if running { "running" } else { "idle" };
    let stage = if running {
        progress.stage.as_str()
    } else {
        "idle"
    };
    let (title, subtitle) = history::display_title_for_path(&progress.path);

    let now = unix_now();
    let workers = if running {
        build_workers_json(status_file, now)
    } else {
        "[]".to_string()
    };
    format!(
        "{{\"running\":{running},\"status\":\"{status}\",\"workers\":[{workers}],\"percent\":{percent:.1},\"stage\":\"{stage}\",\"speed\":\"{speed}\",\"file\":\"{file}\",\"path\":\"{path}\",\"title\":\"{title}\",\"subtitle\":\"{subtitle}\",\"input_size\":{input_size},\"estimated_size\":{estimated_size},\"output_size\":{output_size},\"eta_seconds\":{eta_seconds},\"updated_at\":{updated},\"age_seconds\":{age},\"pending\":{pending},\"done\":{done},\"total\":{total},\"last_log\":\"{last_log}\"}}",
        percent = progress.percent,
        stage = json_escape(stage),
        speed = json_escape(&progress.speed),
        file = json_escape(&progress.file),
        path = json_escape(&progress.path),
        title = json_escape(&title),
        subtitle = json_escape(&subtitle),
        updated = progress.updated_at.unwrap_or(0),
        age = age.unwrap_or(0),
        pending = queue.pending,
        done = queue.done,
        total = queue.pending + queue.done,
        last_log = json_escape(&last_log),
    )
}

fn build_workers_json(status_file: &Path, now: u64) -> String {
    let mut entries = Vec::new();
    for (slot, path) in progress::progress_files(status_file) {
        let progress = progress::read_progress(&path);
        if progress.path.is_empty() {
            continue;
        }
        let age = progress
            .updated_at
            .map(|updated| now.saturating_sub(updated))
            .unwrap_or(u64::MAX);
        if age > 120 || progress::is_stale_complete(&progress, Some(age)) {
            continue;
        }
        let estimate = progress::read_estimate(&progress::estimate_path_from_progress(&path))
            .filter(|state| state.input == progress.path);
        let input_size = if Path::new(&progress.path).exists() {
            fs::metadata(&progress.path)
                .map(|metadata| metadata.len())
                .unwrap_or(0)
        } else {
            estimate
                .as_ref()
                .map(|state| state.original_size)
                .unwrap_or(0)
        };
        let estimated_size = estimate
            .as_ref()
            .map(|state| state.estimated_size)
            .unwrap_or(0);
        let output_size = current_output_path(&progress)
            .and_then(|path| fs::metadata(path).ok())
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        let eta_seconds = if progress.stage == "convirtiendo" {
            compute_eta_seconds(
                progress.percent,
                &progress.speed,
                probe_duration(Path::new(&progress.path)),
            )
        } else {
            0
        };
        let (title, subtitle) = history::display_title_for_path(&progress.path);
        entries.push(format!(
            "{{\"slot\":{slot},\"percent\":{percent:.1},\"stage\":\"{stage}\",\"speed\":\"{speed}\",\"file\":\"{file}\",\"path\":\"{path}\",\"title\":\"{title}\",\"subtitle\":\"{subtitle}\",\"input_size\":{input_size},\"estimated_size\":{estimated_size},\"output_size\":{output_size},\"eta_seconds\":{eta_seconds},\"updated_at\":{updated},\"age_seconds\":{age}}}",
            percent = progress.percent,
            stage = json_escape(&progress.stage),
            speed = json_escape(&progress.speed),
            file = json_escape(&progress.file),
            path = json_escape(&progress.path),
            title = json_escape(&title),
            subtitle = json_escape(&subtitle),
            updated = progress.updated_at.unwrap_or(0),
        ));
    }
    entries.join(",")
}

fn converter_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.chars().all(|character| character.is_ascii_digit()) {
            continue;
        }
        let comm_path = entry.path().join("comm");
        if let Ok(comm) = fs::read_to_string(comm_path) {
            if comm.trim() == "convert_x265" {
                return true;
            }
        }
    }
    false
}

fn parse_speed(value: &str) -> Option<f64> {
    value
        .trim()
        .trim_end_matches('x')
        .parse::<f64>()
        .ok()
        .filter(|speed| speed.is_finite() && *speed > 0.0)
}

fn compute_eta_seconds(percent: f64, speed_text: &str, duration_secs: Option<f64>) -> u64 {
    let Some(duration) = duration_secs.filter(|value| *value > 0.0) else {
        return 0;
    };
    let Some(speed) = parse_speed(speed_text) else {
        return 0;
    };
    let remaining_percent = (100.0 - percent.clamp(0.0, 100.0)).max(0.0);
    let remaining_media_secs = duration * remaining_percent / 100.0;
    (remaining_media_secs / speed).round().max(0.0) as u64
}

fn probe_duration(path: &Path) -> Option<f64> {
    if !path.is_file() {
        return None;
    }
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    value.parse::<f64>().ok().filter(|duration| *duration > 0.0)
}

fn current_output_path(progress: &Progress) -> Option<PathBuf> {
    let input = Path::new(&progress.path);
    let file_name = input.file_name()?.to_string_lossy().into_owned();
    let stem = Path::new(&file_name)
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    let lower = stem.to_ascii_lowercase();
    let mut base = stem.clone();
    for suffix in [".h264", ".h265", ".x264", ".x265", ".hevc"] {
        if lower.ends_with(suffix) {
            base = stem[..stem.len() - suffix.len()].to_string();
            break;
        }
    }
    let extension = input.extension()?.to_string_lossy();
    let parent = input.parent().unwrap_or_else(|| Path::new(""));
    Some(parent.join(format!("{base}.x265.{extension}")))
}

fn count_queue(root: &Path, exclude: Option<&Path>) -> QueueInfo {
    let mut queue = QueueInfo::default();
    let _ = walk_count(root, &mut queue, exclude);
    queue
}

fn walk_count(dir: &Path, queue: &mut QueueInfo, exclude: Option<&Path>) -> std::io::Result<()> {
    const VIDEO_EXTENSIONS: &[&str] = &[
        "mkv", "avi", "mp4", "mov", "wmv", "flv", "m4v", "webm", "3gp",
    ];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            let dir_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if dir_name != "backup" && dir_name != ".trash" {
                walk_count(&path, queue, exclude)?;
            }
        } else if file_type.is_file() {
            if exclude.is_some_and(|skip| skip == path) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let supported = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| VIDEO_EXTENSIONS.contains(&extension));
            if !supported {
                continue;
            }
            let parts: Vec<&str> = name.rsplitn(3, '.').collect();
            let ext = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if parts.len() == 3 && matches!(parts[1], "x265" | "h265" | "x264") && ext == "mkv" {
                if parts[1] != "x264" {
                    queue.done += 1;
                }
                continue;
            }
            if xattrs::check_xattr_skip(&path) || xattrs::check_xattr_larger(&path) {
                continue;
            }
            if !name.contains(".h264.") && cached_codec(&path) == "hevc" {
                continue;
            }
            queue.pending += 1;
        }
    }
    Ok(())
}

fn tail_log_lines(path: &Path, max_lines: usize) -> Vec<String> {
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let length = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let start = length.saturating_sub(64 * 1024);
    let _ = file.seek(SeekFrom::Start(start));
    let mut buffer = Vec::new();
    let _ = file.read_to_end(&mut buffer);
    let text = String::from_utf8_lossy(&buffer);
    let all_lines: Vec<&str> = text.lines().collect();
    let skip = if start > 0 && all_lines.len() > 1 {
        1
    } else {
        0
    };
    let line_slice = &all_lines[skip..];
    let tail = if line_slice.len() > max_lines {
        &line_slice[line_slice.len() - max_lines..]
    } else {
        line_slice
    };
    tail.iter().map(|line| line.to_string()).collect()
}

fn tail_line(path: &Path) -> String {
    let Ok(contents) = fs::read_to_string(path) else {
        return String::new();
    };
    contents
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .to_string()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn json_escape(value: &str) -> String {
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

const HTML_PAGE: &str = include_str!("status_web.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_json_strings() {
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }

    #[test]
    fn computes_eta_from_percent_and_speed() {
        assert_eq!(compute_eta_seconds(50.0, "10x", Some(1000.0)), 50);
        assert_eq!(compute_eta_seconds(25.0, "2.5x", Some(1000.0)), 300);
        assert_eq!(compute_eta_seconds(100.0, "10x", Some(1000.0)), 0);
        assert_eq!(compute_eta_seconds(50.0, "?", Some(1000.0)), 0);
        assert_eq!(compute_eta_seconds(50.0, "10x", None), 0);
    }

    #[test]
    fn tails_only_requested_log_lines() {
        let path = std::env::temp_dir().join(format!(
            "x265-logs-test-{}-{}.log",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let content = (0..10)
            .map(|index| format!("line-{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&path, content).unwrap();
        let lines = tail_log_lines(&path, 3);
        assert_eq!(lines, vec!["line-7", "line-8", "line-9"]);
        let _ = fs::remove_file(path);
    }
}
