//! Live progress, estimate snapshots and per-worker state files.

use crate::config::Config;
use crate::logging;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default)]
/// Persisted original/estimated sizes for a conversion.
pub struct EstimateState {
    pub original_size: u64,
    pub estimated_size: u64,
    pub input: String,
}

#[derive(Debug, Clone, Default)]
/// Parsed progress snapshot for one worker.
pub struct Progress {
    pub percent: f64,
    pub stage: String,
    pub speed: String,
    pub file: String,
    pub path: String,
    pub updated_at: Option<u64>,
}

/// Progress file path for the worker slot in config.
pub fn progress_path_from_log_file(cfg: &Config) -> PathBuf {
    let file_name = cfg
        .log_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log".to_string());
    let path_name = if cfg.worker_slot == 0 {
        format!("{file_name}.progress")
    } else {
        format!("{file_name}.progress.{}", cfg.worker_slot)
    };
    cfg.log_file.with_file_name(path_name)
}

/// List main and numbered worker progress files in slot order.
pub fn progress_files(main_progress_file: &Path) -> Vec<(usize, PathBuf)> {
    let mut result = Vec::new();
    if main_progress_file.is_file() {
        result.push((0, main_progress_file.to_path_buf()));
    }
    let Some(parent) = main_progress_file.parent() else {
        return result;
    };
    let Some(main_name) = main_progress_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return result;
    };
    let prefix = format!("{main_name}.");
    let mut workers = Vec::new();
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Some(slot) = name.strip_prefix(&prefix).and_then(|suffix| {
                if suffix.is_empty() || !suffix.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                suffix.parse::<usize>().ok()
            }) else {
                continue;
            };
            if slot == 0 || !entry.path().is_file() {
                continue;
            }
            workers.push((slot, entry.path()));
        }
    }
    workers.sort_by_key(|(slot, _)| *slot);
    result.extend(workers);
    result
}

/// Pick the most recently modified progress file (main or worker slot).
pub fn latest_progress_file(main_progress_file: &Path) -> PathBuf {
    let files = progress_files(main_progress_file);
    if files.is_empty() {
        return main_progress_file.to_path_buf();
    }
    let mut best = main_progress_file.to_path_buf();
    let mut best_time = None;
    for (_slot, path) in files {
        let modified = fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best_time.is_none_or(|current| modified > current) {
            best = path;
            best_time = Some(modified);
        }
    }
    best
}

/// Parse a progress line into percent, stage, speed and path.
pub fn read_progress(path: &Path) -> Progress {
    let Ok(contents) = fs::read_to_string(path) else {
        return Progress::default();
    };
    let updated_at = fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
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

/// Estimate file path corresponding to a log file.
pub fn estimate_path_from_log_file(log_file: &Path) -> PathBuf {
    let file_name = log_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log".to_string());
    log_file.with_file_name(format!("{file_name}.estimate"))
}

/// Estimate file path for a specific worker slot.
pub fn estimate_path_for_log_file(log_file: &Path, worker_slot: usize) -> PathBuf {
    let file_name = log_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log".to_string());
    if worker_slot == 0 {
        log_file.with_file_name(format!("{file_name}.estimate"))
    } else {
        log_file.with_file_name(format!("{file_name}.estimate.{worker_slot}"))
    }
}

/// Estimate file path corresponding to a progress file.
pub fn estimate_path_from_progress(progress_file: &Path) -> PathBuf {
    let file_name = progress_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log.progress".to_string());
    if let Some(index) = file_name.find(".progress") {
        let base = &file_name[..index];
        let suffix = &file_name[index + ".progress".len()..];
        progress_file.with_file_name(format!("{base}.estimate{suffix}"))
    } else {
        progress_file.with_file_name(format!("{file_name}.estimate"))
    }
}

/// Write an initial zero estimate for an input file.
pub fn reset_estimate(cfg: &Config, input: &Path, original_size: u64) {
    write_estimate(cfg, original_size, 0, input);
}

/// Persist original and estimated sizes for an input file.
pub fn set_estimate(cfg: &Config, input: &Path, original_size: u64, estimated_size: u64) {
    write_estimate(cfg, original_size, estimated_size, input);
}

fn write_estimate(cfg: &Config, original_size: u64, estimated_size: u64, input: &Path) {
    let path = estimate_path_for_log_file(&cfg.log_file, cfg.worker_slot);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let input = input.to_string_lossy().replace(['\t', '\n', '\r'], " ");
    let _ = fs::write(
        path,
        format!("{original_size}\t{estimated_size}\t{input}\n"),
    );
}

/// Read a persisted estimate snapshot, if valid.
pub fn read_estimate(path: &Path) -> Option<EstimateState> {
    let contents = fs::read_to_string(path).ok()?;
    let line = contents.lines().next()?;
    let parts: Vec<&str> = line.splitn(3, '\t').collect();
    if parts.len() != 3 {
        return None;
    }
    Some(EstimateState {
        original_size: parts[0].parse().ok()?,
        estimated_size: parts[1].parse().ok()?,
        input: parts[2].to_string(),
    })
}

/// Run ffmpeg reading -progress output and updating live progress files.
pub fn run_ffmpeg_with_progress(
    args: &[OsString],
    cfg: &Config,
    total_duration: Option<f64>,
    label: &Path,
) -> Result<(), String> {
    if let Some(parent) = cfg.ffmpeg_log_file.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&cfg.ffmpeg_log_file)
        .map_err(|error| {
            format!(
                "Could not open ffmpeg log {}: {error}",
                cfg.ffmpeg_log_file.display()
            )
        })?;
    let stderr = log
        .try_clone()
        .map_err(|error| format!("Could not clone ffmpeg log handle: {error}"))?;

    let mut child = Command::new("ffmpeg")
        .args(["-progress", "pipe:1", "-nostats", "-loglevel"])
        .arg(&cfg.ffmpeg_log_level)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|error| format!("Could not execute ffmpeg: {error}"))?;
    let child_pid = child.id();
    crate::signals::set_child(child_pid);
    let _cpu_monitor = crate::cpu::CpuMonitor::start(child_pid, cfg.max_cpu_percent);

    let label_text = label.display().to_string();
    let mut last_reported_percent: i32 = -1;
    let mut speed = String::new();
    if let Some(duration) = total_duration {
        if duration > 0.0 {
            report_progress(0.0, "", &label_text, cfg);
            last_reported_percent = 0;
        }
    }

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        let mut current_time: Option<f64> = None;
        for line in reader.lines().map_while(Result::ok) {
            if crate::signals::triggered().is_some() {
                let _ = child.kill();
                break;
            }
            if let Some(value) = line.strip_prefix("out_time_us=") {
                current_time = parse_out_time_us(value);
            } else if let Some(value) = line.strip_prefix("out_time=") {
                if let Some(parsed) = parse_time_string(value) {
                    current_time = Some(parsed);
                }
            } else if let Some(value) = line.strip_prefix("speed=") {
                speed = value.trim().to_string();
            } else if line.starts_with("progress=") {
                if let (Some(duration), Some(elapsed)) = (total_duration, current_time) {
                    if duration > 0.0 {
                        let percent = (elapsed / duration * 100.0).clamp(0.0, 100.0);
                        let whole = percent.floor() as i32;
                        if whole >= last_reported_percent + 5
                            || (whole >= 100 && last_reported_percent < 100)
                        {
                            log_progress(percent, &speed, &label_text);
                            last_reported_percent = whole;
                        }
                        let speed_text = if speed.is_empty() { "?" } else { &speed };
                        write_progress_state(
                            cfg,
                            &format!("{percent:.1}% {label_text} (speed={speed_text})"),
                        );
                    }
                }
            }
        }
    }

    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for ffmpeg: {error}"))?;
    crate::signals::clear_child();
    if let Some(signal) = crate::signals::triggered() {
        return Err(crate::signals::message(signal));
    }
    if status.success() {
        if let Some(duration) = total_duration {
            if duration > 0.0 && last_reported_percent < 100 {
                report_progress(100.0, &speed, &label_text, cfg);
            }
        }
        Ok(())
    } else {
        Err(format!(
            "ffmpeg exited with status {}",
            status.code().unwrap_or(-1)
        ))
    }
}

/// Remove the progress file for this worker (used when no conversion is active).
pub fn clear_progress(cfg: &Config) {
    let path = progress_path_from_log_file(cfg);
    let _ = fs::remove_file(path);
}

/// True when a progress snapshot reports 100% but has stopped updating.
pub fn is_stale_complete(progress: &Progress, age_seconds: Option<u64>) -> bool {
    progress.percent >= 100.0 && age_seconds.unwrap_or(0) > 10
}

/// Publish a non-ffmpeg stage (for example estimation) to progress files.
pub fn report_stage(cfg: &Config, percent: f64, label: &str, stage: &str) {
    let rounded = percent.round().clamp(0.0, 100.0) as i32;
    logging::info(format!("Progress: {rounded}% ({stage}) {label}"));
    write_progress_state(cfg, &format!("{rounded}% {label} ({stage})"));
}

fn log_progress(percent: f64, speed: &str, label: &str) {
    let rounded = percent.round() as i32;
    let speed_text = if speed.is_empty() { "?" } else { speed };
    logging::info(format!("Progress: {rounded}% (speed={speed_text}) {label}"));
}

fn report_progress(percent: f64, speed: &str, label: &str, cfg: &Config) {
    log_progress(percent, speed, label);
    let rounded = percent.round() as i32;
    let speed_text = if speed.is_empty() { "?" } else { speed };
    write_progress_state(cfg, &format!("{rounded}% {label} (speed={speed_text})"));
}

fn write_progress_state(cfg: &Config, line: &str) {
    let path = progress_path_from_log_file(cfg);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, format!("{line}\n"));
}

fn parse_out_time_us(value: &str) -> Option<f64> {
    let micros = value.trim().parse::<f64>().ok()?;
    Some(micros / 1_000_000.0)
}

fn parse_time_string(value: &str) -> Option<f64> {
    let value = value.trim();
    let mut parts = value.split(':');
    let hours = parts.next()?.parse::<f64>().ok()?;
    let minutes = parts.next()?.parse::<f64>().ok()?;
    let seconds = parts.next()?.parse::<f64>().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_stale_complete_progress() {
        let mut progress = Progress {
            percent: 100.0,
            ..Progress::default()
        };
        assert!(is_stale_complete(&progress, Some(11)));
        assert!(!is_stale_complete(&progress, Some(5)));
        progress.percent = 80.0;
        assert!(!is_stale_complete(&progress, Some(500)));
    }

    #[test]
    fn parses_progress_lines() {
        let dir = std::env::temp_dir().join(format!(
            "x265-progress-parse-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("progress");
        fs::write(&path, "42% /videos/17x01.h264.mkv (speed=1.24x)\n").unwrap();
        let progress = read_progress(&path);
        assert_eq!(progress.percent, 42.0);
        assert_eq!(progress.stage, "convirtiendo");
        assert_eq!(progress.speed, "1.24x");
        assert_eq!(progress.file, "17x01.h264.mkv");
        fs::write(
            &path,
            "20% /mnt/4TB/La que se avecina (2007)/17x01.h264.mkv (estimating part 1/5)\n",
        )
        .unwrap();
        let progress = read_progress(&path);
        assert_eq!(progress.percent, 20.0);
        assert_eq!(progress.stage, "estimating part 1/5");
        assert_eq!(progress.file, "17x01.h264.mkv");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn handles_worker_progress_suffixes() {
        let dir = std::env::temp_dir().join(format!(
            "x265-progress-worker-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.log.progress");
        let worker = dir.join("main.log.progress.1");
        fs::write(&main, "10% /a.mkv (speed=1x)\n").unwrap();
        fs::write(&worker, "20% /b.mkv (speed=2x)\n").unwrap();
        let older = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let newer = older + std::time::Duration::from_secs(10);
        let times = |path: &Path, modified: std::time::SystemTime| {
            let file = fs::OpenOptions::new().write(true).open(path).unwrap();
            file.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(modified)
                    .set_modified(modified),
            )
            .unwrap();
        };
        times(&main, older);
        times(&worker, newer);
        assert_eq!(
            estimate_path_from_progress(&worker),
            dir.join("main.log.estimate.1")
        );
        assert_eq!(latest_progress_file(&main), worker.clone());
        times(&main, newer);
        times(&worker, older);
        assert_eq!(latest_progress_file(&main), main.clone());
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.log_file = dir.join("main.log");
        cfg.worker_slot = 2;
        assert_eq!(
            progress_path_from_log_file(&cfg),
            dir.join("main.log.progress.2")
        );
        assert_eq!(
            estimate_path_for_log_file(&cfg.log_file, cfg.worker_slot),
            dir.join("main.log.estimate.2")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_all_worker_progress_files_in_slot_order() {
        let dir = std::env::temp_dir().join(format!(
            "x265-progress-slots-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.log.progress");
        let slot2 = dir.join("main.log.progress.2");
        let slot1 = dir.join("main.log.progress.1");
        fs::write(&main, "10% /a.mkv (speed=1x)\n").unwrap();
        fs::write(&slot2, "20% /b.mkv (speed=2x)\n").unwrap();
        fs::write(&slot1, "30% /c.mkv (speed=3x)\n").unwrap();
        fs::write(dir.join("main.log.progress.bak"), "ignored").unwrap();
        fs::write(dir.join("main.log.progress.99.extra"), "ignored").unwrap();
        let files = progress_files(&main);
        assert_eq!(files, vec![(0, main.clone()), (1, slot1), (2, slot2),]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_microseconds() {
        assert_eq!(parse_out_time_us("1500000"), Some(1.5));
        assert_eq!(parse_out_time_us("bad"), None);
    }

    #[test]
    fn parses_hms_time() {
        assert_eq!(parse_time_string("00:01:02.500000"), Some(62.5));
        assert_eq!(parse_time_string("01:00:00.000000"), Some(3600.0));
    }

    #[test]
    fn estimate_state_roundtrip_and_paths() {
        let dir = std::env::temp_dir().join(format!(
            "x265-estimate-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let log_file = dir.join("main.log");
        let progress_file = dir.join("main.log.progress");
        assert_eq!(
            estimate_path_from_log_file(&log_file),
            dir.join("main.log.estimate")
        );
        assert_eq!(
            estimate_path_from_progress(&progress_file),
            dir.join("main.log.estimate")
        );
        let input = dir.join("input.h264.mkv");
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.log_file = log_file;
        reset_estimate(&cfg, &input, 1000);
        let state = read_estimate(&estimate_path_from_log_file(&cfg.log_file)).unwrap();
        assert_eq!(state.original_size, 1000);
        assert_eq!(state.estimated_size, 0);
        set_estimate(&cfg, &input, 1000, 600);
        let state = read_estimate(&estimate_path_from_log_file(&cfg.log_file)).unwrap();
        assert_eq!(state.original_size, 1000);
        assert_eq!(state.estimated_size, 600);
        assert_eq!(state.input, input.to_string_lossy());
        fs::remove_dir_all(dir).unwrap();
    }
}
