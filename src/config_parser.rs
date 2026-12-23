//! Parser for key=value configuration and profile files.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;

/// Read and parse a key=value file over a base map.
pub fn parse_values_file(
    path: &Path,
    base: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    parse_values_text(&contents, base).map_err(|error| format!("{}: {error}", path.display()))
}

/// Parse configuration text, expanding variables and quotes.
pub fn parse_values_text(
    contents: &str,
    base: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut values = base.clone();
    for (line_number, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((key, raw_value)) = line.split_once('=') else {
            return Err(format!(
                "Invalid configuration line {}: {}",
                line_number + 1,
                raw_line
            ));
        };
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(format!(
                "Invalid configuration key {}: {}",
                line_number + 1,
                key
            ));
        }
        let (value, should_expand) = parse_raw_value(raw_value);
        let value = if should_expand {
            expand_variables(&value, &values)
        } else {
            value
        };
        values.insert(key.to_string(), value);
    }
    Ok(values)
}

fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_raw_value(raw: &str) -> (String, bool) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut value = String::new();
        let mut escaped = false;
        for c in rest.chars() {
            if escaped {
                value.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                return (value, true);
            } else {
                value.push(c);
            }
        }
        return (value, true);
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return (rest[..end].to_string(), false);
        }
        return (rest.to_string(), false);
    }
    // Strip an unquoted comment that starts after whitespace.
    let mut value = String::new();
    let mut previous_whitespace = false;
    for c in trimmed.chars() {
        if c == '#' && (value.is_empty() || previous_whitespace) {
            break;
        }
        previous_whitespace = c.is_whitespace();
        value.push(c);
    }
    (value.trim_end().to_string(), true)
}

/// Expand $VAR and ${VAR:-default} references using values and environment.
pub fn expand_variables(input: &str, values: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '$' {
            result.push(chars[i]);
            i += 1;
            continue;
        }
        if i + 1 < chars.len() && chars[i + 1] == '{' {
            if let Some(relative_end) = chars[i + 2..].iter().position(|c| *c == '}') {
                let end = i + 2 + relative_end;
                let expression: String = chars[i + 2..end].iter().collect();
                let (name, default) = match expression.split_once(":-") {
                    Some((name, default)) => (name, Some(default)),
                    None => (expression.as_str(), None),
                };
                let looked_up = lookup_variable(name, values);
                match looked_up {
                    Some(value) if !value.is_empty() => result.push_str(&value),
                    _ => {
                        if let Some(default) = default {
                            result.push_str(&expand_variables(default, values));
                        }
                    }
                }
                i = end + 1;
                continue;
            }
        }
        if i + 1 < chars.len() && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            let mut end = i + 2;
            while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            let name: String = chars[i + 1..end].iter().collect();
            if let Some(value) = lookup_variable(&name, values) {
                result.push_str(&value);
            }
            i = end;
            continue;
        }
        result.push('$');
        i += 1;
    }
    result
}

fn lookup_variable(name: &str, values: &BTreeMap<String, String>) -> Option<String> {
    if let Some(value) = values.get(name) {
        return Some(value.clone());
    }
    env::var(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_inline(text: &str) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let (key, raw) = trimmed.split_once('=').unwrap();
            let (value, expand) = parse_raw_value(raw);
            let value = if expand {
                expand_variables(&value, &map)
            } else {
                value
            };
            map.insert(key.trim().to_string(), value);
        }
        map
    }

    #[test]
    fn expands_defaults_and_references() {
        let map = parse_inline(
            r#"
ACTUAL_DIR="/mnt/4TB/Multimedia"
BACKUP_DIR="${ACTUAL_DIR}/backup"
LOG_LEVEL="${X265_TEST_UNSET_LEVEL:-DEBUG}"
EXTRA_OPTS="-x265-params profile=main"
"#,
        );
        assert_eq!(map["ACTUAL_DIR"], "/mnt/4TB/Multimedia");
        assert_eq!(map["BACKUP_DIR"], "/mnt/4TB/Multimedia/backup");
        assert_eq!(map["LOG_LEVEL"], "DEBUG");
        assert_eq!(map["EXTRA_OPTS"], "-x265-params profile=main");
    }

    #[test]
    fn parses_single_quotes_without_expansion() {
        let (value, expand) = parse_raw_value("'${HOME}$x'");
        assert_eq!(value, "${HOME}$x");
        assert!(!expand);
    }

    #[test]
    fn strips_unquoted_comments() {
        let (value, _) = parse_raw_value("mkv # container");
        assert_eq!(value, "mkv");
    }
}
