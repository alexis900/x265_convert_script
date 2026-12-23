//! Per-file conversion flow, output paths, backups, hooks and history.

use crate::backup;
use crate::config::Config;
use crate::ffmpeg;
use crate::history;
use crate::logging;
use crate::plugins::PluginManager;
use crate::xattrs;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// Compute the output path, honoring custom output directories and codec suffix stripping.
pub fn get_output_path(input: &Path, codec_suffix: &str, cfg: &Config) -> Result<PathBuf, String> {
    if cfg.output_extension.is_empty() {
        return Err("OUTPUT_EXTENSION is not defined.".to_string());
    }

    let Some(file_name) = input.file_name() else {
        return Err(format!("Invalid input path: {}", input.display()));
    };
    let file_name = file_name.to_string_lossy();
    let stem = Path::new(file_name.as_ref())
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.into_owned());

    let base_name = strip_codec_suffix(&stem);
    let directory = if let Some(output_dir) = &cfg.output_dir {
        let relative = if !cfg.actual_dir.as_os_str().is_empty() {
            input
                .parent()
                .and_then(|parent| parent.strip_prefix(&cfg.actual_dir).ok())
                .unwrap_or_else(|| Path::new(""))
        } else {
            Path::new("")
        };
        output_dir.join(relative)
    } else {
        input
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    };
    let extension = cfg
        .output_extension
        .strip_prefix('.')
        .unwrap_or(&cfg.output_extension);
    Ok(directory.join(format!("{base_name}.{codec_suffix}.{extension}")))
}

fn strip_codec_suffix(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for suffix in [".h264", ".h265", ".x264", ".x265", ".hevc"] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name.to_string()
}

/// Process one input file: validate, adapt quality, convert/remux and record history.
/// Result of processing one file, including the real output path and operation kind.
#[derive(Debug, Clone)]
pub struct ProcessedFile {
    pub output: PathBuf,
    pub changed: bool,
    pub container_only: bool,
}

pub fn process_file(file: &Path, cfg: &Config, plugins: &mut PluginManager) -> Result<(), String> {
    if !file.is_file() {
        let message = format!("File does not exist: {}", file.display());
        logging::error(&message);
        return Err(message);
    }

    let codec = ffmpeg::detect_codec(file);
    crate::controls::wait_if_paused(cfg);
    let _lock = match crate::lock::acquire(file) {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            logging::debug(format!(
                "Skipping {}: already being converted by another process",
                file.display()
            ));
            return Ok(());
        }
        Err(error) => {
            logging::warning(format!("Could not lock {}: {error}", file.display()));
            None
        }
    };
    if codec.is_empty() {
        let message = format!("Could not detect codec of file {}", file.display());
        logging::error(&message);
        return Err(message);
    }

    let new_path = match get_output_path(file, "x265", cfg) {
        Ok(path) => path,
        Err(error) => {
            logging::error(format!(
                "Could not determine output path for {}: {error}",
                file.display()
            ));
            return Err(error);
        }
    };

    logging::debug(format!("Detected codec for {}: {codec}", file.display()));
    logging::debug(format!(
        "Output path for {}: {}",
        file.display(),
        new_path.display()
    ));
    if let Err(error) = crate::validation::validate_file(file, new_path.parent(), cfg) {
        logging::error(&error);
        return Err(error);
    }
    if let Some(parent) = new_path.parent() {
        if let Err(error) = crate::validation::ensure_writable_dir(parent) {
            logging::error(&error);
            return Err(error);
        }
    }

    plugins.before_convert(file, &new_path)?;

    let mut effective = cfg.clone();
    if effective.preset.eq_ignore_ascii_case("auto") || effective.crf.eq_ignore_ascii_case("auto") {
        let metadata = crate::adaptive::probe_metadata(file);
        let (preset, crf) =
            crate::adaptive::resolve_quality(&effective.preset, &effective.crf, &metadata);
        logging::info(format!(
            "Adaptive quality for {}: {}x{}, {} bps -> preset {}, CRF {}",
            file.display(),
            metadata.width,
            metadata.height,
            metadata.bitrate_bps,
            preset,
            crf
        ));
        effective.preset = preset;
        effective.crf = crf;
    }
    let cfg = &effective;

    let started = std::time::Instant::now();
    let input_size = std::fs::metadata(file)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    crate::progress::reset_estimate(cfg, file, input_size);
    let extension = file
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let result: Result<ProcessedFile, String> =
        if codec == "hevc" && extension != cfg.output_extension_no_dot() {
            remux_video(file, &new_path, cfg).map(|changed| ProcessedFile {
                output: new_path.clone(),
                changed,
                container_only: true,
            })
        } else {
            convert_to_h265_or_change_container(file, new_path.clone(), &codec, cfg)
        };
    match result {
        Ok(processed) if processed.changed => {
            let output_size = std::fs::metadata(&processed.output)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            let status = if processed.container_only {
                "container"
            } else {
                "ok"
            };
            let history_entry = history::HistoryEntry::new(
                status,
                started.elapsed().as_secs(),
                input_size,
                output_size,
                file,
                &processed.output,
            );
            if let Err(error) = history::record(&cfg.log_file, &history_entry) {
                logging::warning(format!("Could not record conversion history: {error}"));
            }
            plugins.after_convert(file, &processed.output, true);
            crate::progress::clear_progress(cfg);
            Ok(())
        }
        Ok(_) => {
            crate::progress::clear_progress(cfg);
            Ok(())
        }
        Err(error) => {
            crate::progress::clear_progress(cfg);
            if crate::signals::triggered().is_some() {
                logging::warning(format!(
                    "Conversion interrupted for {}: {error}",
                    file.display()
                ));
                return Err(error);
            }
            crate::notify::send_failure(cfg, &file.display().to_string(), &error);
            let history_entry = history::HistoryEntry::new(
                "failed",
                started.elapsed().as_secs(),
                input_size,
                0,
                file,
                &new_path,
            );
            if let Err(record_error) = history::record(&cfg.log_file, &history_entry) {
                logging::warning(format!(
                    "Could not record conversion history: {record_error}"
                ));
            }
            plugins.after_convert(file, &new_path, false);
            Err(error)
        }
    }
}

fn mark_skip(file: &Path) {
    if let Err(error) = xattrs::mark_xattr_skip(file) {
        logging::error(format!(
            "Could not mark user.skip on {}: {error}",
            file.display()
        ));
    }
}

fn restore_backup(input: &Path, cfg: &Config) {
    // The conversion writes to a separate output path and only removes the
    // original after success, so on failure/interrupt the original is intact.
    // Restoring is only needed if the original disappeared unexpectedly.
    if input.is_file() {
        return;
    }
    let backup_path = backup::backup_path_for_file(input, &cfg.backup_dir);
    if backup_path.is_file() {
        if let Err(error) = fs::copy(&backup_path, input) {
            logging::error(format!(
                "Could not restore original file from backup: {} ({error})",
                input.display()
            ));
        }
    }
}

/// Remux an HEVC stream into the configured container with backup/restore.
pub fn remux_video(input: &Path, output: &Path, cfg: &Config) -> Result<bool, String> {
    logging::info(format!(
        "Remuxing file into {}: {} -> {}",
        cfg.output_extension_no_dot(),
        input.display(),
        output.display()
    ));

    if backup::backup_file(input, &cfg.backup_dir).is_err() {
        return Err(format!("Could not back up {}", input.display()));
    }

    let args: Vec<OsString> = vec![
        "-y".into(),
        "-nostdin".into(),
        "-i".into(),
        input.as_os_str().to_os_string(),
        "-map".into(),
        "0".into(),
        "-c".into(),
        "copy".into(),
        "-map_metadata".into(),
        "0".into(),
        "-map_chapters".into(),
        "0".into(),
        output.as_os_str().to_os_string(),
    ];

    let duration = ffmpeg::probe_duration(input);
    let ffmpeg_result = crate::progress::run_ffmpeg_with_progress(&args, cfg, duration, input);
    if ffmpeg_result.is_err() && crate::signals::triggered().is_some() {
        let _ = fs::remove_file(output);
        restore_backup(input, cfg);
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        return Err(ffmpeg_result.err().unwrap_or_default());
    }
    if ffmpeg_result.is_ok() && ffmpeg::verify_quality(input, output, cfg) {
        if let Err(error) = crate::trash::move_to_trash(cfg, input) {
            logging::error(format!(
                "Could not trash original file after remux: {} ({error})",
                input.display()
            ));
            let _ = fs::remove_file(output);
            let _ = backup::delete_backup(input, &cfg.backup_dir);
            mark_skip(input);
            return Err(error);
        }
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        logging::info(format!(
            "Remux completed successfully: {}",
            output.display()
        ));
        return Ok(true);
    }

    logging::error(format!("Remux failed for: {}", input.display()));
    let _ = fs::remove_file(output);
    restore_backup(input, cfg);
    let _ = backup::delete_backup(input, &cfg.backup_dir);
    mark_skip(input);
    Err(format!("Remux failed for: {}", input.display()))
}

/// Convert a file to HEVC (or H264 fallback), estimating size and guarding against growth.
pub fn convert_to_h265_or_change_container(
    input: &Path,
    mut output: PathBuf,
    codec: &str,
    cfg: &Config,
) -> Result<ProcessedFile, String> {
    let mut selected_codec = if cfg.video_codec.is_empty() {
        "libx265".to_string()
    } else {
        cfg.video_codec.clone()
    };

    logging::info(format!("Processing file: {}", input.display()));

    if backup::backup_file(input, &cfg.backup_dir).is_err() {
        return Err(format!("Could not back up {}", input.display()));
    }

    logging::debug(format!("Estimating size for {}", input.display()));
    let estimated_size = match ffmpeg::estimate_video_size(input, cfg) {
        Ok(size) => size,
        Err(error) => {
            logging::error(format!(
                "Could not estimate converted size for: {}",
                input.display()
            ));
            let _ = backup::delete_backup(input, &cfg.backup_dir);
            if crate::signals::triggered().is_none() {
                mark_skip(input);
            }
            return Err(error);
        }
    };
    logging::info(format!(
        "Estimated size for the file after conversion: {estimated_size} bytes"
    ));

    let original_size = match fs::metadata(input) {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            logging::error(format!(
                "Could not read original size for: {} ({error})",
                input.display()
            ));
            let _ = backup::delete_backup(input, &cfg.backup_dir);
            mark_skip(input);
            return Err(error.to_string());
        }
    };
    logging::info(format!("Original file size: {original_size} bytes"));
    crate::progress::set_estimate(cfg, input, original_size, estimated_size);

    if codec == "h264" && estimated_size >= original_size {
        let input_extension = input
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if input_extension != cfg.output_extension_no_dot().to_ascii_lowercase() {
            logging::info(format!(
                "H.265 would not be smaller; changing container of {} to {}",
                input.display(),
                cfg.output_extension_no_dot()
            ));
            let remux_output = get_output_path(input, "x264", cfg)?;
            remux_video(input, &remux_output, cfg)?;
            let _ = xattrs::mark_xattr_larger(&remux_output);
            return Ok(ProcessedFile {
                output: remux_output,
                changed: true,
                container_only: true,
            });
        }
        logging::info(format!(
            "Skipping {}: estimated H265 size ({estimated_size} bytes) is not smaller than original ({original_size} bytes)",
            input.display()
        ));
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        if let Err(error) = xattrs::mark_xattr_larger(input) {
            logging::error(format!(
                "Could not mark user.larger on {}: {error}",
                input.display()
            ));
        }
        return Ok(ProcessedFile {
            output,
            changed: false,
            container_only: false,
        });
    }

    if estimated_size > original_size && codec != "h264" {
        logging::info(
            "The estimated size in H265 is larger than the original and the codec is not H264. Converting to H264.",
        );
        selected_codec = "libx264".to_string();
        match get_output_path(input, "x264", cfg) {
            Ok(path) => output = path,
            Err(error) => {
                let _ = backup::delete_backup(input, &cfg.backup_dir);
                mark_skip(input);
                return Err(error);
            }
        }
    }

    if let Err(error) = ffmpeg::video_convert(
        input,
        &output,
        &selected_codec,
        &cfg.subtitle_codec,
        &cfg.audio_codec,
        cfg,
    ) {
        logging::error(format!("Error during conversion: {}", output.display()));
        let _ = fs::remove_file(&output);
        restore_backup(input, cfg);
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        if crate::signals::triggered().is_none() {
            mark_skip(input);
        }
        return Err(error);
    }

    logging::info(format!(
        "Conversion completed successfully: {}",
        output.display()
    ));
    if !ffmpeg::verify_quality(input, &output, cfg) {
        logging::warning(
            "The quality of the converted file is not acceptable. Keeping the original file.",
        );
        let _ = fs::remove_file(&output);
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        mark_skip(input);
        return Err("Quality verification failed".to_string());
    }

    logging::info(format!(
        "Moving original file to trash: {}",
        input.display()
    ));
    if let Err(error) = crate::trash::move_to_trash(cfg, input) {
        logging::error(format!(
            "Could not move original file to trash: {} ({error})",
            input.display()
        ));
        let _ = fs::remove_file(&output);
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        mark_skip(input);
        return Err(error);
    }
    let _ = backup::delete_backup(input, &cfg.backup_dir);

    if selected_codec == "libx264" {
        if let Err(error) = xattrs::mark_xattr_larger(&output) {
            logging::error(format!(
                "Could not mark user.larger on {}: {error}",
                output.display()
            ));
        }
    }
    Ok(ProcessedFile {
        output,
        changed: true,
        container_only: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with_extension(extension: &str) -> Config {
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.output_extension = extension.to_string();
        cfg
    }

    #[test]
    fn strips_codec_suffix_from_filename() {
        let cfg = config_with_extension("mkv");
        let output = get_output_path(Path::new("/videos/sample.h264.mkv"), "x265", &cfg).unwrap();
        assert_eq!(output, PathBuf::from("/videos/sample.x265.mkv"));
    }

    #[test]
    fn handles_uppercase_suffix_and_custom_extension() {
        let cfg = config_with_extension(".mp4");
        let output = get_output_path(Path::new("/videos/sample.X265.mkv"), "x265", &cfg).unwrap();
        assert_eq!(output, PathBuf::from("/videos/sample.x265.mp4"));
    }

    #[test]
    fn strips_hevc_suffix() {
        let cfg = config_with_extension("mkv");
        let output = get_output_path(Path::new("/videos/movie.hevc.mkv"), "x265", &cfg).unwrap();
        assert_eq!(output, PathBuf::from("/videos/movie.x265.mkv"));
    }

    #[test]
    fn rejects_missing_extension() {
        let cfg = config_with_extension("");
        assert!(get_output_path(Path::new("/videos/movie.mkv"), "x265", &cfg).is_err());
    }
}
