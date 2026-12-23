//! Subtitle stream inspection and language filtering.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
/// Subtitle stream index and normalized language tag.
pub struct SubtitleStream {
    pub index: u32,
    pub language: String,
}

fn ffprobe_output(args: &[&str], path: &Path) -> String {
    match Command::new("ffprobe").args(args).arg(path).output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

/// List subtitle streams with their stream index and language tag.
pub fn subtitle_streams(path: &Path) -> Vec<SubtitleStream> {
    let output = ffprobe_output(
        &[
            "-v",
            "error",
            "-select_streams",
            "s",
            "-show_entries",
            "stream=index:stream_tags=language",
            "-of",
            "csv=p=0",
        ],
        path,
    );
    parse_subtitle_streams(&output)
}

/// Parse `ffprobe` CSV output (`index,language`) into subtitle streams.
pub fn parse_subtitle_streams(text: &str) -> Vec<SubtitleStream> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.trim().split(',');
            let index = parts.next()?.trim().parse::<u32>().ok()?;
            let language = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            Some(SubtitleStream { index, language })
        })
        .collect()
}

/// Keep streams matching include languages and not matching exclude languages.
pub fn select_subtitle_streams(
    streams: &[SubtitleStream],
    include: &[String],
    exclude: &[String],
) -> Vec<SubtitleStream> {
    streams
        .iter()
        .filter(|stream| {
            let included = include.is_empty()
                || (!stream.language.is_empty() && include.contains(&stream.language));
            let excluded = !stream.language.is_empty() && exclude.contains(&stream.language);
            included && !excluded
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_filters_subtitle_streams() {
        let streams = parse_subtitle_streams("2,eng\n3,spa\n4,fre\n5\n");
        assert_eq!(streams.len(), 4);
        assert_eq!(
            streams[0],
            SubtitleStream {
                index: 2,
                language: "eng".into()
            }
        );
        assert_eq!(
            streams[3],
            SubtitleStream {
                index: 5,
                language: "".into()
            }
        );
        let selected = select_subtitle_streams(
            &streams,
            &["eng".to_string(), "spa".to_string()],
            &["fre".to_string()],
        );
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[1].language, "spa");
        let excluded = select_subtitle_streams(&streams, &[], &["eng".to_string()]);
        assert_eq!(excluded.len(), 3);
    }
}
