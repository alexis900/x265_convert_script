use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub preset: String,
    pub crf: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub subtitle_codec: Option<String>,
    pub output_extension: String,
    pub backup_dir: String,
}

impl Config {
    pub fn load() -> Result<Self> {
        // Try to load variables from global config first, then fallback to local
        if dotenvy::from_filename("/etc/x265_convert/preferences.conf").is_err() {
            dotenvy::from_filename("preferences.conf").ok();
        }
        
        Ok(Config {
            preset: std::env::var("PRESET").unwrap_or_else(|_| "medium".to_string()),
            crf: std::env::var("CRF").unwrap_or_else(|_| "23".to_string()),
            video_codec: std::env::var("VIDEO_CODEC").unwrap_or_else(|_| "libx265".to_string()),
            audio_codec: std::env::var("AUDIO_CODEC").unwrap_or_else(|_| "aac".to_string()),
            subtitle_codec: std::env::var("SUBTITLE_CODEC").ok(),
            output_extension: std::env::var("OUTPUT_EXTENSION").unwrap_or_else(|_| "mkv".to_string()),
            backup_dir: std::env::var("BACKUP_DIR").unwrap_or_else(|_| "/tmp/x265_backup".to_string()),
        })
    }
}
