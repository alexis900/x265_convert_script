use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Default)]
struct Progress {
    percent: f64,
    stage: String,
    speed: String,
    file: String,
    path: String,
    updated_at: Option<u64>,
}

#[derive(Default)]
struct QueueInfo {
    pending: usize,
    done: usize,
}

struct Options {
    bind: String,
    watch_dir: PathBuf,
    status_file: PathBuf,
    converter_log: PathBuf,
}

fn main() {
    let options = parse_options();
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
                let watch = options.watch_dir.clone();
                let status = options.status_file.clone();
                let log = options.converter_log.clone();
                std::thread::spawn(move || {
                    let _ = handle_connection(stream, &watch, &status, &log);
                });
            }
            Err(error) => eprintln!("Connection error: {error}"),
        }
    }
}

fn parse_options() -> Options {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let mut options = Options {
        bind: env::var("X265_STATUS_BIND").unwrap_or_else(|_| "0.0.0.0:8099".to_string()),
        watch_dir: env::var("X265_WATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from("/mnt/4TB/Multimedia/Series/La que se avecina (2007)")
            }),
        status_file: env::var("X265_PROGRESS_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".log/x265_convert_script.log.progress")),
        converter_log: env::var("X265_CONVERTER_LOG")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(&home).join(".cache/x265_convert/converter-watcher.log")
            }),
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => {
                if let Some(value) = args.next() {
                    options.bind = value;
                }
            }
            "--watch-dir" => {
                if let Some(value) = args.next() {
                    options.watch_dir = PathBuf::from(value);
                }
            }
            "--status-file" => {
                if let Some(value) = args.next() {
                    options.status_file = PathBuf::from(value);
                }
            }
            "--converter-log" => {
                if let Some(value) = args.next() {
                    options.converter_log = PathBuf::from(value);
                }
            }
            _ => {}
        }
    }
    options
}

fn handle_connection(
    mut stream: TcpStream,
    watch_dir: &Path,
    status_file: &Path,
    converter_log: &Path,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buffer = [0u8; 8192];
    let read = stream.read(&mut buffer).unwrap_or(0);
    let request = String::from_utf8_lossy(&buffer[..read]);
    let first_line = request.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let (content_type, body) = if method == "GET" && (path == "/status" || path == "/api/status") {
        (
            "application/json; charset=utf-8",
            build_json(watch_dir, status_file, converter_log),
        )
    } else if method == "GET" && path == "/" {
        ("text/html; charset=utf-8", HTML_PAGE.to_string())
    } else {
        let not_found = r#"{"error":"not found"}"#;
        write_response(&mut stream, "404 Not Found", "application/json", not_found)?;
        return Ok(());
    };

    write_response(&mut stream, "200 OK", content_type, &body)
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

fn build_json(watch_dir: &Path, status_file: &Path, converter_log: &Path) -> String {
    let progress = read_progress(status_file);
    let running = converter_running();
    let exclude_output =
        if running && !progress.path.is_empty() && Path::new(&progress.path).exists() {
            current_output_path(&progress)
        } else {
            None
        };
    let queue = count_queue(watch_dir, exclude_output.as_deref());
    let last_log = tail_line(converter_log);
    let now = unix_now();
    let age = progress
        .updated_at
        .map(|updated| now.saturating_sub(updated));
    let status = if running { "running" } else { "idle" };
    let stage = if running {
        progress.stage.as_str()
    } else {
        "idle"
    };

    format!(
        "{{\"running\":{running},\"status\":\"{status}\",\"percent\":{percent:.1},\"stage\":\"{stage}\",\"speed\":\"{speed}\",\"file\":\"{file}\",\"path\":\"{path}\",\"updated_at\":{updated},\"age_seconds\":{age},\"pending\":{pending},\"done\":{done},\"total\":{total},\"last_log\":\"{last_log}\"}}",
        percent = progress.percent,
        stage = json_escape(stage),
        speed = json_escape(&progress.speed),
        file = json_escape(&progress.file),
        path = json_escape(&progress.path),
        updated = progress.updated_at.unwrap_or(0),
        age = age.unwrap_or(0),
        pending = queue.pending,
        done = queue.done,
        total = queue.pending + queue.done,
        last_log = json_escape(&last_log),
    )
}

fn read_progress(path: &Path) -> Progress {
    let Ok(contents) = fs::read_to_string(path) else {
        return Progress::default();
    };
    let updated_at = fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs());
    let line = contents.lines().next().unwrap_or("").trim();
    let Some(percent_end) = line.find('%') else {
        return Progress {
            updated_at,
            ..Progress::default()
        };
    };
    let percent = line[..percent_end].trim().parse::<f64>().unwrap_or(0.0);
    let rest = line[percent_end + 1..].trim();
    let (label, suffix) = match rest.rsplit_once(" (") {
        Some((left, right)) => match right.strip_suffix(')') {
            Some(suffix) => (left.trim(), Some(suffix)),
            None => (rest, None),
        },
        None => (rest, None),
    };
    let (stage, speed) = match suffix {
        Some(value) if value.starts_with("speed=") => (
            "convirtiendo".to_string(),
            value.trim_start_matches("speed=").to_string(),
        ),
        Some(value) => (value.to_string(), String::new()),
        None => ("convirtiendo".to_string(), String::new()),
    };
    let file = Path::new(label)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| label.to_string());
    Progress {
        percent,
        stage,
        speed,
        file,
        path: label.to_string(),
        updated_at,
    }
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
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            walk_count(&path, queue, exclude)?;
        } else if file_type.is_file() {
            if exclude.is_some_and(|skip| skip == path) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".h264.mkv") {
                queue.pending += 1;
            } else if name.ends_with(".x265.mkv") {
                queue.done += 1;
            }
        }
    }
    Ok(())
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
    fn parses_conversion_progress() {
        let path =
            std::env::temp_dir().join(format!("x265-progress-test-{}.txt", std::process::id()));
        fs::write(&path, "42% /videos/17x01.h264.mkv (speed=1.24x)\n").unwrap();
        let progress = read_progress(&path);
        assert_eq!(progress.percent, 42.0);
        assert_eq!(progress.stage, "convirtiendo");
        assert_eq!(progress.speed, "1.24x");
        assert_eq!(progress.file, "17x01.h264.mkv");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn parses_estimation_progress_with_parentheses_in_path() {
        let path =
            std::env::temp_dir().join(format!("x265-progress-test-est-{}.txt", std::process::id()));
        fs::write(
            &path,
            "20% /mnt/4TB/La que se avecina (2007)/17x01.h264.mkv (estimating part 1/5)\n",
        )
        .unwrap();
        let progress = read_progress(&path);
        assert_eq!(progress.percent, 20.0);
        assert_eq!(progress.stage, "estimating part 1/5");
        assert_eq!(progress.file, "17x01.h264.mkv");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn escapes_json_strings() {
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }
}
