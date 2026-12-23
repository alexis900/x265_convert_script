//! HTTP request reading/writing helpers for status_server.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Parsed HTTP request with a buffered body.
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: String,
}

/// Parsed HTTP request headers plus any body bytes already read.
pub struct RequestHead {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub leftover: Vec<u8>,
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Read only the HTTP request line and headers, keeping leftover body bytes.
pub fn read_head(stream: &mut TcpStream) -> Option<RequestHead> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buffer = Vec::new();
    let mut temp = [0u8; 8192];
    let header_end = loop {
        let read = stream.read(&mut temp).unwrap_or(0);
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&temp[..read]);
        if buffer.len() > 64 * 1024 {
            return None;
        }
        if let Some(end) = find_header_end(&buffer) {
            break end;
        }
    };
    let header_text = String::from_utf8_lossy(&buffer[..header_end]);
    let mut lines = header_text.lines();
    let first_line = lines.next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, query) = target
        .split_once('?')
        .map(|(path, query)| (path.to_string(), query.to_string()))
        .unwrap_or_else(|| (target.to_string(), String::new()));
    let headers = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            Some((name.trim().to_ascii_lowercase(), value.trim().to_string()))
        })
        .collect();
    Some(RequestHead {
        method,
        path,
        query,
        headers,
        leftover: buffer[header_end + 4..].to_vec(),
    })
}

/// Return a header value by case-insensitive name.
pub fn header<'a>(head: &'a RequestHead, name: &str) -> Option<&'a str> {
    head.headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Parse the Content-Length header.
pub fn content_length(head: &RequestHead) -> Option<usize> {
    header(head, "content-length").and_then(|value| value.parse().ok())
}

/// Read the request body starting from leftover bytes in `head`.
pub fn read_request_with_head(stream: &mut TcpStream, head: RequestHead) -> Option<Request> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let expected = content_length(&head).unwrap_or(0);
    let mut body = head.leftover;
    while body.len() < expected {
        let mut temp = [0u8; 8192];
        let read = stream.read(&mut temp).unwrap_or(0);
        if read == 0 {
            break;
        }
        body.extend_from_slice(&temp[..read]);
        if body.len() > 1024 * 1024 {
            break;
        }
    }
    if body.len() > expected {
        body.truncate(expected);
    }
    Some(Request {
        method: head.method,
        path: head.path,
        query: head.query,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Read one HTTP request including its body (up to 1 MiB).
pub fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let head = read_head(stream)?;
    read_request_with_head(stream, head)
}

/// Write an HTTP response with raw bytes.
pub fn write_response_bytes(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Write an HTTP response with the given status line and content type.
pub fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    write_response_bytes(stream, status, content_type, body.as_bytes())
}
