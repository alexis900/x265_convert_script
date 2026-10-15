use crate::config::Config;
use crate::ffprobe;
use anyhow::{Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;
use tracing::{error, info};

pub fn verify_quality(input: &Path, output: &Path) -> Result<bool> {
    let tolerance = 0.5;
    
    let in_probe = ffprobe::analyze_file(input)?;
    let out_probe = ffprobe::analyze_file(output)?;
    
    let in_dur = ffprobe::get_duration(&in_probe)?;
    let out_dur = ffprobe::get_duration(&out_probe)?;
    
    let diff = (in_dur - out_dur).abs();
    
    if diff < tolerance {
        info!("Duration matches within tolerance ({} s)", tolerance);
        // Basic safety check: output has video
        let has_video = out_probe.streams.iter().any(|s| s.codec_type == "video");
        if has_video {
            return Ok(true);
        } else {
            error!("Output file has no video stream!");
            return Ok(false);
        }
    } else {
        info!("Duration differs by more than {} s (diff: {})", tolerance, diff);
        Ok(false)
    }
}

pub fn convert_video(input: &Path, output: &Path, cfg: &Config, video_codec: &str) -> Result<()> {
    info!("Converting video: {:?}", input);
    
    let probe = ffprobe::analyze_file(input)?;
    let has_subtitles = probe.streams.iter().any(|s| s.codec_type == "subtitle");
    
    let mut args = vec![
        "-y", "-i", input.to_str().unwrap(),
        "-map", "0",
        "-c:v", video_codec,
        "-preset", &cfg.preset,
        "-crf", &cfg.crf,
        "-c:a", &cfg.audio_codec,
    ];
    
    if has_subtitles {
        if let Some(sub) = &cfg.subtitle_codec {
            args.push("-c:s");
            args.push(sub);
        } else {
            args.push("-c:s");
            args.push("copy");
        }
    } else {
        args.push("-sn");
    }
    
    args.push(output.to_str().unwrap());
    
    let status = Command::new("ffmpeg")
        .args(&args)
        .status()?;
        
    if status.success() {
        info!("Conversion successful: {:?}", output);
        Ok(())
    } else {
        anyhow::bail!("ffmpeg conversion failed");
    }
}

pub fn estimate_video_size(input: &Path, cfg: &Config, video_codec: &str) -> Result<u64> {
    let probe = ffprobe::analyze_file(input)?;
    let total_duration = ffprobe::get_duration(&probe)? as u64;
    
    if total_duration == 0 {
        anyhow::bail!("Invalid duration");
    }
    
    let part_duration = 5;
    let total_parts = 5;
    let mut total_size: u64 = 0;
    
    let temp_dir = tempdir()?;
    
    info!("Estimating size for: {:?}", input);
    
    for i in 0..total_parts {
        let tmp_out = temp_dir.path().join(format!("part_{}.mkv", i));
        let start_time = (i * part_duration).to_string();
        let part_dur_str = part_duration.to_string();
        
        // Fast seeking! -ss before -i
        let mut args = vec![
            "-y", "-nostdin",
            "-ss", &start_time,
            "-i", input.to_str().unwrap(),
            "-t", &part_dur_str,
            "-c:v", video_codec,
            "-preset", &cfg.preset,
            "-crf", &cfg.crf,
            "-c:a", &cfg.audio_codec,
            "-sn", "-f", "matroska",
        ];
        
        args.push(tmp_out.to_str().unwrap());
        
        let status = Command::new("ffmpeg")
            .args(&args)
            .status()?;
            
        if !status.success() {
            anyhow::bail!("Error converting part {}", i);
        }
        
        let size = fs::metadata(&tmp_out)?.len();
        total_size += size;
    }
    
    let estimated = (total_size * total_duration) / (part_duration as u64 * total_parts as u64);
    info!("Estimated size: {} bytes", estimated);
    Ok(estimated)
}
