use crate::config::Config;
use crate::conversion;
use crate::ffmpeg;
use crate::logging;
use crate::xattrs;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "avi", "mp4", "mov", "wmv", "flv", "m4v", "webm", "3gp",
];
const GENERATED_CODEC_TOKENS: &[&str] = &["x265", "h265", "x264"];

pub fn is_supported_video(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|extension| VIDEO_EXTENSIONS.contains(&extension))
        .unwrap_or(false)
}

pub fn is_generated_output(file_name: &str) -> bool {
    let parts: Vec<&str> = file_name.rsplitn(3, '.').collect();
    parts.len() == 3 && GENERATED_CODEC_TOKENS.contains(&parts[1])
}

pub fn find_pending_files(actual_dir: &Path, cfg: &Config) -> Result<Vec<PathBuf>, String> {
    let mut all_files = Vec::new();
    walk_files(actual_dir, &mut all_files)?;

    let output_extension = cfg.output_extension_no_dot();
    let mut pending = Vec::new();
    for file in all_files {
        let Some(file_name) = file.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_generated_output(file_name) {
            continue;
        }
        if xattrs::check_xattr_skip(&file) {
            continue;
        }
        let codec = ffmpeg::detect_codec(&file);
        if codec.is_empty() {
            continue;
        }
        if codec == "hevc" {
            let extension = file
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if extension == output_extension {
                continue;
            }
            pending.push(file);
        } else if !xattrs::check_xattr_larger(&file) {
            pending.push(file);
        }
    }
    pending.sort();
    Ok(pending)
}

fn walk_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("Could not read directory {}: {error}", dir.display()))?;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            walk_files(&path, files)?;
        } else if file_type.is_file() && is_supported_video(&path) {
            files.push(path);
        }
    }
    Ok(())
}

pub fn process_directory(cfg: &Config) -> Result<(), String> {
    let mut failed_files: HashSet<PathBuf> = HashSet::new();

    loop {
        logging::info(format!(
            "Searching for files in {}...",
            cfg.actual_dir.display()
        ));

        let files = find_pending_files(&cfg.actual_dir, cfg)?;
        if files.is_empty() {
            logging::info("No files found to convert or change container. Exiting...");
            break;
        }

        let mut attempted = false;
        for file in files {
            if failed_files.contains(&file) {
                continue;
            }
            attempted = true;
            if conversion::process_file(&file, cfg).is_err() {
                failed_files.insert(file);
            }
        }

        if !attempted {
            let mut names: Vec<String> = failed_files
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            names.sort();
            let message = format!(
                "No more files can be processed. Failed files: {}",
                names.join(" ")
            );
            logging::error(&message);
            return Err(message);
        }

        logging::info(format!(
            "Waiting {} seconds before the next iteration...",
            cfg.sleep_time
        ));
        std::thread::sleep(Duration::from_secs(cfg.sleep_time));
    }

    if !failed_files.is_empty() {
        let mut names: Vec<String> = failed_files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        names.sort();
        logging::warning(format!("Finished with failed files: {}", names.join(" ")));
        return Err("Finished with failed files".to_string());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_generated_outputs() {
        assert!(is_generated_output("sample.x265.mkv"));
        assert!(is_generated_output("sample.h265.mkv"));
        assert!(is_generated_output("sample.x264.mp4"));
        assert!(!is_generated_output("sample.h264.mkv"));
        assert!(!is_generated_output("sample.mkv"));
        assert!(!is_generated_output("x265.mkv"));
    }

    #[test]
    fn recognizes_supported_extensions_case_sensitively() {
        assert!(is_supported_video(Path::new("a/b.mkv")));
        assert!(is_supported_video(Path::new("a/b.mp4")));
        assert!(!is_supported_video(Path::new("a/b.MKV")));
        assert!(!is_supported_video(Path::new("a/b.txt")));
    }
}
