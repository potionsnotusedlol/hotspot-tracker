//! The Telegram bot of the server (FR-TG-01, FR-TG-09). It runs only when
//! `TELEGRAM_BOT_ENABLED` is set and calls the services in the same process. See
//! `docs/adr/0001-telegram-bot-library.md`.
//!
//! Logs never hold the text of a message, nor the token, which is part of every address of the
//! Bot API.

pub mod limiter;
pub mod polling;
pub mod router;
pub mod telegram;

/// Escaping for the HTML mode of Telegram.
pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_telegram_would_read_as_markup_is_escaped() {
        assert_eq!(
            escape_html("<b>Кафе \"Мир\" & Ко</b>"),
            "&lt;b&gt;Кафе &quot;Мир&quot; &amp; Ко&lt;/b&gt;"
        );
    }
}
