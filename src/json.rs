//! Minimal dependency-free JSON parser used for Sonarr/Radarr webhooks.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Look up an object member by key.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Return the string value, if this is a JSON string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }
}

/// Parse a complete JSON document.
pub fn parse(input: &str) -> Result<Json, String> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let value = parser.value()?;
    parser.whitespace();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing data at byte {}", parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn whitespace(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.whitespace();
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let value = self.bytes.get(self.pos).copied();
        if value.is_some() {
            self.pos += 1;
        }
        value
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal(b"true", Json::Bool(true)),
            Some(b'f') => self.literal(b"false", Json::Bool(false)),
            Some(b'n') => self.literal(b"null", Json::Null),
            Some(byte) if byte == b'-' || byte.is_ascii_digit() => self.number(),
            Some(other) => Err(format!("unexpected byte {} at {}", other, self.pos)),
            None => Err("unexpected end of JSON".to_string()),
        }
    }

    fn literal(&mut self, expected: &[u8], value: Json) -> Result<Json, String> {
        if self.bytes.get(self.pos..self.pos + expected.len()) == Some(expected) {
            self.pos += expected.len();
            Ok(value)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while self.bytes.get(self.pos).is_some_and(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E')
        }) {
            self.pos += 1;
        }
        Ok(Json::Number(
            String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned(),
        ))
    }

    fn string(&mut self) -> Result<String, String> {
        if self.next() != Some(b'"') {
            return Err("expected string".to_string());
        }
        let mut out = String::new();
        loop {
            let Some(byte) = self.next() else {
                return Err("unterminated string".to_string());
            };
            match byte {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(escaped) = self.next() else {
                        return Err("unterminated escape".to_string());
                    };
                    match escaped {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "short unicode escape".to_string())?;
                            let code = u32::from_str_radix(
                                std::str::from_utf8(hex).map_err(|error| error.to_string())?,
                                16,
                            )
                            .map_err(|error| error.to_string())?;
                            self.pos += 4;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        other => {
                            return Err(format!("invalid escape \\{}", other as char));
                        }
                    }
                }
                other if other < 0x20 => {
                    return Err(format!("control byte in string at {}", self.pos));
                }
                other => {
                    // Preserve UTF-8 multibyte sequences by decoding from source bytes.
                    let start = self.pos - 1;
                    if other < 0x80 {
                        out.push(other as char);
                    } else {
                        let width = if other & 0xE0 == 0xC0 {
                            2
                        } else if other & 0xF0 == 0xE0 {
                            3
                        } else {
                            4
                        };
                        let slice = self
                            .bytes
                            .get(start..start + width)
                            .ok_or_else(|| "truncated UTF-8 sequence".to_string())?;
                        out.push_str(
                            std::str::from_utf8(slice).map_err(|error| error.to_string())?,
                        );
                        self.pos = start + width;
                    }
                }
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.next();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.next();
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.whitespace();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => return Ok(Json::Array(items)),
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.next();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.next();
            return Ok(Json::Object(entries));
        }
        loop {
            self.whitespace();
            let key = self.string()?;
            self.whitespace();
            if self.next() != Some(b':') {
                return Err(format!("expected ':' at {}", self.pos));
            }
            let value = self.value()?;
            entries.push((key, value));
            self.whitespace();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => return Ok(Json::Object(entries)),
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_webhook_payload() {
        let payload = r#"{"eventType":"Download","episodeFile":{"path":"/tv/Show/S01E01.mkv","relativePath":"S01E01.mkv"},"series":{"path":"/tv/Show"},"n":1,"ok":true}"#;
        let value = parse(payload).unwrap();
        assert_eq!(
            value.get("eventType").and_then(Json::as_str),
            Some("Download")
        );
        assert_eq!(
            value
                .get("episodeFile")
                .and_then(|file| file.get("path"))
                .and_then(Json::as_str),
            Some("/tv/Show/S01E01.mkv")
        );
    }

    #[test]
    fn parses_pretty_printed_json_with_escaped_backslashes() {
        let payload = "{\n  \"series\": {\n    \"path\": \"C:\\\\testpath\"\n  },\n  \"tags\": [\n    \"test-tag\"\n  ],\n  \"eventType\": \"Test\"\n}";
        let value = parse(payload).unwrap();
        assert_eq!(
            value
                .get("series")
                .and_then(|series| series.get("path"))
                .and_then(Json::as_str),
            Some("C:\\testpath")
        );
        assert_eq!(value.get("eventType").and_then(Json::as_str), Some("Test"));
    }

    #[test]
    fn handles_escapes_and_errors() {
        assert_eq!(
            parse(r#""a\"b\u00e9""#).unwrap(),
            Json::String("a\"bé".into())
        );
        assert!(parse("{bad}").is_err());
        assert!(parse("[1,]").is_err());
    }
}
