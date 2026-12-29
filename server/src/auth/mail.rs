//! Outgoing mail.

/// Delivers account messages.
pub trait Mailer: Send + Sync {
    fn send(&self, email: &str, subject: &str, text: &str);
}

/// Used while no mail server is configured: only the subject is logged, never the address or token.
pub struct LoggingMailer;

impl Mailer for LoggingMailer {
    fn send(&self, _email: &str, subject: &str, _text: &str) {
        tracing::info!("Mail is not configured; a {subject} message was not delivered");
    }
}
