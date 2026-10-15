mod backup;
mod config;
mod conversion;
mod ffmpeg;
mod ffprobe;
mod xattrs;

use anyhow::Result;
use clap::Parser;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};
use tracing::{error, info, debug};
use self_update::{Update, UpdateStatus, Target};
use walkdir::WalkDir;

const CURRENT_VERSION: &str = "1.0.0"; // Ajusta a tu version local
const REPO_OWNER: &str = "amartinper"; // GitHub user
const REPO_NAME: &str = "x265_convert_script"; // Repo name

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Specify the file or directory to process
    #[arg(short, long)]
    input: Option<PathBuf>,

    /// Set log level (debug, info, warn, error)
    #[arg(long, default_value = "info")]
    log_level: String,

    /// Estimate the size after H265 conversion for a file
    #[arg(long)]
    estimate_size: Option<PathBuf>,

    /// Check if the xattr user.larger is present on a file
    #[arg(long)]
    check_xattr: Option<PathBuf>,

    /// Clean up temporary files created during processing
    #[arg(long)]
    cleanup_temp_files: bool,

    /// Check for pending video files that need to be processed (replaces check_x265 script)
    #[arg(long)]
    check_pending: bool,

    /// Self‑update to the latest released binary
    #[arg(long, help = "Self‑update to the latest version")]
    self_update: bool,

    /// Mark all files that do NOT have any xattr (larger or skip)
    #[arg(long, help = "Marca los archivos que carecen de los xattrs user.larger o user.skip")]
    mark_missing_xattrs: bool,

    /// Detect codec for a given file
    #[arg(short, long)]
    codec: Option<PathBuf>,

    /// Clear xattr user.larger for a file
    #[arg(long)]
    clear_xattr_larger: Option<PathBuf>,

    /// Clear xattr user.skip for a file
    #[arg(long)]
    clear_xattr_skip: Option<PathBuf>,

    /// Restore a file from its backup
    #[arg(long)]
    restore_backup: Option<PathBuf>,

    /// List available profiles
    #[arg(long)]
    list_profiles: bool,

    /// Load a specific profile
    #[arg(long)]
    profile: Option<String>,
}

fn check_update_version() {
    info!("Checking for updates...");
    // Define repo owner/name – replace with your actual GitHub account
    // Using global REPO_OWNER and REPO_NAME

    let version_url = format!(
        "https://raw.githubusercontent.com/{}/{}/main/src/version",
        REPO_OWNER, REPO_NAME,
    );
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "5", &version_url])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let response = String::from_utf8_lossy(&out.stdout);
            let mut latest_version = None;
            for line in response.lines() {
                if line.starts_with("VERSION=") {
                    latest_version = Some(line.trim_start_matches("VERSION=").to_string());
                }
            }
            
            if let Some(latest) = latest_version {
                // Parse simple string parts (e.g. 1.0.1 > 1.0.0)
                if latest > CURRENT_VERSION.to_string() {
                    info!("A new version is available: {} (current: {})", latest, CURRENT_VERSION);
                } else {
                    info!("You are using the latest version: {}", CURRENT_VERSION);
                }
            } else {
                error!("Warning: Unable to parse latest version from response.");
            }
        }
        _ => error!("Warning: Unable to check for updates (network error)."),
    }
}

fn find_pending_files(dir: &Path) -> Vec<PathBuf> {
    let mut pending = Vec::new();
    let valid_extensions = ["mkv", "avi", "mp4", "mov", "wmv", "flv", "m4v", "webm", "3gp"];

    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() { continue; }

        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        
        if valid_extensions.contains(&ext.as_str()) {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            if filename.ends_with(".h265.mkv") || filename.ends_with(".x265.mkv") {
                continue;
            }

            if xattrs::check_xattr_skip(path) {
                continue;
            }

            if let Ok(probe) = ffprobe::analyze_file(path) {
                let is_hevc = probe.streams.iter().any(|s| {
                    s.codec_name.as_deref() == Some("hevc")
                });

                if is_hevc {
                    pending.push(path.to_path_buf());
                } else {
                    if !xattrs::check_xattr_larger(path) {
                        pending.push(path.to_path_buf());
                    }
                }
            }
        }
    }
    pending
}

fn main() -> Result<()> {
    let args = Args::parse();

    // Migración del logging.sh: Guardado en disco + Salida por terminal
    let home_dir = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let log_dir = PathBuf::from(home_dir).join(".cache/x265_convert/logs");
    std::fs::create_dir_all(&log_dir).ok();

    // El appender escribe en x265_convert_script.log (never = un solo archivo gigante, como en bash)
    let file_appender = tracing_appender::rolling::never(log_dir, "x265_convert_script.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    let env_filter = EnvFilter::try_new(&args.log_level).unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(fmt::layer().with_writer(std::io::stdout)) // Salida colorida a la consola
        .with(fmt::layer().with_writer(non_blocking).with_ansi(false)) // Salida limpia al archivo de texto
        .init();

    if let Some(profile_name) = &args.profile {
        let local_profile = format!("src/profiles/{}.conf", profile_name);
        if dotenvy::from_filename(&local_profile).is_ok() {
            info!("Loaded profile: {}", local_profile);
        } else {
            error!("Error loading profile. {} not found.", local_profile);
        }
    }

    let cfg = config::Config::load()?;

    if args.list_profiles {
        println!("Available profiles:");
        let dir = "src/profiles";
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    if name.ends_with(".conf") {
                        println!(" - {}", name.replace(".conf", ""));
                    }
                }
            }
        }
        return Ok(());
    }

    if args.self_update {
        // Attempt self‑update using the `self_update` crate
        let result = Update::configure()
            .repo_owner(REPO_OWNER)
            .repo_name(REPO_NAME)
            .bin_name("convert_x265")
            .target(Target::GithubRepo(format!("{}/{}", REPO_OWNER, REPO_NAME)))
            .show_download_progress(true)
            .current_version(CURRENT_VERSION)
            .build()
            .and_then(|u| u.update());
        match result {
            Ok(UpdateStatus::Updated) => info!("Successfully updated to the latest version"),
            Ok(UpdateStatus::UpToDate) => info!("Already at the latest version"),
            Err(e) => error!("Self‑update failed: {}", e),
        }
        return Ok(());
    }


    if let Some(file) = args.restore_backup {
        info!("Restoring backup for {:?}", file);
        if let Err(e) = backup::restore_backup(&file, &cfg.backup_dir) {
            error!("Failed to restore backup: {}", e);
        }
        return Ok(());
    }

    if args.cleanup_temp_files {
        info!("Cleaning up temporary files (legacy Bash tmp files)...");
        let _ = Command::new("sh").arg("-c").arg("rm -f /tmp/tmp_h265_part_*.mkv").status();
        info!("Done. Note: Rust rewrite uses tempfile which cleans itself automatically.");
        return Ok(());
    }

    if let Some(file) = args.check_xattr {
        let is_larger = xattrs::check_xattr_larger(&file);
        println!("File {:?} has user.larger: {}", file, is_larger);
        return Ok(());
    }

    // Nuevo flag: marcar archivos que carecen de xattrs
    if args.mark_missing_xattrs {
        // Necesitamos una ruta de entrada (directorio o archivo)
        let target_path = args.input.expect("Debe especificar --input cuando se usa --mark-missing-xattrs");
        if target_path.is_file() {
            if !xattrs::check_xattr_skip(&target_path) && !xattrs::check_xattr_larger(&target_path) {
                xattrs::mark_xattr_larger(&target_path)?;
                info!("Marcado user.larger en archivo: {:?}", target_path);
            }
        } else {
            for entry in WalkDir::new(&target_path).into_iter().filter_map(|e| e.ok()) {
                let p = entry.path();
                if !p.is_file() { continue; }
                if !xattrs::check_xattr_skip(p) && !xattrs::check_xattr_larger(p) {
                    xattrs::mark_xattr_larger(p)?;
                    info!("Marcado user.larger en archivo: {:?}", p);
                }
            }
        }
        return Ok(());
    }

    if let Some(file) = args.clear_xattr_larger {
        let _ = xattrs::clear_xattr_larger(&file);
        info!("Cleared user.larger for {:?}", file);
        return Ok(());
    }

    if let Some(file) = args.clear_xattr_skip {
        let _ = xattrs::clear_xattr(&file, "user.skip");
        info!("Cleared user.skip for {:?}", file);
        return Ok(());
    }

    if let Some(file) = args.codec {
        match ffprobe::analyze_file(&file) {
            Ok(probe) => {
                for stream in probe.streams {
                    println!("Codec: {}", stream.codec_name.unwrap_or_default());
                }
            }
            Err(e) => error!("Failed to detect codec: {}", e),
        }
        return Ok(());
    }

    if let Some(estimate_file) = args.estimate_size {
        info!("Estimating size for: {:?}", estimate_file);
        match ffmpeg::estimate_video_size(&estimate_file, &cfg, &cfg.video_codec) {
            Ok(size) => println!("Estimated size: {} bytes", size),
            Err(e) => error!("Failed to estimate size: {}", e),
        }
        return Ok(());
    }

    let input_path = args.input.expect("No file or directory specified. Use --input");

    if input_path.is_file() {
        if let Err(e) = conversion::process_file(&input_path, &cfg) {
            error!("Error processing file {:?}: {}", input_path, e);
        }
        return Ok(());
    }

    if args.check_pending {
        info!("Checking directory: {:?}", input_path);
        let files = find_pending_files(&input_path);
        for file in files {
            info!("Pending file to process: {:?}", file);
        }
        return Ok(());
    }

    info!("Starting daemon on directory {:?}", input_path);

    loop {
        info!("Searching for files...");
        let files = find_pending_files(&input_path);

        if files.is_empty() {
            info!("No files found to convert or change container. Exiting...");
            break;
        }

        for file in files {
            if let Err(e) = conversion::process_file(&file, &cfg) {
                error!("Error processing file {:?}: {}", file, e);
            }
        }

        info!("Waiting 10 seconds before the next iteration...");
        std::thread::sleep(Duration::from_secs(10));
    }

    Ok(())
}
