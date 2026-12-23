use std::process::ExitCode;
use x265_convert_script::{config, files, logging, paths, xattrs};

fn main() -> ExitCode {
    let share_path = paths::share_path();
    let cfg = match config::Config::load(&share_path) {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::from(1);
        }
    };
    if let Some(parent) = cfg.remaining_log.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    logging::init(cfg.remaining_log.clone(), cfg.log_level);

    logging::info(format!("Checking directory: {}", cfg.actual_dir.display()));
    if !cfg.actual_dir.is_dir() {
        logging::error(format!(
            "Error! Directory {} does not exist.",
            cfg.actual_dir.display()
        ));
        return ExitCode::from(1);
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
