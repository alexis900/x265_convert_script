//! ffprobe inspection and ffmpeg conversion/remux orchestration.

use crate::config::Config;
use crate::logging;
use crate::media_util::{human_size, tail_file, TempDir};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Detect the first video stream codec name with ffprobe.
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

/// Return codec names for all subtitle streams.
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

/// Return true when all subtitle streams are text formats that can be transcoded.
pub fn has_valid_subtitles(path: &Path) -> bool {
    let codecs = subtitle_codecs(path);
    if codecs.is_empty() {
        return false;
    }
    codecs.iter().all(|codec| {
        matches!(
            codec.as_str(),
            "srt" | "subrip" | "ass" | "ssa" | "mov_text" | "webvtt"
        )
    })
}

/// Probe the container duration in seconds with ffprobe.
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

fn append_video_quality_args(args: &mut Vec<OsString>, cfg: &Config, video_codec: &str) {
    if !cfg.quality_args.is_empty() && video_codec == cfg.video_codec {
        args.extend(cfg.quality_args.iter().map(Into::into));
    } else {
        args.extend([
            "-preset".into(),
            cfg.preset.clone().into(),
            "-crf".into(),
            cfg.crf.clone().into(),
        ]);
    }
}

/// Run ffmpeg with logging, signal forwarding and optional CPU throttling.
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

    let mut child = Command::new("ffmpeg")
        .args(["-loglevel"])
        .arg(&cfg.ffmpeg_log_level)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|error| format!("Could not execute ffmpeg: {error}"))?;
    let pid = child.id();
    crate::signals::set_child(pid);
    let _cpu_monitor = crate::cpu::CpuMonitor::start(pid, cfg.max_cpu_percent);
    loop {
        if let Some(signal) = crate::signals::triggered() {
            let _ = child.kill();
            let _ = child.wait();
            crate::signals::clear_child();
            return Err(crate::signals::message(signal));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                crate::signals::clear_child();
                if status.success() {
                    return Ok(());
                }
                return Err(format!(
                    "ffmpeg exited with status {}",
                    status.code().unwrap_or(-1)
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                crate::signals::clear_child();
                return Err(format!("Could not wait for ffmpeg: {error}"));
            }
        }
    }
}

/// Verify non-empty output, duration tolerance and presence of a video stream.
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

/// Build and run the ffmpeg conversion command with subtitle/format options.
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
    ];
    if cfg.audio_order.is_empty() && !cfg.audio_exclude_latin {
        args.extend(["-map".into(), "0:a?".into()]);
    } else {
        let ordered = crate::audio::order_audio_streams(
            &crate::audio::audio_streams(input),
            &cfg.audio_order,
            cfg.audio_exclude_latin,
        );
        if ordered.is_empty() {
            args.extend(["-map".into(), "0:a?".into()]);
        } else {
            for stream in ordered {
                args.push("-map".into());
                args.push(format!("0:{}", stream.index).into());
            }
        }
    }
    args.extend([
        "-map_metadata".into(),
        "0".into(),
        "-map_chapters".into(),
        "0".into(),
    ]);

    let subtitles = subtitle_codecs(input);
    if !subtitles.is_empty() {
        let filtered_languages =
            !cfg.subtitle_include_langs.is_empty() || !cfg.subtitle_exclude_langs.is_empty();
        let selected = if filtered_languages {
            crate::subtitles::select_subtitle_streams(
                &crate::subtitles::subtitle_streams(input),
                &cfg.subtitle_include_langs,
                &cfg.subtitle_exclude_langs,
            )
        } else {
            Vec::new()
        };
        if filtered_languages && selected.is_empty() {
            logging::info(format!(
                "No subtitle streams match configured languages for: {}",
                input.display()
            ));
            args.push("-sn".into());
        } else {
            let transcode = !subtitle_codec.is_empty() && has_valid_subtitles(input);
            if transcode {
                logging::info(format!(
                    "Starting conversion with text subtitles for: {}",
                    input.display()
                ));
            } else {
                logging::info(format!(
                    "Starting conversion with copied subtitles for: {}",
                    input.display()
                ));
            }
            if filtered_languages {
                for stream in &selected {
                    args.push("-map".into());
                    args.push(format!("0:{}", stream.index).into());
                }
            } else {
                args.extend(["-map".into(), "0:s?".into()]);
            }
            args.extend([
                "-c:s".into(),
                if transcode {
                    subtitle_codec.into()
                } else {
                    "copy".into()
                },
            ]);
        }
    } else {
        logging::info(format!(
            "Starting conversion without subtitles for: {}",
            input.display()
        ));
        args.push("-sn".into());
    }

    args.extend(["-c:v".into(), video_codec.into()]);
    append_video_quality_args(&mut args, cfg, video_codec);
    args.extend(["-map".into(), "0:t?".into(), "-c:t".into(), "copy".into()]);
    if !cfg.tune.is_empty() && cfg.quality_args.is_empty() {
        args.extend(["-tune".into(), cfg.tune.clone().into()]);
    }
    if !cfg.pix_fmt.is_empty() {
        args.extend(["-pix_fmt".into(), cfg.pix_fmt.clone().into()]);
    }
    args.extend(["-c:a".into(), audio_codec.into()]);
    if !cfg.audio_bitrate.is_empty() && audio_codec != "copy" {
        args.extend(["-b:a".into(), cfg.audio_bitrate.clone().into()]);
    }
    if !cfg.extra_opts.is_empty() {
        for token in cfg.extra_opts.split_whitespace() {
            args.push(token.into());
        }
    }
    let ext_key = output
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!("{}_OPTIONS", value.to_ascii_uppercase()))
        .unwrap_or_default();
    if let Some(options) = cfg.values.get(&ext_key) {
        for token in options.split_whitespace() {
            args.push(token.into());
        }
    }
    args.push(output.as_os_str().to_os_string());

    let duration = probe_duration(input);
    if crate::progress::run_ffmpeg_with_progress(&args, cfg, duration, input).is_ok() {
        logging::info(format!("Conversion successful: {}", output.display()));
        Ok(())
    } else {
        logging::error(format!("Conversion failed for: {}", input.display()));
        Err(format!("Conversion failed for: {}", input.display()))
    }
}

/// Estimate H.265 output size by sampling short segments of the input.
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
        // Progress reflects completed parts, so 100% is only reached after all parts.
        let stage_percent = (index as f64 / max_parts as f64) * 100.0;
        crate::progress::report_stage(
            cfg,
            stage_percent,
            &input.display().to_string(),
            &format!("estimating part {}/{}", index + 1, max_parts),
        );

        let mut args: Vec<OsString> = vec![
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
        ];
        append_video_quality_args(&mut args, cfg, &cfg.video_codec);
        args.extend([
            "-c:a".into(),
            cfg.audio_codec.clone().into(),
            "-sn".into(),
            "-f".into(),
            "matroska".into(),
            tmp_output.as_os_str().to_os_string(),
        ]);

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
