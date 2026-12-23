//! Server-Sent Events stream for live web updates.

use crate::config::Config;
use crate::health;
use crate::history;
use crate::paths;
use crate::stats;
use crate::status_data;
use std::io::{self, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

const TOPICS: [&str; 5] = ["status", "stats", "logs", "history", "health"];

fn decode(value: &str) -> String {
    value
        .replace("%2C", ",")
        .replace("%2c", ",")
        .replace("%20", " ")
        .replace('+', " ")
}

/// Parse `?topics=status,stats` (accepts URL-encoded commas/spaces).
pub fn parse_topics(query: &str) -> Vec<String> {
    let raw = query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "topics").then(|| decode(value))
    });
    let mut topics: Vec<String> = raw
        .unwrap_or_default()
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| TOPICS.contains(&part.as_str()))
        .collect();
    topics.sort();
    topics.dedup();
    if topics.is_empty() {
        topics.push("status".to_string());
    }
    topics
}

fn has(topics: &[String], topic: &str) -> bool {
    topics.iter().any(|item| item == topic)
}

fn send_event(stream: &mut TcpStream, event: &str, data: &str) -> io::Result<()> {
    write!(stream, "event: {event}\ndata: {data}\n\n")?;
    stream.flush()
}

/// Serve one long-lived SSE connection; returns when the client disconnects.
pub fn stream(
    stream: &mut TcpStream,
    topics: &[String],
    watch_dir: &Path,
    status_file: &Path,
    converter_log: &Path,
) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\n\r\nretry: 2000\n\n",
    )?;
    stream.flush()?;
    let mut tick: u64 = 0;
    loop {
        let send =
            |stream: &mut TcpStream, event: &str, data: &str| send_event(stream, event, data);
        if has(topics, "status") {
            let body = status_data::build_json(watch_dir, status_file, converter_log);
            if send(stream, "status", &body).is_err() {
                return Ok(());
            }
        }
        if has(topics, "stats") && tick.is_multiple_of(3) {
            let body = stats::build_stats_json(status_file);
            if send(stream, "stats", &body).is_err() {
                return Ok(());
            }
        }
        if has(topics, "logs") && tick.is_multiple_of(2) {
            let body = status_data::logs_json(converter_log);
            if send(stream, "logs", &body).is_err() {
                return Ok(());
            }
        }
        if has(topics, "history") && tick.is_multiple_of(5) {
            let history_file = history::history_path_from_progress(status_file);
            let body = history::load_json_items(&history_file, 200);
            if send(stream, "history", &body).is_err() {
                return Ok(());
            }
        }
        if has(topics, "health") && tick.is_multiple_of(10) {
            let cfg = Config::load(&paths::share_path()).ok();
            let body =
                health::build_health_json(watch_dir, status_file, converter_log, cfg.as_ref());
            if send(stream, "health", &body).is_err() {
                return Ok(());
            }
        }
        if tick.is_multiple_of(5)
            && (stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err())
        {
            return Ok(());
        }
        tick += 1;
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_filters_topics() {
        assert_eq!(parse_topics("topics=status"), vec!["status"]);
        assert_eq!(
            parse_topics("topics=status%2Cstats%2Cbogus"),
            vec!["stats", "status"]
        );
        assert_eq!(parse_topics(""), vec!["status"]);
    }
}
