use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Deserialize)]
pub struct FFprobeOutput {
    pub streams: Vec<Stream>,
    pub format: Format,
}

#[derive(Debug, Deserialize)]
pub struct Stream {
    pub codec_name: Option<String>,
    pub codec_type: String,
}

#[derive(Debug, Deserialize)]
pub struct Format {
    pub duration: Option<String>,
}

pub fn analyze_file(path: &Path) -> Result<FFprobeOutput> {
    let output = Command::new("ffprobe")
        .args([
            "-v", "quiet",
            "-print_format", "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .context("Failed to execute ffprobe")?;

    if !output.status.success() {
        anyhow::bail!("ffprobe failed for file: {:?}", path);
    }

    let probe: FFprobeOutput = serde_json::from_slice(&output.stdout)
        .context("Failed to parse ffprobe JSON output")?;

    Ok(probe)
}

pub fn get_duration(probe: &FFprobeOutput) -> Result<f64> {
    if let Some(dur_str) = &probe.format.duration {
        if dur_str == "N/A" {
            anyhow::bail!("Duration is N/A");
        }
        let dur: f64 = dur_str.parse().context("Invalid duration format")?;
        Ok(dur)
    } else {
        anyhow::bail!("No duration found in file");
    }
}
