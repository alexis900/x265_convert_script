//! Recursive file discovery, filters, video detection and worker pool.

use crate::config::Config;
use crate::conversion;
use crate::ffmpeg;
use crate::logging;
use crate::plugins::PluginManager;
use crate::xattrs;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "avi", "mp4", "mov", "wmv", "flv", "m4v", "webm", "3gp",
];
const GENERATED_CODEC_TOKENS: &[&str] = &["x265", "h265", "x264"];

/// Check supported video extensions or container magic bytes.
pub fn is_supported_video(path: &Path) -> bool {
    is_supported_video_with_extensions(path, None)
}

/// Check extension/filter and video magic bytes for extension-less or unusual files.
pub fn is_supported_video_with_extensions(path: &Path, include: Option<&[String]>) -> bool {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    if let Some(extensions) = include {
        return extension
            .as_deref()
            .is_some_and(|ext| extensions.iter().any(|allowed| allowed == ext));
    }
    if extension
        .as_deref()
        .is_some_and(|ext| VIDEO_EXTENSIONS.contains(&ext))
    {
        return true;
    }
    has_video_magic(path)
}

/// Detect common video container signatures without external MIME tools.
pub fn has_video_magic(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 12];
    let read = file.read(&mut header).unwrap_or(0);
    if read < 4 {
        return false;
    }
    let head = &header[..read];
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return true; // Matroska / WebM
    }
    if read >= 8 && &head[4..8] == b"ftyp" {
        return true; // MP4 / MOV family
    }
    if read >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI " {
        return true;
    }
    if head.starts_with(b"FLV") {
        return true;
    }
    if read >= 4 && head.starts_with(&[0x30, 0x26, 0xb2, 0x75]) {
        return true; // ASF / WMV
    }
    false
}

/// Return true for generated .x265/.h265/.x264 outputs.
pub fn is_generated_output(file_name: &str) -> bool {
    generated_suffix(file_name).is_some()
}

fn generated_suffix(file_name: &str) -> Option<&str> {
    let parts: Vec<&str> = file_name.rsplitn(3, '.').collect();
    if parts.len() == 3 && GENERATED_CODEC_TOKENS.contains(&parts[1]) {
        Some(parts[1])
    } else {
        None
    }
}

/// Only skip generated files when their container matches the configured output.
/// A legacy `.x264.mp4` with MKV output still needs its container changed.
pub fn should_skip_generated(file_name: &str, output_extension: &str) -> bool {
    let Some(suffix) = generated_suffix(file_name) else {
        return false;
    };
    let _ = suffix;
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or("")
        .trim_start_matches('.')
        .to_ascii_lowercase();
    extension
        == output_extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
}

/// Recursively find pending files applying xattrs, size/age/extension filters and codec checks.
pub fn find_pending_files(actual_dir: &Path, cfg: &Config) -> Result<Vec<PathBuf>, String> {
    let started = std::time::Instant::now();
    let all_files = collect_files(actual_dir, cfg)?;

    let output_extension = cfg.output_extension_no_dot();
    let now = std::time::SystemTime::now();
    let mut candidates = Vec::new();
    for file in all_files {
        let Some(file_name) = file.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if should_skip_generated(file_name, output_extension) {
            continue;
        }
        if xattrs::check_xattr_skip(&file) || xattrs::check_xattr_larger(&file) {
            continue;
        }
        let Ok(metadata) = fs::metadata(&file) else {
            continue;
        };
        let size = metadata.len();
        if size < cfg.min_file_size_bytes {
            continue;
        }
        if cfg.max_file_size_bytes.is_some_and(|max| size > max) {
            continue;
        }
        if let Some(max_age) = cfg.max_age_seconds {
            if let Ok(modified) = metadata.modified() {
                let age = now.duration_since(modified).unwrap_or_default().as_secs();
                if age > max_age {
                    continue;
                }
            }
        }
        if cfg.watch_stable_seconds > 0 {
            if let Ok(modified) = metadata.modified() {
                let age = now.duration_since(modified).unwrap_or_default().as_secs();
                if age < cfg.watch_stable_seconds {
                    continue;
                }
            }
        }
        candidates.push(file);
    }

    let codecs = detect_codecs_parallel(&candidates);
    let mut pending = Vec::new();
    for (file, codec) in candidates.into_iter().zip(codecs) {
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
        } else {
            pending.push(file);
        }
    }
    pending.sort();
    logging::debug(format!(
        "Scan finished: {} pending candidates in {} ms",
        pending.len(),
        started.elapsed().as_millis()
    ));
    Ok(pending)
}

fn detect_codecs_parallel(paths: &[PathBuf]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let threads = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 4)
        .min(paths.len());
    if threads <= 1 {
        return paths
            .iter()
            .map(|path| ffmpeg::detect_codec(path))
            .collect();
    }
    let chunk_size = paths.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in paths.chunks(chunk_size) {
            handles.push((
                chunk,
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|path| ffmpeg::detect_codec(path))
                        .collect::<Vec<_>>()
                }),
            ));
        }
        let mut codecs = Vec::with_capacity(paths.len());
        for (chunk, handle) in handles {
            match handle.join() {
                Ok(values) => codecs.extend(values),
                Err(_) => codecs.extend(vec![String::new(); chunk.len()]),
            }
        }
        codecs
    })
}

fn collect_files(dir: &Path, cfg: &Config) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut visited = HashSet::new();
    collect_files_inner(
        dir,
        cfg.include_extensions.as_deref(),
        &mut files,
        &mut visited,
    )?;
    Ok(files)
}

fn collect_files_inner(
    dir: &Path,
    include: Option<&[String]>,
    files: &mut Vec<PathBuf>,
    visited: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    if let Ok(canonical) = fs::canonicalize(dir) {
        if !visited.insert(canonical) {
            return Ok(());
        }
    }
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("Could not read directory {}: {error}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            let dir_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if dir_name == "backup" || dir_name == ".trash" {
                continue;
            }
            collect_files_inner(&path, include, files, visited)?;
        } else if metadata.is_file() && is_supported_video_with_extensions(&path, include) {
            files.push(path);
        }
    }
    Ok(())
}

/// Process all pending files with optional parallel workers until stable.
pub fn process_directory(cfg: &Config, plugins: &mut PluginManager) -> Result<(), String> {
    let mut failed_files: HashSet<PathBuf> = HashSet::new();
    if cfg.auto_cleanup_orphans {
        crate::maintenance::cleanup_all(cfg, true);
    }

    loop {
        crate::controls::wait_if_paused(cfg);
        if let Some(signal) = crate::signals::triggered() {
            return Err(crate::signals::message(signal));
        }
        logging::info(format!(
            "Searching for files in {}...",
            cfg.actual_dir.display()
        ));

        let files = find_pending_files(&cfg.actual_dir, cfg)?;
        if files.is_empty() {
            if cfg.watch_mode {
                logging::info(format!(
                    "No pending files. Watching {} for new files...",
                    cfg.actual_dir.display()
                ));
                sleep_with_signal_check(cfg.sleep_time.max(1));
                continue;
            }
            logging::info("No files found to convert or change container. Exiting...");
            break;
        }

        let attempted_files: Vec<PathBuf> = files
            .into_iter()
            .filter(|file| !failed_files.contains(file))
            .collect();
        if attempted_files.is_empty() {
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

        if cfg.parallel > 1 && attempted_files.len() > 1 {
            logging::info(format!(
                "Processing {} files with {} parallel workers...",
                attempted_files.len(),
                cfg.parallel
            ));
            let failures = process_files_parallel(cfg, &attempted_files)?;
            failed_files.extend(failures);
        } else {
            for file in attempted_files {
                if crate::signals::triggered().is_some() {
                    break;
                }
                crate::controls::wait_if_paused(cfg);
                crate::cpu::wait_if_overloaded(cfg.max_cpu_percent);
                if conversion::process_file(&file, cfg, plugins).is_err() {
                    failed_files.insert(file);
                }
            }
        }

        crate::integrations::notify_library_changed(cfg);
        logging::info(format!(
            "Waiting {} seconds before the next iteration...",
            cfg.sleep_time
        ));
        sleep_with_signal_check(cfg.sleep_time);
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

fn process_files_parallel(cfg: &Config, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let workers = cfg.parallel.clamp(1, 8).min(files.len());
    let next_index = AtomicUsize::new(0);
    let failures: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let plugin_error: Mutex<Option<String>> = Mutex::new(None);

    std::thread::scope(|scope| {
        for slot in 0..workers {
            let next_index = &next_index;
            let failures = &failures;
            let plugin_error = &plugin_error;
            scope.spawn(move || {
                let mut worker_cfg = cfg.clone();
                worker_cfg.worker_slot = slot;
                let mut manager = PluginManager::new(&worker_cfg.share_path);
                if let Err(error) = manager.load_enabled(&worker_cfg.plugins) {
                    logging::error(format!("Worker {slot} plugin load failed: {error}"));
                    if let Ok(mut guard) = plugin_error.lock() {
                        if guard.is_none() {
                            *guard = Some(error);
                        }
                    }
                    return;
                }
                if let Err(error) = manager.init(&mut worker_cfg) {
                    logging::error(format!("Worker {slot} plugin init failed: {error}"));
                    if let Ok(mut guard) = plugin_error.lock() {
                        if guard.is_none() {
                            *guard = Some(error);
                        }
                    }
                    return;
                }
                loop {
                    crate::controls::wait_if_paused(&worker_cfg);
                    if crate::signals::triggered().is_some() {
                        break;
                    }
                    let index = next_index.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(index) else {
                        break;
                    };
                    crate::cpu::wait_if_overloaded(worker_cfg.max_cpu_percent);
                    if conversion::process_file(file, &worker_cfg, &mut manager).is_err() {
                        if let Ok(mut guard) = failures.lock() {
                            guard.push(file.clone());
                        }
                    }
                }
                let _ =
                    std::fs::remove_file(crate::progress::progress_path_from_log_file(&worker_cfg));
            });
        }
    });

    if let Ok(guard) = plugin_error.lock() {
        if let Some(error) = guard.as_ref() {
            return Err(error.clone());
        }
    }
    let failures = failures
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner());
    Ok(failures)
}

fn sleep_with_signal_check(seconds: u64) {
    let mut remaining = seconds;
    while remaining > 0 {
        if crate::signals::triggered().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
        remaining -= 1;
    }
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
    fn skips_generated_only_for_configured_container() {
        assert!(should_skip_generated("sample.x265.mkv", "mkv"));
        assert!(should_skip_generated("sample.x264.MKV", ".mkv"));
        assert!(!should_skip_generated("sample.x264.mp4", "mkv"));
        assert!(!should_skip_generated("sample.h264.mkv", "mkv"));
    }

    #[test]
    fn recognizes_supported_extensions_and_filters() {
        assert!(is_supported_video(Path::new("a/b.mkv")));
        assert!(is_supported_video(Path::new("a/b.mp4")));
        assert!(is_supported_video(Path::new("a/b.MKV")));
        assert!(!is_supported_video(Path::new("a/b.txt")));
        assert!(is_supported_video_with_extensions(
            Path::new("a/b.MP4"),
            Some(&["mkv".to_string(), "mp4".to_string()])
        ));
        assert!(!is_supported_video_with_extensions(
            Path::new("a/b.avi"),
            Some(&["mkv".to_string()])
        ));
    }

    #[test]
    fn detects_video_magic_headers() {
        let dir = std::env::temp_dir().join(format!(
            "x265-files-magic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let mkv = dir.join("video");
        fs::write(&mkv, [0x1a, 0x45, 0xdf, 0xa3, 0, 0, 0, 0]).unwrap();
        assert!(has_video_magic(&mkv));
        assert!(is_supported_video(&mkv));
        let text = dir.join("note");
        fs::write(&text, b"not a video").unwrap();
        assert!(!has_video_magic(&text));
        assert!(!is_supported_video(&text));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn walks_symlinks_without_looping() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!(
            "x265-files-symlink-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let media = dir.join("media");
        fs::create_dir_all(&media).unwrap();
        let target = dir.join("outside");
        fs::write(&target, b"data").unwrap();
        symlink(&target, media.join("linked.mkv")).unwrap();
        symlink(&dir, media.join("loop")).unwrap();
        let cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let started = std::time::Instant::now();
        let files = collect_files(&media, &cfg).unwrap();
        assert!(started.elapsed().as_secs() < 5);
        assert!(files.iter().any(|path| path.ends_with("linked.mkv")));
        fs::remove_dir_all(dir).unwrap();
    }
}
