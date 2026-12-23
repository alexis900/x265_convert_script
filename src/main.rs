//! Entry point and CLI orchestration for convert_x265.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use x265_convert_script::{
    args, backup, config, conversion, ffmpeg, files, logging, paths, plugins, self_update, signals,
    update, xattrs,
};

fn main() -> ExitCode {
    signals::install();
    let result = run();
    match result {
        Ok(()) => {
            if let Some(signal) = signals::triggered() {
                ExitCode::from(signals::exit_code(signal))
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(message) => {
            if let Some(signal) = signals::triggered() {
                eprintln!("{}", signals::message(signal));
                ExitCode::from(signals::exit_code(signal))
            } else {
                if !message.is_empty() {
                    eprintln!("Error: {message}");
                }
                ExitCode::from(1)
            }
        }
    }
}

fn run() -> Result<(), String> {
    let share_path = paths::share_path();
    let mut cfg = config::Config::load(&share_path)?;
    ensure_log_directories(&cfg);
    logging::init(cfg.log_file.clone(), cfg.log_level);

    let program = env::args()
        .next()
        .unwrap_or_else(|| "convert_x265".to_string());
    let cli = match args::parse_args(env::args_os().skip(1)) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("Error: {error}");
            return Err(String::new());
        }
    };

    if let Some(level) = cli.log_level {
        logging::set_level(level);
        cfg.log_level = level;
    }
    if cli.verbose {
        logging::set_level(logging::LogLevel::Debug);
        cfg.log_level = logging::LogLevel::Debug;
    }
    if let Some(parallel) = cli.parallel {
        cfg.parallel = parallel;
    }
    if let Some(output) = &cli.output {
        cfg.output_dir = Some(output.clone());
    }
    if let Some(extensions) = &cli.extensions {
        cfg.include_extensions = Some(extensions.clone());
    }
    if let Some(min_size) = cli.min_size {
        cfg.min_file_size_bytes = min_size;
    }
    if let Some(max_age) = cli.max_age {
        cfg.max_age_seconds = Some(max_age);
    }
    if let Some(preset) = &cli.preset {
        cfg.preset = preset.clone();
    }
    if let Some(crf) = &cli.crf {
        cfg.crf = crf.clone();
    }
    if let Some(max_cpu) = cli.max_cpu {
        cfg.max_cpu_percent = max_cpu;
    }
    if let Some(slot) = cli.worker_slot {
        cfg.worker_slot = slot;
    }
    if cli.watch {
        cfg.watch_mode = true;
        if cli.watch_stable.is_none() && cfg.watch_stable_seconds == 0 {
            cfg.watch_stable_seconds = 5;
        }
    }
    if let Some(stable) = cli.watch_stable {
        cfg.watch_stable_seconds = stable;
    }

    if cli.help {
        args::print_help(&program);
        return Ok(());
    }

    if let Some(profile) = &cli.profile {
        if let Err(error) = cfg.apply_profile(profile) {
            logging::error(error);
            return Err(String::new());
        }
        if cfg.debug {
            cfg.debug_profile_output();
        }
    }

    if cli.version {
        return update::print_version_check(&cfg, &paths::version_path(&share_path));
    }

    let version_path = paths::version_path(&share_path);
    if cli.rollback_update {
        let exe =
            env::current_exe().map_err(|error| format!("Could not locate executable: {error}"))?;
        let backup_file = self_update::rollback(&exe)?;
        println!("Rolled back using {}", backup_file.display());
        return Ok(());
    }
    if cli.auto_update {
        let exe =
            env::current_exe().map_err(|error| format!("Could not locate executable: {error}"))?;
        let message = self_update::perform_update(&cfg, &version_path, &exe)?;
        println!("{message}");
        return Ok(());
    }
    if cfg.auto_update_check && !cli.help && !cli.list_profiles && !cli.list_plugins {
        if let Ok(outcome) = update::check_for_updates(&cfg, &version_path) {
            if let update::UpdateOutcome::Available { .. } = outcome {
                println!("{}", outcome.message());
            }
        }
    }

    if cli.list_profiles {
        return list_profiles(&share_path);
    }

    if cli.list_plugins {
        return list_plugins(&share_path);
    }

    if cli.cleanup_temp_files {
        let report = x265_convert_script::maintenance::cleanup_all(&cfg, true);
        backup::cleanup_temp_files(&cfg);
        println!(
            "{}",
            x265_convert_script::maintenance::report_summary(&report)
        );
        return Ok(());
    }

    let mut plugin_manager = plugins::PluginManager::new(&share_path);
    let mut enabled_plugins = if cli.no_plugins {
        Vec::new()
    } else {
        cfg.plugins.clone()
    };
    enabled_plugins.extend(cli.plugins.iter().cloned());
    if let Err(error) = plugin_manager.load_enabled(&enabled_plugins) {
        logging::error(error);
        return Err(String::new());
    }
    cfg.plugins = enabled_plugins;
    if let Err(error) = plugin_manager.init(&mut cfg) {
        logging::debug(format!("Plugin initialization failed: {error}"));
        return Err(String::new());
    }

    if let Some(file) = &cli.codec {
        return action_codec(file);
    }
    if let Some(file) = &cli.estimate_size {
        return action_estimate_size(file, &cfg);
    }
    if let Some(file) = &cli.check_xattr {
        return action_check_xattr(file);
    }
    if let Some(file) = &cli.clear_xattr_larger {
        return action_clear_xattr(file, true);
    }
    if let Some(file) = &cli.clear_xattr_skip {
        return action_clear_xattr(file, false);
    }

    if let Some(input) = &cli.input {
        if input.is_dir() {
            cfg.set_input_dir(input);
        } else if input.is_file() {
            cfg.set_input_file(input);
        } else {
            logging::error(format!(
                "Input path '{}' must be a file or directory",
                input.display()
            ));
            return Err(String::new());
        }
    }

    check_dependencies()?;

    if let Some(file) = cfg.input_file.clone() {
        if let Err(error) = conversion::process_file(&file, &cfg, &mut plugin_manager) {
            logging::debug(format!("Processing failed: {error}"));
            if signals::triggered().is_some() {
                return Err(error);
            }
            return Err(String::new());
        }
        x265_convert_script::integrations::notify_library_changed(&cfg);
        x265_convert_script::notify::send_completion(
            &cfg,
            &format!("File converted: {}", file.display()),
        );
        return Ok(());
    }

    if cfg.actual_dir.as_os_str().is_empty() {
        eprintln!("Error: No directory specified. Use --input to define it.");
        return Err(String::new());
    }

    if !cfg.actual_dir.is_dir() {
        logging::error(format!(
            "Directory does not exist: {}",
            cfg.actual_dir.display()
        ));
        return Err(String::new());
    }

    let directory_result = files::process_directory(&cfg, &mut plugin_manager);
    match &directory_result {
        Ok(()) => x265_convert_script::notify::send_completion(
            &cfg,
            "Batch conversion finished successfully.",
        ),
        Err(error) => {
            if signals::triggered().is_none() {
                x265_convert_script::notify::send_completion(
                    &cfg,
                    &format!("Batch finished with errors: {error}"),
                );
            }
        }
    }
    if let Err(error) = directory_result {
        if signals::triggered().is_some() {
            backup::cleanup_temp_files(&cfg);
            return Err(error);
        }
        logging::debug(format!("Directory processing failed: {error}"));
        return Err(String::new());
    }
    Ok(())
}

fn list_plugins(share_path: &Path) -> Result<(), String> {
    let manager = plugins::PluginManager::new(share_path);
    let entries = manager.list().map_err(|error| {
        logging::error(error);
        String::new()
    })?;
    println!("Available plugins:");
    for entry in entries {
        if entry.description.is_empty() {
            println!("{}", entry.name);
        } else {
            println!("{} - {}", entry.name, entry.description);
        }
    }
    Ok(())
}

fn ensure_log_directories(cfg: &config::Config) {
    for path in [&cfg.log_file, &cfg.ffmpeg_log_file, &cfg.remaining_log] {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
    }
}

fn list_profiles(share_path: &Path) -> Result<(), String> {
    let directory = paths::profiles_dir(share_path);
    let entries = std::fs::read_dir(&directory).map_err(|_| {
        let message = "Profiles directory not found.".to_string();
        eprintln!("Error: {message}");
        String::new()
    })?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    println!("Available profiles:");
    for name in names {
        println!("{name}");
    }
    Ok(())
}

fn action_codec(file: &Path) -> Result<(), String> {
    if !file.is_file() {
        eprintln!("Error: File not found: {}", file.display());
        return Err(String::new());
    }
    let codec = ffmpeg::detect_codec(file);
    if codec.is_empty() {
        eprintln!("Error: Could not detect codec for: {}", file.display());
        return Err(String::new());
    }
    println!("{codec}");
    Ok(())
}

fn action_estimate_size(file: &Path, cfg: &config::Config) -> Result<(), String> {
    if !file.is_file() {
        eprintln!("Error: File not found: {}", file.display());
        return Err(String::new());
    }
    match ffmpeg::estimate_video_size(file, cfg) {
        Ok(size) => {
            println!("{size}");
            Ok(())
        }
        Err(_) => Err(String::new()),
    }
}

fn action_check_xattr(file: &Path) -> Result<(), String> {
    if xattrs::check_xattr_larger(file) {
        Ok(())
    } else {
        Err(String::new())
    }
}

fn action_clear_xattr(file: &Path, larger: bool) -> Result<(), String> {
    if !file.is_file() {
        logging::error(format!("File does not exist: {}", file.display()));
        return Err(String::new());
    }
    let result = if larger {
        xattrs::clear_xattr_larger(file)
    } else {
        xattrs::clear_xattr_skip(file)
    };
    result.map_err(|_| String::new())
}

fn executable_exists(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| {
        let candidate: PathBuf = dir.join(name);
        candidate
            .metadata()
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    })
}

fn check_dependencies() -> Result<(), String> {
    let dependencies = ["ffmpeg", "ffprobe"];
    let missing: Vec<&str> = dependencies
        .iter()
        .copied()
        .filter(|dependency| !executable_exists(dependency))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        logging::error(format!(
            "Missing required dependencies: {}",
            missing.join(", ")
        ));
        Err(String::new())
    }
}
