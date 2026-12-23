//! Command-line parsing, validation and help output for convert_x265.

use crate::logging::LogLevel;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
/// Parsed command-line options.
pub struct Cli {
    pub help: bool,
    pub version: bool,
    pub input: Option<PathBuf>,
    pub codec: Option<PathBuf>,
    pub log_level: Option<LogLevel>,
    pub estimate_size: Option<PathBuf>,
    pub check_xattr: Option<PathBuf>,
    pub clear_xattr_larger: Option<PathBuf>,
    pub clear_xattr_skip: Option<PathBuf>,
    pub parallel: Option<usize>,
    pub cleanup_temp_files: bool,
    pub list_profiles: bool,
    pub profile: Option<String>,
    pub list_plugins: bool,
    pub no_plugins: bool,
    pub plugins: Vec<String>,
    pub output: Option<PathBuf>,
    pub extensions: Option<Vec<String>>,
    pub min_size: Option<u64>,
    pub max_age: Option<u64>,
    pub preset: Option<String>,
    pub crf: Option<String>,
    pub max_cpu: Option<u8>,
    pub auto_update: bool,
    pub rollback_update: bool,
    pub verbose: bool,
    pub worker_slot: Option<usize>,
    pub watch: bool,
    pub watch_stable: Option<u64>,
}

/// Parse CLI arguments into [`Cli`], validating values and ranges.
pub fn parse_args<I>(args: I) -> Result<Cli, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut cli = Cli::default();
    let mut iter = args.into_iter();
    while let Some(argument) = iter.next() {
        let Some(text) = argument.to_str() else {
            return Err("Invalid non-UTF-8 argument.".to_string());
        };

        match text {
            "-h" | "--help" => cli.help = true,
            "-v" | "--version" => cli.version = true,
            "-i" | "--input" => {
                cli.input = Some(PathBuf::from(next_value(&mut iter, "--input")?));
            }
            text if text.starts_with("--input=") => {
                cli.input = Some(PathBuf::from(&text["--input=".len()..]));
            }
            "-c" | "--codec" => {
                cli.codec = Some(PathBuf::from(next_value(&mut iter, "--codec")?));
            }
            text if text.starts_with("--codec=") => {
                cli.codec = Some(PathBuf::from(&text["--codec=".len()..]));
            }
            "--log-level" => {
                let value = next_utf8(&mut iter, "--log-level")?;
                cli.log_level = Some(parse_log_level(&value)?);
            }
            text if text.starts_with("--log-level=") => {
                cli.log_level = Some(parse_log_level(&text["--log-level=".len()..])?);
            }
            "--parallel" => {
                let value = next_utf8(&mut iter, "--parallel")?;
                cli.parallel = Some(parse_parallel(&value)?);
            }
            text if text.starts_with("--parallel=") => {
                cli.parallel = Some(parse_parallel(&text["--parallel=".len()..])?);
            }
            "--estimate-size" => {
                cli.estimate_size = Some(PathBuf::from(next_value(&mut iter, "--estimate-size")?));
            }
            text if text.starts_with("--estimate-size=") => {
                cli.estimate_size = Some(PathBuf::from(&text["--estimate-size=".len()..]));
            }
            "--check-xattr" => {
                cli.check_xattr = Some(PathBuf::from(next_value(&mut iter, "--check-xattr")?));
            }
            text if text.starts_with("--check-xattr=") => {
                cli.check_xattr = Some(PathBuf::from(&text["--check-xattr=".len()..]));
            }
            "--clear-xattr-larger" => {
                cli.clear_xattr_larger = Some(PathBuf::from(next_value(
                    &mut iter,
                    "--clear-xattr-larger",
                )?));
            }
            text if text.starts_with("--clear-xattr-larger=") => {
                cli.clear_xattr_larger =
                    Some(PathBuf::from(&text["--clear-xattr-larger=".len()..]));
            }
            "--clear-xattr-skip" => {
                cli.clear_xattr_skip =
                    Some(PathBuf::from(next_value(&mut iter, "--clear-xattr-skip")?));
            }
            text if text.starts_with("--clear-xattr-skip=") => {
                cli.clear_xattr_skip = Some(PathBuf::from(&text["--clear-xattr-skip=".len()..]));
            }
            "--cleanup-temp-files" => cli.cleanup_temp_files = true,
            "-o" | "--output" => {
                cli.output = Some(PathBuf::from(next_value(&mut iter, "--output")?));
            }
            text if text.starts_with("--output=") => {
                cli.output = Some(PathBuf::from(&text["--output=".len()..]));
            }
            "--ext" => {
                let value = next_utf8(&mut iter, "--ext")?;
                cli.extensions = Some(crate::filters::parse_extensions(&value)?);
            }
            text if text.starts_with("--ext=") => {
                cli.extensions = Some(crate::filters::parse_extensions(&text["--ext=".len()..])?);
            }
            "--min-size" => {
                let value = next_utf8(&mut iter, "--min-size")?;
                cli.min_size = Some(crate::filters::parse_size_bytes(&value)?);
            }
            text if text.starts_with("--min-size=") => {
                cli.min_size = Some(crate::filters::parse_size_bytes(
                    &text["--min-size=".len()..],
                )?);
            }
            "--max-age" => {
                let value = next_utf8(&mut iter, "--max-age")?;
                cli.max_age = Some(crate::filters::parse_age_seconds(&value)?);
            }
            text if text.starts_with("--max-age=") => {
                cli.max_age = Some(crate::filters::parse_age_seconds(
                    &text["--max-age=".len()..],
                )?);
            }
            "--preset" => cli.preset = Some(next_utf8(&mut iter, "--preset")?),
            text if text.starts_with("--preset=") => {
                cli.preset = Some(text["--preset=".len()..].to_string());
            }
            "--crf" => cli.crf = Some(next_utf8(&mut iter, "--crf")?),
            text if text.starts_with("--crf=") => {
                cli.crf = Some(text["--crf=".len()..].to_string());
            }
            "--max-cpu" => {
                let value = next_utf8(&mut iter, "--max-cpu")?;
                cli.max_cpu = Some(parse_max_cpu(&value)?);
            }
            text if text.starts_with("--max-cpu=") => {
                cli.max_cpu = Some(parse_max_cpu(&text["--max-cpu=".len()..])?);
            }
            "--auto-update" => cli.auto_update = true,
            "--rollback-update" => cli.rollback_update = true,
            "--verbose" => cli.verbose = true,
            "--watch" => cli.watch = true,
            "--watch-stable" => {
                let value = next_utf8(&mut iter, "--watch-stable")?;
                cli.watch_stable = Some(parse_u64_arg("--watch-stable", &value)?);
            }
            text if text.starts_with("--watch-stable=") => {
                cli.watch_stable = Some(parse_u64_arg(
                    "--watch-stable",
                    &text["--watch-stable=".len()..],
                )?);
            }
            "--worker-slot" => {
                let value = next_utf8(&mut iter, "--worker-slot")?;
                cli.worker_slot = Some(parse_worker_slot(&value)?);
            }
            text if text.starts_with("--worker-slot=") => {
                cli.worker_slot = Some(parse_worker_slot(&text["--worker-slot=".len()..])?);
            }
            "--list-profiles" => cli.list_profiles = true,
            "--profile" => {
                let value = next_utf8(&mut iter, "--profile")?;
                cli.profile = Some(value);
            }
            text if text.starts_with("--profile=") => {
                cli.profile = Some(text["--profile=".len()..].to_string());
            }
            "--list-plugins" => cli.list_plugins = true,
            "--no-plugins" => cli.no_plugins = true,
            "--plugin" => {
                let value = next_utf8(&mut iter, "--plugin")?;
                cli.plugins.push(value);
            }
            text if text.starts_with("--plugin=") => {
                cli.plugins.push(text["--plugin=".len()..].to_string());
            }
            "--" => {
                if iter.next().is_some() {
                    return Err("Unexpected positional argument.".to_string());
                }
                break;
            }
            unknown => {
                return Err(format!("Unknown option: {unknown}"));
            }
        }
    }
    Ok(cli)
}

fn next_value(iter: &mut impl Iterator<Item = OsString>, option: &str) -> Result<OsString, String> {
    iter.next()
        .ok_or_else(|| format!("{option} requires an argument."))
}

fn next_utf8(iter: &mut impl Iterator<Item = OsString>, option: &str) -> Result<String, String> {
    let value = next_value(iter, option)?;
    value
        .into_string()
        .map_err(|_| format!("{option} requires a valid UTF-8 argument."))
}

fn parse_log_level(value: &str) -> Result<LogLevel, String> {
    LogLevel::parse(value).ok_or_else(|| {
        format!("Invalid log level: {value}. Valid levels: DEBUG, INFO, WARNING, ERROR.")
    })
}

fn parse_u64_arg(name: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("Invalid value for {name}: {value}"))
}

fn parse_worker_slot(value: &str) -> Result<usize, String> {
    let slot = value
        .parse::<usize>()
        .map_err(|_| format!("Invalid worker slot: {value}"))?;
    if slot > 999 {
        return Err("Worker slot must be between 0 and 999.".to_string());
    }
    Ok(slot)
}

fn parse_max_cpu(value: &str) -> Result<u8, String> {
    let percent = value
        .parse::<u8>()
        .map_err(|_| format!("Invalid max CPU percentage: {value}"))?;
    if percent > 100 {
        return Err("Max CPU percentage must be between 0 and 100.".to_string());
    }
    Ok(percent)
}

fn parse_parallel(value: &str) -> Result<usize, String> {
    let count = value
        .parse::<usize>()
        .map_err(|_| format!("Invalid parallel value: {value}"))?;
    if !(1..=8).contains(&count) {
        return Err("Parallel value must be between 1 and 8.".to_string());
    }
    Ok(count)
}

/// Print usage, options and examples for convert_x265.
pub fn print_help(program: &str) {
    println!("Usage: {program} [options]");
    println!();
    println!("Options:");
    println!("  --help, -h                      Show this help message and exit");
    println!("  --version, -v                   Show script version and check for updates");
    println!("  --input, -i <file|directory>    Specify the file or directory to process (if is directory, overrides actual_dir)");
    println!("  --log-level <level>             Set log level (DEBUG, INFO, WARNING, ERROR)");
    println!("  --parallel <n>                  Number of simultaneous conversions (1-8)");
    println!(
        "  --estimate-size <file>          Estimate the size after H265 conversion for a file"
    );
    println!("  --codec <file>                  Detect and print the codec for a file");
    println!(
        "  --check-xattr <file>            Check if the xattr user.larger is present on a file"
    );
    println!("  --clear-xattr-larger <file>     Remove the xattr user.larger from a file");
    println!("  --clear-xattr-skip <file>       Remove the xattr user.skip from a file");
    println!(
        "  --cleanup-temp-files            Clean up temporary files created during processing"
    );
    println!("  --list-profiles                 List available profiles");
    println!("  --profile <name>                Load a configuration profile");
    println!(
        "  --preset <value|auto>           Override encoding preset (auto adapts to metadata)"
    );
    println!("  --crf <value|auto>              Override CRF quality (auto adapts to metadata)");
    println!("  --plugin <name>                 Enable a plugin from plugins/ (repeatable)");
    println!("  --no-plugins                    Ignore plugins configured in preferences.conf");
    println!("  --list-plugins                  List available plugins");
    println!("  -o, --output <directory>        Write converted files to this output directory");
    println!("  --ext <list>                    Process only these extensions (e.g. mkv,mp4)");
    println!("  --min-size <size>               Skip files smaller than this size (e.g. 100MB)");
    println!("  --max-age <duration>            Process files modified within this age (e.g. 30d)");
    println!(
        "  --max-cpu <percent>             Pause ffmpeg while CPU usage exceeds this threshold"
    );
    println!("  --auto-update                   Download and apply a newer verified release");
    println!("  --rollback-update               Restore the previous executable from .old backup");
    println!("  --verbose                       Enable DEBUG logging");
    println!("  --watch                         Keep scanning for new files instead of exiting");
    println!("  --watch-stable <seconds>        Wait until a new file is stable before converting");
    println!();
    println!("Examples:");
    println!("  {program} --input /path/to/videos --log-level DEBUG");
    println!("  {program} --estimate-size /path/to/video.mp4");
    println!(
        "  {program} --input /videos --output /converted --ext mkv,mp4 --parallel 4 --max-cpu 75"
    );
    println!("  {program} --input /videos --preset auto --crf auto --max-age 7d --min-size 50MB");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_all_supported_options() {
        let cli = parse_args(os(&[
            "--input",
            "/videos",
            "--log-level",
            "INFO",
            "--profile=fast",
            "--codec=/tmp/a.mkv",
            "--output",
            "/out",
            "--ext=mkv,mp4",
            "--min-size",
            "100MB",
            "--max-age=30d",
            "--preset",
            "auto",
            "--crf=auto",
            "--max-cpu=75",
            "--auto-update",
            "--rollback-update",
            "--verbose",
        ]))
        .unwrap();
        assert_eq!(cli.input, Some(PathBuf::from("/videos")));
        assert_eq!(cli.log_level, Some(LogLevel::Info));
        assert_eq!(cli.profile.as_deref(), Some("fast"));
        assert_eq!(cli.codec, Some(PathBuf::from("/tmp/a.mkv")));
        assert_eq!(cli.output, Some(PathBuf::from("/out")));
        assert_eq!(cli.extensions, Some(vec!["mkv".into(), "mp4".into()]));
        assert_eq!(cli.min_size, Some(104_857_600));
        assert_eq!(cli.max_age, Some(2_592_000));
        assert_eq!(cli.preset.as_deref(), Some("auto"));
        assert_eq!(cli.crf.as_deref(), Some("auto"));
        assert_eq!(cli.max_cpu, Some(75));
        assert!(cli.auto_update && cli.rollback_update && cli.verbose);
    }

    #[test]
    fn rejects_unknown_options_and_missing_values() {
        assert!(parse_args(os(&["--nope"])).is_err());
        assert!(parse_args(os(&["--input"])).is_err());
        assert!(parse_args(os(&["--log-level", "debug"])).is_err());
    }
}
