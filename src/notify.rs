//! Completion and failure notifications.
//!
//! Supported channels:
//! - Generic HTTP webhook / ntfy: `NOTIFY_URL` (form-encoded/plain POST via curl).
//! - Telegram: `TELEGRAM_BOT_TOKEN` + `TELEGRAM_CHAT_ID`.
//!
//! Notifications are opt-in; without configuration these functions are no-ops.

use crate::config::Config;
use crate::logging;
use std::process::Command;

/// Build curl arguments for the configured generic webhook.
pub fn webhook_args(url: &str, title: &str, message: &str) -> Vec<String> {
    vec![
        "-fsS".to_string(),
        "--max-time".to_string(),
        "5".to_string(),
        "-X".to_string(),
        "POST".to_string(),
        "-H".to_string(),
        format!("Title: {title}"),
        "--data-binary".to_string(),
        message.to_string(),
        url.to_string(),
    ]
}

/// Build curl arguments for Telegram sendMessage.
pub fn telegram_args(token: &str, chat_id: &str, title: &str, message: &str) -> Vec<String> {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    vec![
        "-fsS".to_string(),
        "--max-time".to_string(),
        "5".to_string(),
        "-X".to_string(),
        "POST".to_string(),
        "--data-urlencode".to_string(),
        format!("chat_id={chat_id}"),
        "--data-urlencode".to_string(),
        format!("text={title}: {message}"),
        url,
    ]
}

fn run_curl(args: &[String]) -> Result<(), String> {
    let output = Command::new("curl")
        .args(args)
        .output()
        .map_err(|error| format!("Could not execute curl: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "curl failed with status {}: {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Send a notification through every configured channel, logging failures.
pub fn send(cfg: &Config, title: &str, message: &str) {
    if !cfg.notify_url.trim().is_empty() {
        let args = webhook_args(cfg.notify_url.trim(), title, message);
        if let Err(error) = run_curl(&args) {
            logging::warning(format!("Webhook notification failed: {error}"));
        }
    }
    if !cfg.telegram_bot_token.trim().is_empty() && !cfg.telegram_chat_id.trim().is_empty() {
        let args = telegram_args(
            cfg.telegram_bot_token.trim(),
            cfg.telegram_chat_id.trim(),
            title,
            message,
        );
        if let Err(error) = run_curl(&args) {
            logging::warning(format!("Telegram notification failed: {error}"));
        }
    }
}

/// Notify a conversion failure if notifications are configured.
pub fn send_failure(cfg: &Config, file: &str, error: &str) {
    if cfg.notify_url.trim().is_empty() && cfg.telegram_bot_token.trim().is_empty() {
        return;
    }
    send(cfg, "X265 conversion failed", &format!("{file}: {error}"));
}

/// Notify batch completion if notifications are configured and enabled.
pub fn send_completion(cfg: &Config, summary: &str) {
    if !cfg.notify_on_completion {
        return;
    }
    if cfg.notify_url.trim().is_empty() && cfg.telegram_bot_token.trim().is_empty() {
        return;
    }
    send(cfg, "X265 conversion finished", summary);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_webhook_arguments() {
        let args = webhook_args("https://ntfy.sh/x265", "Title", "Body text");
        assert!(args.contains(&"https://ntfy.sh/x265".to_string()));
        assert!(args.contains(&"Title: Title".to_string()));
        assert!(args.contains(&"Body text".to_string()));
        assert_eq!(args[0], "-fsS");
    }

    #[test]
    fn builds_telegram_arguments() {
        let args = telegram_args("TOKEN", "123", "Done", "All ok");
        assert!(args
            .iter()
            .any(|item| item == "https://api.telegram.org/botTOKEN/sendMessage"));
        assert!(args.contains(&"chat_id=123".to_string()));
        assert!(args.contains(&"text=Done: All ok".to_string()));
    }
}
