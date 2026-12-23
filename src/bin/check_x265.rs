//! `check_x265`: lists pending conversions for the configured directory.

use std::process::{Command, ExitCode};
use x265_convert_script::{config, files, logging, paths, validation, xattrs};

fn print_help(program: &str) {
    println!("Usage: {program} [--input <directory>]");
    println!();
    println!("Options:");
    println!("  --help, -h              Show this help message and exit");
    println!("  --version, -v           Show the converter version and exit");
    println!("  --input, -i <directory> Check this directory instead of ACTUAL_DIR");
    println!();
    println!("Examples:");
    println!("  {program}");
    println!("  {program} --input /mnt/4TB/Multimedia");
}

fn version() -> String {
    let share = paths::share_path();
    std::fs::read_to_string(paths::version_path(&share))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.trim()
                    .strip_prefix("VERSION=")
                    .map(|value| value.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

fn tool_available(name: &str) -> bool {
    Command::new(name)
        .arg("-version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn main() -> ExitCode {
    let share_path = paths::share_path();
    let mut cfg = match config::Config::load(&share_path) {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::from(1);
        }
    };
    let program = std::env::args()
        .next()
        .unwrap_or_else(|| "check_x265".to_string());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help(&program);
                return ExitCode::SUCCESS;
            }
            "-v" | "--version" => {
                println!("check_x265 {}", version());
                return ExitCode::SUCCESS;
            }
            "-i" | "--input" => {
                let Some(value) = args.next() else {
                    eprintln!("Error: --input requires a directory");
                    return ExitCode::from(1);
                };
                cfg.set_input_dir(std::path::Path::new(&value));
            }
            unknown => {
                eprintln!("Error: unknown option: {unknown}");
                return ExitCode::from(1);
            }
        }
    }
    if let Some(parent) = cfg.remaining_log.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    logging::init(cfg.remaining_log.clone(), cfg.log_level);

    let missing: Vec<&str> = ["ffmpeg", "ffprobe"]
        .into_iter()
        .filter(|tool| !tool_available(tool))
        .collect();
    if !missing.is_empty() {
        logging::error(format!(
            "Missing required dependencies: {}",
            missing.join(", ")
        ));
        return ExitCode::from(1);
    }

    logging::info(format!("Checking directory: {}", cfg.actual_dir.display()));
    if !cfg.actual_dir.is_dir() {
        logging::error(format!(
            "Error! Directory {} does not exist.",
            cfg.actual_dir.display()
        ));
        return ExitCode::from(1);
    }
    if cfg.min_free_space_mb > 0 {
        let required = cfg.min_free_space_mb.saturating_mul(1024 * 1024);
        match validation::free_space_bytes(&cfg.actual_dir) {
            Ok(free) if free < required => {
                logging::warning(format!(
                    "Low disk space: {} MiB free, threshold {} MiB",
                    free / (1024 * 1024),
                    cfg.min_free_space_mb
                ));
            }
            Ok(_) => {}
            Err(error) => logging::warning(error),
        }
    }

    logging::info("Searching for pending files...");
    let pending = match files::find_pending_files(&cfg.actual_dir, &cfg) {
        Ok(pending) => pending,
        Err(error) => {
            logging::error(error);
            return ExitCode::from(1);
        }
    };

    for file in pending {
        if xattrs::check_xattr_larger(&file) {
            logging::debug(format!(
                "File {} already processed or marked as larger.",
                file.display()
            ));
        } else {
            logging::info(format!("Pending file to process: {}", file.display()));
        }
    }

    logging::info("Finished searching for pending files.");
    ExitCode::SUCCESS
}
