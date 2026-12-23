//! Runtime controls: pause/resume queue, stop current conversions and web settings.

use crate::config::Config;
use crate::signals;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Path of the pause flag file.
pub fn pause_path(cfg: &Config) -> PathBuf {
    cfg.control_dir.join("pause")
}

/// Return true while the queue is paused.
pub fn is_paused(cfg: &Config) -> bool {
    pause_path(cfg).is_file()
}

/// Pause or resume processing by creating/removing the pause flag.
pub fn set_paused(cfg: &Config, paused: bool) -> Result<(), String> {
    if paused {
        fs::create_dir_all(&cfg.control_dir).map_err(|error| {
            format!(
                "Could not create control directory {}: {error}",
                cfg.control_dir.display()
            )
        })?;
        fs::write(pause_path(cfg), b"paused\n")
            .map_err(|error| format!("Could not create pause flag: {error}"))
    } else {
        match fs::remove_file(pause_path(cfg)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("Could not remove pause flag: {error}")),
        }
    }
}

/// Block while paused, waking up periodically to check signals or resume.
pub fn wait_if_paused(cfg: &Config) {
    let mut logged = false;
    while is_paused(cfg) {
        if signals::triggered().is_some() {
            return;
        }
        if !logged {
            crate::logging::info("Queue paused; waiting for resume...");
            logged = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn proc_comm(pid: &str) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|value| value.trim().to_string())
}

/// Send SIGTERM to all running `convert_x265` processes.
pub fn stop_converters() -> usize {
    let Ok(entries) = fs::read_dir("/proc") else {
        return 0;
    };
    let mut stopped = 0;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if proc_comm(&pid).as_deref() == Some("convert_x265")
            && signals::send_signal(pid.parse::<u32>().unwrap_or(0), 15)
        {
            stopped += 1;
        }
    }
    stopped
}

/// Extract the value following a flag in a quality args list.
pub fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let index = args.iter().position(|item| item == flag)?;
    args.get(index + 1).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "x265-controls-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn pause_flag_roundtrip_and_flag_value() {
        let dir = temp_dir("pause");
        let mut cfg = Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.control_dir = dir.clone();
        assert!(!is_paused(&cfg));
        set_paused(&cfg, true).unwrap();
        assert!(is_paused(&cfg));
        set_paused(&cfg, false).unwrap();
        assert!(!is_paused(&cfg));
        let args = vec![
            "-preset".to_string(),
            "p5".to_string(),
            "-cq".to_string(),
            "21".to_string(),
        ];
        assert_eq!(flag_value(&args, "-preset"), Some("p5"));
        assert_eq!(flag_value(&args, "-cq"), Some("21"));
        assert_eq!(flag_value(&args, "-b:v"), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
