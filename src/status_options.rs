//! Command-line options for the status_server binary.

use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Options {
    pub bind: String,
    pub watch_dir: PathBuf,
    pub status_file: PathBuf,
    pub converter_log: PathBuf,
    pub hook_token: String,
    pub plugins: Vec<String>,
    pub map_paths: Vec<(String, String)>,
    pub converter_bin: Option<PathBuf>,
}

/// Print usage, options and examples for status_server.
pub fn print_help() {
    println!("Usage: status_server [--bind ADDR] [--watch-dir DIR] [--status-file FILE] [--converter-log FILE]");
    println!("                     [--plugin NAME]... [--hook-token TOKEN] [--map-path FROM=TO]... [--converter-bin PATH]");
    println!();
    println!("Options:");
    println!("  --bind ADDR           Listen address (default 0.0.0.0:8099)");
    println!("  --watch-dir DIR       Library directory shown in the queue");
    println!("  --status-file FILE    Progress file written by convert_x265");
    println!("  --converter-log FILE  Converter log tailed by /logs and webhook jobs");
    println!("  --plugin NAME         Plugin passed to webhook-triggered conversions (repeatable)");
    println!("  --hook-token TOKEN    Require ?token=TOKEN on /hooks/sonarr and /hooks/radarr");
    println!("  --map-path FROM=TO    Map container path prefix to host path (repeatable)");
    println!("  --converter-bin PATH  convert_x265 binary for webhook jobs (default: sibling)");
    println!("  --help, -h            Show this help message and exit");
    println!();
    println!("Examples:");
    println!("  status_server --bind 0.0.0.0:8099 --watch-dir /mnt/4TB/Multimedia");
    println!("  status_server --plugin nvenc --hook-token SECRET --map-path /tv=/mnt/4TB/Multimedia/Series --map-path /movies=/mnt/4TB/Multimedia/Peliculas");
}

/// Parse status_server arguments and environment defaults.
pub fn parse_options() -> Options {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let mut options = Options {
        bind: env::var("X265_STATUS_BIND").unwrap_or_else(|_| "0.0.0.0:8099".to_string()),
        watch_dir: env::var("X265_WATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from("/mnt/4TB/Multimedia/Series/La que se avecina (2007)")
            }),
        status_file: env::var("X265_PROGRESS_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".log/x265_convert_script.log.progress")),
        converter_log: env::var("X265_CONVERTER_LOG")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(&home).join(".cache/x265_convert/converter-watcher.log")
            }),
        hook_token: env::var("X265_HOOK_TOKEN").unwrap_or_default(),
        plugins: Vec::new(),
        map_paths: Vec::new(),
        converter_bin: env::var_os("X265_CONVERTER_BIN").map(PathBuf::from),
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => {
                if let Some(value) = args.next() {
                    options.bind = value;
                }
            }
            "--watch-dir" => {
                if let Some(value) = args.next() {
                    options.watch_dir = PathBuf::from(value);
                }
            }
            "--status-file" => {
                if let Some(value) = args.next() {
                    options.status_file = PathBuf::from(value);
                }
            }
            "--converter-log" => {
                if let Some(value) = args.next() {
                    options.converter_log = PathBuf::from(value);
                }
            }
            "--plugin" => {
                if let Some(value) = args.next() {
                    options.plugins.push(value);
                }
            }
            "--hook-token" => {
                if let Some(value) = args.next() {
                    options.hook_token = value;
                }
            }
            "--map-path" => {
                if let Some(value) = args.next() {
                    if let Some((from, to)) = value.split_once('=') {
                        options.map_paths.push((from.to_string(), to.to_string()));
                    }
                }
            }
            "--converter-bin" => {
                if let Some(value) = args.next() {
                    options.converter_bin = Some(PathBuf::from(value));
                }
            }
            _ => {}
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_help_with_webhook_options() {
        print_help();
    }
}
