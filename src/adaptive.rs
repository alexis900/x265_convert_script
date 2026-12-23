//! Adaptive CRF and preset selection based on ffprobe metadata.
//!
//! Rules for `auto` values:
//! - Preset: `medium` for high bitrate (>=10 Mbps) or >=1440p, otherwise `slow`.
//! - CRF base by height: 2160p+ => 24, 1440p+ => 23, 1080p+ => 22,
//!   720p+ => 21, 480p+ => 20, smaller => 19.
//! - Low bitrate (<1.5 Mbps) lowers CRF by 1; very high bitrate (>20 Mbps)
//!   raises CRF by 1, clamped to 18..26.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// Metadata extracted from the first video stream.
pub struct VideoMetadata {
    pub width: u32,
    pub height: u32,
    pub bitrate_bps: u64,
    pub codec: String,
}

/// Extract basic video metadata with ffprobe.
pub fn probe_metadata(path: &Path) -> VideoMetadata {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,bit_rate,codec_name:format=bit_rate",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output();
    let Ok(output) = output else {
        return VideoMetadata::default();
    };
    parse_metadata_output(&String::from_utf8_lossy(&output.stdout))
}

/// Parse `ffprobe` default key=value output.
pub fn parse_metadata_output(text: &str) -> VideoMetadata {
    let mut metadata = VideoMetadata::default();
    let mut stream_bitrate = 0u64;
    let mut format_bitrate = 0u64;
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        match key {
            "width" => metadata.width = value.parse().unwrap_or(0),
            "height" => metadata.height = value.parse().unwrap_or(0),
            "bit_rate" => {
                let parsed = value.parse().unwrap_or(0);
                if format_bitrate == 0 && stream_bitrate == 0 {
                    stream_bitrate = parsed;
                } else {
                    format_bitrate = parsed;
                }
            }
            "codec_name" => metadata.codec = value.to_string(),
            _ => {}
        }
    }
    // ffprobe prints stream entries first and format bit_rate last.
    if format_bitrate > 0 {
        metadata.bitrate_bps = format_bitrate;
    } else {
        metadata.bitrate_bps = stream_bitrate;
    }
    metadata
}

/// Resolve `preset`/`crf` values, replacing literal `auto` using metadata.
pub fn resolve_quality(preset: &str, crf: &str, metadata: &VideoMetadata) -> (String, String) {
    let resolved_preset = if preset.eq_ignore_ascii_case("auto") {
        if metadata.height >= 1440
            || metadata.bitrate_bps >= 10_000_000
            || (metadata.height == 0 && metadata.bitrate_bps == 0)
        {
            "medium".to_string()
        } else {
            "slow".to_string()
        }
    } else {
        preset.to_string()
    };
    let resolved_crf = if crf.eq_ignore_ascii_case("auto") {
        let base: i32 = match metadata.height {
            h if h >= 2160 => 24,
            h if h >= 1440 => 23,
            h if h >= 1080 => 22,
            h if h >= 720 => 21,
            h if h >= 480 => 20,
            h if h > 0 => 19,
            _ => 22,
        };
        let adjustment = if metadata.bitrate_bps > 0 && metadata.bitrate_bps < 1_500_000 {
            -1
        } else if metadata.bitrate_bps > 20_000_000 {
            1
        } else {
            0
        };
        (base + adjustment).clamp(18, 26).to_string()
    } else {
        crf.to_string()
    };
    (resolved_preset, resolved_crf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_metadata_and_prefers_format_bitrate() {
        let meta = parse_metadata_output(
            "codec_name=h264\nwidth=1920\nheight=1080\nbit_rate=4000000\nbit_rate=6000000\n",
        );
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
        assert_eq!(meta.codec, "h264");
        assert_eq!(meta.bitrate_bps, 6_000_000);
    }

    #[test]
    fn resolves_auto_preset_and_crf_by_resolution() {
        let hd = VideoMetadata {
            width: 1920,
            height: 1080,
            bitrate_bps: 5_000_000,
            codec: "h264".into(),
        };
        assert_eq!(
            resolve_quality("auto", "auto", &hd),
            ("slow".into(), "22".into())
        );
        let uhd = VideoMetadata {
            width: 3840,
            height: 2160,
            bitrate_bps: 15_000_000,
            codec: "h264".into(),
        };
        assert_eq!(
            resolve_quality("auto", "auto", &uhd),
            ("medium".into(), "24".into())
        );
        let low = VideoMetadata {
            width: 640,
            height: 480,
            bitrate_bps: 1_000_000,
            codec: "h264".into(),
        };
        assert_eq!(
            resolve_quality("AUTO", "AUTO", &low),
            ("slow".into(), "19".into())
        );
        let custom = resolve_quality("fast", "23", &hd);
        assert_eq!(custom, ("fast".into(), "23".into()));
        let unknown = resolve_quality("auto", "auto", &VideoMetadata::default());
        assert_eq!(unknown, ("medium".into(), "22".into()));
    }
}
