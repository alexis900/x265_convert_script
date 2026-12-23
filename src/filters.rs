//! Parsing helpers for import filters and numeric settings.

/// Parse a human-readable size (`100MB`, `1.5GB`, `500K`, plain bytes).
pub fn parse_size_bytes(input: &str) -> Result<u64, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Empty size value".to_string());
    }
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let number = text[..split]
        .parse::<f64>()
        .map_err(|_| format!("Invalid size value: {input}"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(format!("Invalid size value: {input}"));
    }
    let unit = text[split..].trim().to_ascii_lowercase();
    let multiplier = match unit.as_str() {
        "" | "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return Err(format!("Unknown size unit in: {input}")),
    };
    Ok((number * multiplier).round() as u64)
}

/// Parse a duration (`30d`, `12h`, `45m`, `90s`, plain seconds).
pub fn parse_age_seconds(input: &str) -> Result<u64, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Empty age value".to_string());
    }
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let number = text[..split]
        .parse::<f64>()
        .map_err(|_| format!("Invalid age value: {input}"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(format!("Invalid age value: {input}"));
    }
    let unit = text[split..].trim().to_ascii_lowercase();
    let multiplier = match unit.as_str() {
        "" | "s" | "sec" => 1.0,
        "m" | "min" => 60.0,
        "h" | "hr" => 3600.0,
        "d" | "day" => 86400.0,
        "w" | "week" => 604800.0,
        _ => return Err(format!("Unknown age unit in: {input}")),
    };
    Ok((number * multiplier).round() as u64)
}

/// Parse a comma/space separated extension list, normalizing to lowercase without dots.
pub fn parse_extensions(input: &str) -> Result<Vec<String>, String> {
    let extensions: Vec<String> = input
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|part| part.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if extensions.is_empty() {
        return Err("Extension list is empty".to_string());
    }
    if extensions
        .iter()
        .any(|ext| !ext.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(format!("Invalid extension list: {input}"));
    }
    Ok(extensions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size_bytes("1024").unwrap(), 1024);
        assert_eq!(parse_size_bytes("100MB").unwrap(), 104_857_600);
        assert_eq!(parse_size_bytes("1.5GB").unwrap(), 1_610_612_736);
        assert!(parse_size_bytes("12XB").is_err());
        assert!(parse_size_bytes("").is_err());
    }

    #[test]
    fn parses_ages() {
        assert_eq!(parse_age_seconds("30s").unwrap(), 30);
        assert_eq!(parse_age_seconds("5m").unwrap(), 300);
        assert_eq!(parse_age_seconds("2h").unwrap(), 7200);
        assert_eq!(parse_age_seconds("1d").unwrap(), 86400);
        assert!(parse_age_seconds("2x").is_err());
    }

    #[test]
    fn parses_extension_lists() {
        assert_eq!(
            parse_extensions("mkv, .MP4 m4v").unwrap(),
            vec!["mkv", "mp4", "m4v"]
        );
        assert!(parse_extensions("mkv,bad/ext").is_err());
        assert!(parse_extensions(" , ").is_err());
    }
}
