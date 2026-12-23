use crate::backup;
use crate::config::Config;
use crate::ffmpeg;
use crate::logging;
use crate::xattrs;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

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
    let directory = input.parent().unwrap_or_else(|| Path::new(""));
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

pub fn process_file(file: &Path, cfg: &Config) -> Result<(), String> {
    if !file.is_file() {
        let message = format!("File does not exist: {}", file.display());
        logging::error(&message);
        return Err(message);
    }

    let codec = ffmpeg::detect_codec(file);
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

    let extension = file
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if codec == "hevc" && extension != cfg.output_extension_no_dot() {
        remux_video(file, &new_path, cfg)
    } else {
        convert_to_h265_or_change_container(file, new_path, &codec, cfg)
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

pub fn remux_video(input: &Path, output: &Path, cfg: &Config) -> Result<(), String> {
    logging::info(format!(
        "Remuxing HEVC file: {} -> {}",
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
    if ffmpeg_result.is_ok() && ffmpeg::verify_quality(input, output, cfg) {
        if let Err(error) = fs::remove_file(input) {
            logging::error(format!(
                "Could not delete original file after remux: {} ({error})",
                input.display()
            ));
            let _ = fs::remove_file(output);
            let _ = backup::delete_backup(input, &cfg.backup_dir);
            mark_skip(input);
            return Err(error.to_string());
        }
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        logging::info(format!(
            "Remux completed successfully: {}",
            output.display()
        ));
        return Ok(());
    }

    logging::error(format!("Remux failed for: {}", input.display()));
    let _ = fs::remove_file(output);
    restore_backup(input, cfg);
    let _ = backup::delete_backup(input, &cfg.backup_dir);
    mark_skip(input);
    Err(format!("Remux failed for: {}", input.display()))
}

pub fn convert_to_h265_or_change_container(
    input: &Path,
    mut output: PathBuf,
    codec: &str,
    cfg: &Config,
) -> Result<(), String> {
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
            mark_skip(input);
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
        mark_skip(input);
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

    logging::info(format!("Deleting original file: {}", input.display()));
    if let Err(error) = fs::remove_file(input) {
        logging::error(format!(
            "Could not delete original file: {} ({error})",
            input.display()
        ));
        let _ = fs::remove_file(&output);
        let _ = backup::delete_backup(input, &cfg.backup_dir);
        mark_skip(input);
        return Err(error.to_string());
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
    Ok(())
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
