//! Audio stream inspection, language ordering and Latin Spanish filtering.

use crate::json::{self, Json};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
/// Audio stream index, normalized language tag and title.
pub struct AudioStream {
    pub index: u32,
    pub language: String,
    pub title: String,
}

fn tag_value(tags: Option<&Json>, key: &str) -> String {
    tags.and_then(|tags| tags.get(key))
        .and_then(Json::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// List audio streams with their stream index, language tag and title.
pub fn audio_streams(path: &Path) -> Vec<AudioStream> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index:stream_tags=language,title",
            "-of",
            "json",
        ])
        .arg(path)
        .output();
    match output {
        Ok(output) => parse_audio_streams_json(&String::from_utf8_lossy(&output.stdout)),
        Err(_) => Vec::new(),
    }
}

/// Parse `ffprobe` JSON output into audio streams.
pub fn parse_audio_streams_json(text: &str) -> Vec<AudioStream> {
    let Ok(Json::Object(root)) = json::parse(text) else {
        return Vec::new();
    };
    let streams = root
        .iter()
        .find(|(key, _)| key == "streams")
        .map(|(_, value)| value);
    let Some(Json::Array(items)) = streams else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let index = match item.get("index")? {
                Json::Number(value) => value.parse::<u32>().ok()?,
                _ => return None,
            };
            let tags = item.get("tags");
            Some(AudioStream {
                index,
                language: tag_value(tags, "language"),
                title: tag_value(tags, "title"),
            })
        })
        .collect()
}

/// Return true for Latin American Spanish audio tracks (by language tag or title).
pub fn is_latin_spanish(stream: &AudioStream) -> bool {
    let language = stream.language.trim().to_ascii_lowercase();
    let title = stream.title.trim().to_ascii_lowercase();
    if language.ends_with("-419") {
        return true;
    }
    let spanish_language =
        language.is_empty() || language == "spa" || language == "es" || language.starts_with("es-");
    if !spanish_language {
        return false;
    }
    title.contains("latino")
        || title.contains("latam")
        || title.contains("latin am")
        || title.contains("es-419")
}

/// Filter Latin Spanish tracks when requested and reorder by preferred language
/// order; unmatched tracks keep their original relative order at the end.
pub fn order_audio_streams(
    streams: &[AudioStream],
    order: &[String],
    exclude_latin_spanish: bool,
) -> Vec<AudioStream> {
    let filtered: Vec<AudioStream> = if exclude_latin_spanish {
        let kept: Vec<AudioStream> = streams
            .iter()
            .filter(|stream| !is_latin_spanish(stream))
            .cloned()
            .collect();
        if kept.is_empty() {
            streams.to_vec()
        } else {
            kept
        }
    } else {
        streams.to_vec()
    };
    let mut ordered = Vec::with_capacity(filtered.len());
    let mut used = vec![false; filtered.len()];
    for language in order {
        let wanted = language.trim().to_ascii_lowercase();
        if wanted.is_empty() {
            continue;
        }
        for (position, stream) in filtered.iter().enumerate() {
            if !used[position] && stream.language == wanted {
                ordered.push(stream.clone());
                used[position] = true;
            }
        }
    }
    for (position, stream) in filtered.iter().enumerate() {
        if !used[position] {
            ordered.push(stream.clone());
        }
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_and_excludes_latin_spanish_by_default() {
        let json = r#"{"streams":[
            {"index":1,"tags":{"language":"spa","title":"Castellano"}},
            {"index":2,"tags":{"language":"spa","title":"Español Latino"}},
            {"index":3,"tags":{"language":"eng","title":"English"}}
        ]}"#;
        let streams = parse_audio_streams_json(json);
        assert_eq!(streams.len(), 3);
        assert_eq!(streams[0].index, 1);
        assert_eq!(streams[1].title, "español latino");
        assert!(is_latin_spanish(&streams[1]));
        assert!(!is_latin_spanish(&streams[0]));
        let order = vec!["spa".to_string()];
        let filtered = order_audio_streams(&streams, &order, true);
        let indexes: Vec<u32> = filtered.iter().map(|stream| stream.index).collect();
        assert_eq!(indexes, vec![1, 3]);
        let all = order_audio_streams(&streams, &[], false);
        assert_eq!(all.len(), 3);
        let forced_order = order_audio_streams(&streams, &order, false);
        let indexes: Vec<u32> = forced_order.iter().map(|stream| stream.index).collect();
        assert_eq!(indexes, vec![1, 2, 3]);
    }

    #[test]
    fn keeps_latin_audio_when_it_is_the_only_track() {
        let json = r#"{"streams":[
            {"index":1,"tags":{"language":"spa","title":"Español (Latinoamérica)"}}
        ]}"#;
        let streams = parse_audio_streams_json(json);
        let result = order_audio_streams(&streams, &[], true);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].index, 1);
    }
}
