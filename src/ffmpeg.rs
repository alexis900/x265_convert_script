use crate::config::Config;
use crate::logging;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn detect_codec(path: &Path) -> String {
    let output = ffprobe_output(&[
        "-v".into(),
        "error".into(),
        "-select_streams".into(),
        "v:0".into(),
        "-show_entries".into(),
        "stream=codec_name".into(),
        "-of".into(),
        "csv=p=0".into(),
        path.as_os_str().to_os_string(),
    ]);
    output.lines().next().unwrap_or("").trim().to_string()
}

pub fn subtitle_codecs(path: &Path) -> Vec<String> {
    let output = ffprobe_output(&[
        "-v".into(),
        "error".into(),
        "-select_streams".into(),
        "s".into(),
        "-show_entries".into(),
        "stream=codec_name".into(),
        "-of".into(),
        "csv=p=0".into(),
        path.as_os_str().to_os_string(),
    ]);
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub fn has_valid_subtitles(path: &Path) -> bool {
    let codecs = subtitle_codecs(path);
    if codecs.is_empty() {
        return false;
    }
    codecs
        .iter()
        .all(|codec| matches!(codec.as_str(), "srt" | "subrip" | "ass" | "ssa"))
}

pub fn probe_duration(path: &Path) -> Option<f64> {
    let output = ffprobe_output(&[
        "-v".into(),
        "error".into(),
        "-show_entries".into(),
        "format=duration".into(),
        "-of".into(),
        "csv=p=0".into(),
        path.as_os_str().to_os_string(),
    ]);
    let value = output.trim();
    if value.is_empty() || value == "N/A" {
        return None;
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|duration| duration.is_finite())
}

fn ffprobe_output(args: &[OsString]) -> String {
    match Command::new("ffprobe").args(args).output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

pub fn run_ffmpeg(args: &[OsString], cfg: &Config) -> Result<(), String> {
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

    let status = Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr))
        .status()
        .map_err(|error| format!("Could not execute ffmpeg: {error}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "ffmpeg exited with status {}",
            status.code().unwrap_or(-1)
        ))
    }
}

pub fn verify_quality(input: &Path, output: &Path, cfg: &Config) -> bool {
    logging::info(format!(
        "Verifying quality of converted file: {}",
        output.display()
    ));

    let empty = fs::metadata(output)
        .map(|meta| meta.len() == 0)
        .unwrap_or(true);
    if empty {
        logging::error(format!(
            "Converted file is missing or empty: {}",
            output.display()
        ));
        return false;
    }

    let Some(original_duration) = probe_duration(input) else {
        logging::error("Could not get duration for quality check.");
        return false;
    };
    let Some(converted_duration) = probe_duration(output) else {
        logging::error("Could not get duration for quality check.");
        return false;
    };

    if (original_duration - converted_duration).abs() >= 0.5 {
        logging::warning("Duration differs by more than 0.5 s.");
        return false;
    }

    if detect_codec(output).is_empty() {
        logging::error(format!(
            "Could not detect a video stream in: {}",
            output.display()
        ));
        return false;
    }

    let _ = cfg;
    logging::info("Duration matches within tolerance (0.5 s).");
    true
}

pub fn video_convert(
    input: &Path,
    output: &Path,
    video_codec: &str,
    subtitle_codec: &str,
    audio_codec: &str,
    cfg: &Config,
) -> Result<(), String> {
    logging::info(format!("Preparing to convert video: {}", input.display()));

    if !input.is_file() {
        logging::error(format!("Input file does not exist: {}", input.display()));
        return Err(format!("Input file does not exist: {}", input.display()));
    }
    if video_codec.is_empty() {
        logging::error("No video codec specified for conversion.");
        return Err("No video codec specified for conversion.".to_string());
    }
    if audio_codec.is_empty() {
        logging::error("No audio codec specified for conversion.");
        return Err("No audio codec specified for conversion.".to_string());
    }

    let mut args: Vec<OsString> = vec![
        "-y".into(),
        "-nostdin".into(),
        "-i".into(),
        input.as_os_str().to_os_string(),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "0:a?".into(),
        "-map_metadata".into(),
        "0".into(),
        "-map_chapters".into(),
        "0".into(),
    ];

    let subtitles = subtitle_codecs(input);
    if !subtitles.is_empty() {
        if !subtitle_codec.is_empty() && has_valid_subtitles(input) {
            logging::info(format!(
                "Starting conversion with text subtitles for: {}",
                input.display()
            ));
            args.extend([
                "-map".into(),
                "0:s?".into(),
                "-c:s".into(),
                subtitle_codec.into(),
            ]);
        } else {
            logging::info(format!(
                "Starting conversion with copied subtitles for: {}",
                input.display()
            ));
            args.extend(["-map".into(), "0:s?".into(), "-c:s".into(), "copy".into()]);
        }
    } else {
        logging::info(format!(
            "Starting conversion without subtitles for: {}",
            input.display()
        ));
        args.push("-sn".into());
    }

    args.extend([
        "-c:v".into(),
        video_codec.into(),
        "-preset".into(),
        cfg.preset.clone().into(),
        "-crf".into(),
        cfg.crf.clone().into(),
        "-c:a".into(),
        audio_codec.into(),
        output.as_os_str().to_os_string(),
    ]);

    let duration = probe_duration(input);
    if crate::progress::run_ffmpeg_with_progress(&args, cfg, duration, input).is_ok() {
        logging::info(format!("Conversion successful: {}", output.display()));
        Ok(())
    } else {
        logging::error(format!("Conversion failed for: {}", input.display()));
        Err(format!("Conversion failed for: {}", input.display()))
    }
}

pub fn estimate_video_size(input: &Path, cfg: &Config) -> Result<u64, String> {
    if !input.is_file() {
        let message = format!("Input file does not exist: {}", input.display());
        logging::log_err(logging::LogLevel::Error, &message);
        return Err(message);
    }

    let duration_str = ffprobe_output(&[
        "-v".into(),
        "error".into(),
        "-show_entries".into(),
        "format=duration".into(),
        "-of".into(),
        "csv=p=0".into(),
        input.as_os_str().to_os_string(),
    ]);
    let duration_str = duration_str.trim();
    let total_duration = if !duration_str.is_empty()
        && duration_str
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        && duration_str
            .chars()
            .any(|character| character.is_ascii_digit())
    {
        duration_str
            .split('.')
            .next()
            .and_then(|integer| integer.parse::<u64>().ok())
            .unwrap_or(0)
    } else {
        0
    };

    if total_duration == 0 {
        let message = format!(
            "Invalid total duration for {}. Cannot estimate size.",
            input.display()
        );
        logging::log_err(logging::LogLevel::Error, &message);
        return Err(message);
    }

    let temp_dir = TempDir::new().map_err(|error| {
        logging::log_err(
            logging::LogLevel::Error,
            format!("Could not create temporary directory for estimation: {error}"),
        );
        error
    })?;

    logging::log_err(
        logging::LogLevel::Info,
        format!("Estimating size for: {}", input.display()),
    );

    let part_duration: u64 = 5;
    let max_parts: u64 = 5;
    let mut total_size: u64 = 0;
    let mut sampled_duration: u64 = 0;
    let mut start: u64 = 0;
    let mut index: u64 = 0;

    while index < max_parts && start < total_duration {
        let duration = (total_duration - start).min(part_duration);
        if duration == 0 {
            break;
        }
        let tmp_output = temp_dir.path.join(format!("part_{index}.mkv"));
        logging::log_err(
            logging::LogLevel::Debug,
            format!("Processing part {index} of file {}", input.display()),
        );
        let stage_percent = ((index + 1) as f64 / max_parts as f64) * 100.0;
        crate::progress::report_stage(
            cfg,
            stage_percent,
            &input.display().to_string(),
            &format!("estimating part {}/{}", index + 1, max_parts),
        );

        let args: Vec<OsString> = vec![
            "-y".into(),
            "-nostdin".into(),
            "-ss".into(),
            start.to_string().into(),
            "-i".into(),
            input.as_os_str().to_os_string(),
            "-t".into(),
            duration.to_string().into(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a?".into(),
            "-c:v".into(),
            cfg.video_codec.clone().into(),
            "-preset".into(),
            cfg.preset.clone().into(),
            "-crf".into(),
            cfg.crf.clone().into(),
            "-c:a".into(),
            cfg.audio_codec.clone().into(),
            "-sn".into(),
            "-f".into(),
            "matroska".into(),
            tmp_output.as_os_str().to_os_string(),
        ];

        if let Err(error) = run_ffmpeg(&args, cfg) {
            let tail = tail_file(&cfg.ffmpeg_log_file, 20);
            logging::log_err(
                logging::LogLevel::Error,
                format!(
                    "Error converting part {index} of file {}. FFmpeg output: {tail} ({error})",
                    input.display()
                ),
            );
            return Err(error);
        }

        let Ok(metadata) = fs::metadata(&tmp_output) else {
            let message = format!("Could not create temporary file {}", tmp_output.display());
            logging::log_err(logging::LogLevel::Error, &message);
            return Err(message);
        };
        total_size = total_size.saturating_add(metadata.len());
        sampled_duration = sampled_duration.saturating_add(duration);
        logging::log_err(
            logging::LogLevel::Debug,
            format!("Part {index} processed, size: {}", human_size(total_size)),
        );

        start += part_duration;
        index += 1;
    }

    if sampled_duration == 0 {
        let message = format!("Could not sample any segment of {}.", input.display());
        logging::log_err(logging::LogLevel::Error, &message);
        return Err(message);
    }

    let estimated = total_size
        .saturating_mul(total_duration)
        .checked_div(sampled_duration)
        .unwrap_or(0);
    logging::log_err(
        logging::LogLevel::Info,
        format!(
            "Total estimated size for {}: {}",
            input.display(),
            human_size(estimated)
        ),
    );
    Ok(estimated)
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    if bytes < 1024 {
        return format!("{bytes}");
    }
    let mut value = bytes as f64;
    let mut unit_index = 0;
    while value >= 1024.0 && unit_index + 1 < UNITS.len() {
        value /= 1024.0;
        unit_index += 1;
    }
    if value < 10.0 {
        format!("{value:.1}{}", UNITS[unit_index])
    } else {
        format!("{value:.0}{}", UNITS[unit_index])
    }
}

fn tail_file(path: &Path, max_lines: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Result<Self, String> {
        let root = std::env::temp_dir();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!("x265_estimate.{}.{}.{}", std::process::id(), counter, nonce);
        let path = root.join(name);
        fs::create_dir(&path).map_err(|error| error.to_string())?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[allow(dead_code)]
pub fn append_log_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}
