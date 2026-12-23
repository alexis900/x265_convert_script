use crate::logging::LogLevel;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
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
    pub cleanup_temp_files: bool,
    pub list_profiles: bool,
    pub profile: Option<String>,
}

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
            "--list-profiles" => cli.list_profiles = true,
            "--profile" => {
                let value = next_utf8(&mut iter, "--profile")?;
                cli.profile = Some(value);
            }
            text if text.starts_with("--profile=") => {
                cli.profile = Some(text["--profile=".len()..].to_string());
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

pub fn print_help(program: &str) {
    println!("Usage: {program} [options]");
    println!();
    println!("Options:");
    println!("  --help, -h                      Show this help message and exit");
    println!("  --version, -v                   Show script version and check for updates");
    println!("  --input, -i <file|directory>    Specify the file or directory to process (if is directory, overrides actual_dir)");
    println!("  --log-level <level>             Set log level (DEBUG, INFO, WARNING, ERROR)");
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
    println!();
    println!("Examples:");
    println!("  {program} --input /path/to/videos --log-level DEBUG");
    println!("  {program} --estimate-size /path/to/video.mp4");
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
        ]))
        .unwrap();
        assert_eq!(cli.input, Some(PathBuf::from("/videos")));
        assert_eq!(cli.log_level, Some(LogLevel::Info));
        assert_eq!(cli.profile.as_deref(), Some("fast"));
        assert_eq!(cli.codec, Some(PathBuf::from("/tmp/a.mkv")));
    }

    #[test]
    fn rejects_unknown_options_and_missing_values() {
        assert!(parse_args(os(&["--nope"])).is_err());
        assert!(parse_args(os(&["--input"])).is_err());
        assert!(parse_args(os(&["--log-level", "debug"])).is_err());
    }
}
