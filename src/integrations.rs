//! Optional integrations with Sonarr, Radarr and Jellyfin.
//!
//! Residential API keys live in the untracked `config/local.conf` overlay
//! (`SONARR_URL`, `SONARR_API_KEY`, `RADARR_URL`, `RADARR_API_KEY`,
//! `JELLYFIN_URL`, `JELLYFIN_API_KEY`, `QBITTORRENT_URL`).

use crate::config::Config;
use crate::logging;
use std::process::Command;

fn curl_post(url: &str, headers: &[(&str, &str)], body: &str) -> Result<(), String> {
    let mut command = Command::new("curl");
    command.args(["-fsS", "--max-time", "8", "-X", "POST"]);
    for (name, value) in headers {
        command.args(["-H", &format!("{name}: {value}")]);
    }
    if !body.is_empty() {
        command.args(["-H", "Content-Type: application/json", "-d", body]);
    }
    let output = command
        .arg(url)
        .output()
        .map_err(|error| format!("curl error: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "HTTP request failed ({}): {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn base(url: &str) -> &str {
    url.trim().trim_end_matches('/')
}

/// Ask Sonarr to rescan its series so converted filenames are updated.
pub fn rescan_sonarr(cfg: &Config) -> Result<(), String> {
    if cfg.sonarr_url.trim().is_empty() || cfg.sonarr_api_key.trim().is_empty() {
        return Ok(());
    }
    let url = format!("{}/api/v3/command", base(&cfg.sonarr_url));
    let key = cfg.sonarr_api_key.trim();
    curl_post(&url, &[("X-Api-Key", key)], r#"{"name":"RescanSeries"}"#)
}

/// Ask Radarr to rescan its movies so converted filenames are updated.
pub fn rescan_radarr(cfg: &Config) -> Result<(), String> {
    if cfg.radarr_url.trim().is_empty() || cfg.radarr_api_key.trim().is_empty() {
        return Ok(());
    }
    let url = format!("{}/api/v3/command", base(&cfg.radarr_url));
    let key = cfg.radarr_api_key.trim();
    curl_post(&url, &[("X-Api-Key", key)], r#"{"name":"RescanMovie"}"#)
}

/// Trigger a Jellyfin library refresh after a batch.
pub fn refresh_jellyfin(cfg: &Config) -> Result<(), String> {
    if cfg.jellyfin_url.trim().is_empty() || cfg.jellyfin_api_key.trim().is_empty() {
        return Ok(());
    }
    let url = format!("{}/Library/Refresh", base(&cfg.jellyfin_url));
    let token = cfg.jellyfin_api_key.trim();
    let authorization = format!("MediaBrowser Token=\"{token}\"");
    curl_post(&url, &[("Authorization", authorization.as_str())], "")
}

/// Notify Sonarr/Radarr and Jellyfin after files changed; failures are logged.
pub fn notify_library_changed(cfg: &Config) {
    if let Err(error) = rescan_sonarr(cfg) {
        logging::warning(format!("Sonarr rescan failed: {error}"));
    }
    if let Err(error) = rescan_radarr(cfg) {
        logging::warning(format!("Radarr rescan failed: {error}"));
    }
    if let Err(error) = refresh_jellyfin(cfg) {
        logging::warning(format!("Jellyfin library refresh failed: {error}"));
    }
}

/// Number of Jellyfin sessions currently playing media, if configured/reachable.
pub fn jellyfin_playing(cfg: &Config) -> Option<usize> {
    if cfg.jellyfin_url.trim().is_empty() || cfg.jellyfin_api_key.trim().is_empty() {
        return None;
    }
    let url = format!("{}/Sessions", base(&cfg.jellyfin_url));
    let token = cfg.jellyfin_api_key.trim();
    let authorization = format!("MediaBrowser Token=\"{token}\"");
    let output = Command::new("curl")
        .args(["-fsS", "--max-time", "3", "-H"])
        .arg(format!("Authorization: {authorization}"))
        .arg(&url)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = crate::json::parse(&String::from_utf8_lossy(&output.stdout)).ok()?;
    let crate::json::Json::Array(sessions) = value else {
        return None;
    };
    Some(
        sessions
            .iter()
            .filter(|session| session.get("NowPlayingItem").is_some())
            .count(),
    )
}

/// Simple service health information used by `/health`.
#[derive(Debug, Clone, Default)]
pub struct ServiceHealth {
    pub configured: bool,
    pub ok: bool,
    pub detail: String,
}

fn curl_http_code(url: &str, header: Option<(&str, &str)>) -> Result<String, String> {
    let mut command = Command::new("curl");
    command.args([
        "-sS",
        "--max-time",
        "3",
        "-o",
        "/dev/null",
        "-w",
        "%{http_code}",
    ]);
    if let Some((name, value)) = header {
        command.args(["-H", &format!("{name}: {value}")]);
    }
    let output = command
        .arg(url)
        .output()
        .map_err(|error| format!("curl error: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn check_api(name: &str, url: &str, key: &str, path: &str) -> ServiceHealth {
    if url.trim().is_empty() || key.trim().is_empty() {
        return ServiceHealth {
            configured: false,
            ok: false,
            detail: format!("{name} not configured"),
        };
    }
    let target = format!("{}{}", base(url), path);
    match curl_http_code(&target, Some(("X-Api-Key", key.trim()))) {
        Ok(code) if code.starts_with('2') => ServiceHealth {
            configured: true,
            ok: true,
            detail: format!("HTTP {code}"),
        },
        Ok(code) => ServiceHealth {
            configured: true,
            ok: false,
            detail: format!("HTTP {code}"),
        },
        Err(error) => ServiceHealth {
            configured: true,
            ok: false,
            detail: error,
        },
    }
}

/// Check configured Sonarr, Radarr, Jellyfin and qBittorrent endpoints.
pub fn service_health(cfg: &Config) -> Vec<(&'static str, ServiceHealth)> {
    let mut items = Vec::new();
    items.push((
        "sonarr",
        check_api(
            "Sonarr",
            &cfg.sonarr_url,
            &cfg.sonarr_api_key,
            "/api/v3/system/status",
        ),
    ));
    items.push((
        "radarr",
        check_api(
            "Radarr",
            &cfg.radarr_url,
            &cfg.radarr_api_key,
            "/api/v3/system/status",
        ),
    ));
    let jellyfin = if cfg.jellyfin_url.trim().is_empty() {
        ServiceHealth {
            configured: false,
            ok: false,
            detail: "Jellyfin not configured".to_string(),
        }
    } else {
        let target = format!("{}/System/Info/Public", base(&cfg.jellyfin_url));
        match curl_http_code(&target, None) {
            Ok(code) if code.starts_with('2') => ServiceHealth {
                configured: true,
                ok: true,
                detail: format!("HTTP {code}"),
            },
            Ok(code) => ServiceHealth {
                configured: true,
                ok: false,
                detail: format!("HTTP {code}"),
            },
            Err(error) => ServiceHealth {
                configured: true,
                ok: false,
                detail: error,
            },
        }
    };
    items.push(("jellyfin", jellyfin));
    let qbittorrent = if cfg.qbittorrent_url.trim().is_empty() {
        ServiceHealth {
            configured: false,
            ok: false,
            detail: "qBittorrent not configured".to_string(),
        }
    } else {
        match curl_http_code(base(&cfg.qbittorrent_url), None) {
            Ok(code) if code != "000" && !code.is_empty() => ServiceHealth {
                configured: true,
                ok: true,
                detail: format!("HTTP {code}"),
            },
            Ok(code) => ServiceHealth {
                configured: true,
                ok: false,
                detail: format!("HTTP {code}"),
            },
            Err(error) => ServiceHealth {
                configured: true,
                ok: false,
                detail: error,
            },
        }
    };
    items.push(("qbittorrent", qbittorrent));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_unconfigured_integrations() {
        let mut cfg = Config::load(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.sonarr_url.clear();
        cfg.sonarr_api_key.clear();
        cfg.radarr_url.clear();
        cfg.radarr_api_key.clear();
        cfg.jellyfin_url.clear();
        cfg.jellyfin_api_key.clear();
        cfg.qbittorrent_url.clear();
        assert!(rescan_sonarr(&cfg).is_ok());
        assert!(rescan_radarr(&cfg).is_ok());
        assert!(refresh_jellyfin(&cfg).is_ok());
        let health = service_health(&cfg);
        assert!(health.iter().all(|(_, item)| !item.configured));
    }

    #[test]
    fn sends_sonarr_radarr_and_jellyfin_api_requests() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::mpsc;
        if Command::new("curl").arg("--version").output().is_err() {
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, receiver) = mpsc::channel();
        let server = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                    .unwrap();
                let mut buffer = [0u8; 4096];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                let response = if request.starts_with("POST /Library/Refresh") {
                    "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
                };
                let _ = stream.write_all(response.as_bytes());
                let _ = sender.send(request);
            }
        });
        let mut cfg = Config::load(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.sonarr_url = format!("http://{address}");
        cfg.sonarr_api_key = "sonarr-key".to_string();
        cfg.radarr_url = format!("http://{address}");
        cfg.radarr_api_key = "radarr-key".to_string();
        cfg.jellyfin_url = format!("http://{address}");
        cfg.jellyfin_api_key = "jelly-key".to_string();
        rescan_sonarr(&cfg).unwrap();
        rescan_radarr(&cfg).unwrap();
        refresh_jellyfin(&cfg).unwrap();
        let requests: Vec<String> = (0..3).map(|_| receiver.recv().unwrap()).collect();
        server.join().unwrap();
        assert!(requests
            .iter()
            .any(|r| r.contains("POST /api/v3/command") && r.contains("RescanSeries")));
        assert!(requests
            .iter()
            .any(|r| r.contains("POST /api/v3/command") && r.contains("RescanMovie")));
        assert!(requests
            .iter()
            .any(|r| r.contains("POST /Library/Refresh") && r.contains("MediaBrowser Token")));
    }

    #[test]
    fn reports_unreachable_configured_service() {
        let mut cfg = Config::load(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        cfg.radarr_url = "http://127.0.0.1:1".to_string();
        cfg.radarr_api_key = "x".to_string();
        let health = service_health(&cfg);
        let radarr = health.iter().find(|(name, _)| *name == "radarr").unwrap();
        assert!(radarr.1.configured);
        assert!(!radarr.1.ok);
    }
}
