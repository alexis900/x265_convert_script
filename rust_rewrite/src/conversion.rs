use crate::{backup, config::Config, ffmpeg, xattrs};
use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::{error, info, warn};

pub fn get_output_path(input: &Path, codec_suffix: &str, ext: &str) -> PathBuf {
    let stem = input.file_stem().unwrap().to_string_lossy().to_string();
    let mut base = stem.clone();
    for suffix in [".h264", ".x264", ".hevc", ".x265"] {
        if base.to_lowercase().ends_with(suffix) {
            base = base[..base.len()-suffix.len()].to_string();
        }
    }
    
    input.with_file_name(format!("{}.{}.{}", base, codec_suffix, ext))
}

pub fn process_file(file: &Path, cfg: &Config) -> Result<()> {
    info!("Processing file: {:?}", file);
    
    backup::create_backup(file, &cfg.backup_dir)?;
    
    let original_size = fs::metadata(file)?.len();
    
    let estimated_size = ffmpeg::estimate_video_size(file, cfg, &cfg.video_codec)?;
    
    let video_codec = if estimated_size > original_size {
        info!("Estimated size is larger than original. Using libx264 fallback.");
        "libx264".to_string()
    } else {
        cfg.video_codec.clone()
    };
    
    let suffix = if video_codec == "libx264" { "x264" } else { "x265" };
    let output_file = get_output_path(file, suffix, &cfg.output_extension);
    
    match ffmpeg::convert_video(file, &output_file, cfg, &video_codec) {
        Ok(_) => {
            info!("Conversion completed: {:?}", output_file);
            if ffmpeg::verify_quality(file, &output_file).unwrap_or(false) {
                info!("Quality verified. Deleting original file: {:?}", file);
                fs::remove_file(file).ok();
                backup::delete_backup(file, &cfg.backup_dir).ok();
            } else {
                warn!("Quality rejected. Keeping original.");
                xattrs::mark_xattr_skip(file).ok();
                fs::remove_file(&output_file).ok();
            }
        }
        Err(e) => {
            error!("Conversion failed: {}", e);
            if output_file.exists() {
                fs::remove_file(&output_file).ok();
            }
        }
    }
    
    Ok(())
}
