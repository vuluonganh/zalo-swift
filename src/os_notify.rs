//! Fire-and-forget OS desktop banners + notification sound for chat events.
//!
//! Chat notifications use native OS banners. The DailyNotifier helper provides
//! a generic message and cannot carry chat text.

use std::path::Path;

/// Collapse whitespace/newlines and truncate to `max_chars` characters
/// (char boundary safe). Appends "…" when truncated.
pub(crate) fn compact_text(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// Escape for embedding inside a double-quoted AppleScript string literal.
pub(crate) fn escape_osascript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Legacy single-quote escaper, kept for unit-test compatibility.
/// The Windows notifier no longer interpolates text into PowerShell code
/// (see [`notify`]); it passes title/body via environment variables instead.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn escape_powershell_single(s: &str) -> String {
    s.replace('\'', "''")
}

/// Post a chat banner. Notification sound follows the separate sound setting.
pub fn notify(title: &str, body: &str) {
    let title = compact_text(title, 80);
    let body = compact_text(body, 240);
    if title.is_empty() && body.is_empty() {
        return;
    }

    {
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            escape_osascript(&body),
            escape_osascript(&title),
        );
        let _ = std::process::Command::new("osascript")
            .args(["-e", &script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }


}

/// Post one banner per new-message thread (at most 3), plus a summary banner
/// when more threads have unread mail. No-op on an empty slice.
pub fn notify_chat_batch(banners: &[(String, String)]) {
    if banners.is_empty() {
        return;
    }
    for (title, body) in banners.iter().take(3) {
        notify(title, body);
    }
    if banners.len() > 3 {
        notify(
            crate::APP_DISPLAY_NAME,
            &format!("… và {} hội thoại khác có tin nhắn mới", banners.len() - 3),
        );
    }
}

/// Banner body for a reaction on one of my own messages.
/// `reactor` is the display name (or uid fallback), `emoji` the reaction glyph
/// (empty for legacy payloads → generic "cảm xúc"), `snippet` the reacted-to
/// message text (may be empty).
pub(crate) fn reaction_banner_body(reactor: &str, emoji: &str, snippet: &str) -> String {
    let reactor = reactor.trim();
    let what = {
        let e = emoji.trim();
        if e.is_empty() {
            "cảm xúc".to_string()
        } else {
            e.to_string()
        }
    };
    let mut body = format!("{reactor} đã thả {what} vào tin nhắn của bạn");
    let snippet = compact_text(snippet, 120);
    if !snippet.is_empty() {
        body.push_str(&format!(": {snippet}"));
    }
    body
}

/// Play the notification sound once, fire-and-forget. Only call when both
/// `enable_notifications` and `play_notification_sound` are on.
pub fn play_notification_sound() {
    for candidate in [
        "/System/Library/Sounds/Glass.aiff",
        "/System/Library/Sounds/Ping.aiff",
    ] {
        if Path::new(candidate).exists() {
            let _ = std::process::Command::new("afplay")
                .arg(candidate)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            break;
        }
    }


}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_collapses_whitespace_and_truncates_on_char_boundary() {
        assert_eq!(compact_text("  chào\n  bạn\t\tnhé  ", 100), "chào bạn nhé");
        assert_eq!(compact_text("", 10), "");
        // Emoji are multi-byte: truncation must not split them.
        let s = "❤️👍😂abc";
        assert_eq!(compact_text(s, 3), "❤️👍…");
        assert_eq!(compact_text(s, 10), s);
    }

    #[test]
    fn osascript_escape_handles_quotes_and_backslashes() {
        assert_eq!(escape_osascript(r#"a"b\c"#), r#"a\"b\\c"#);
    }

    #[test]
    fn powershell_escape_doubles_single_quotes() {
        assert_eq!(escape_powershell_single("l'amie"), "l''amie");
    }

    #[test]
    fn reaction_body_prefers_emoji_and_appends_snippet() {
        let body = reaction_banner_body("An", "❤️", "gặp nhau nhé");
        assert_eq!(body, "An đã thả ❤️ vào tin nhắn của bạn: gặp nhau nhé");
        let generic = reaction_banner_body("uid-123", "", "");
        assert_eq!(generic, "uid-123 đã thả cảm xúc vào tin nhắn của bạn");
    }
}
