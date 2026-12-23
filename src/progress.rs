use crate::config::Config;
use crate::logging;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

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
        .args(["-progress", "pipe:1", "-nostats"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|error| format!("Could not execute ffmpeg: {error}"))?;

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
    let file_name = cfg
        .log_file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "x265_convert_script.log".to_string());
    let path = cfg.log_file.with_file_name(format!("{file_name}.progress"));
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
    fn parses_microseconds() {
        assert_eq!(parse_out_time_us("1500000"), Some(1.5));
        assert_eq!(parse_out_time_us("bad"), None);
    }

    #[test]
    fn parses_hms_time() {
        assert_eq!(parse_time_string("00:01:02.500000"), Some(62.5));
        assert_eq!(parse_time_string("01:00:00.000000"), Some(3600.0));
    }
}
