//! Outgoing account mail and the queue that keeps it out of the request.
//!
//! Delivery is best-effort: the queue is bounded and lives in memory, and a failure is logged
//! without the address, the token or the transport message, which may contain both.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{Message, SmtpTransport, Transport as _};
use tokio::sync::{mpsc, oneshot};

use crate::config::MailConfig;

const QUEUE_CAPACITY: usize = 128;
const SMTP_TIMEOUT: Duration = Duration::from_secs(5);

/// Which account message is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ConfirmEmail,
    ResetPassword,
    PasswordChanged,
}

impl Kind {
    /// Name used in logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConfirmEmail => "confirm-email",
            Self::ResetPassword => "reset-password",
            Self::PasswordChanged => "password-changed",
        }
    }

    /// Subject and body. The token is never part of the subject.
    fn render(self, token: &str) -> (&'static str, String) {
        match self {
            Self::ConfirmEmail => (
                "Confirm your Hotspot Tracker email",
                format!(
                    "Use this token to confirm your email:\n\n{token}\n\n\
                     The token expires in 24 hours. If you did not sign up, ignore this message."
                ),
            ),
            Self::ResetPassword => (
                "Reset your Hotspot Tracker password",
                format!(
                    "Use this token to reset your Hotspot Tracker password:\n\n{token}\n\n\
                     The token expires in one hour. If you did not request a reset, ignore this message."
                ),
            ),
            Self::PasswordChanged => (
                "Your Hotspot Tracker password was changed",
                "Your password was reset. If you did not make this change, reset it again immediately."
                    .to_owned(),
            ),
        }
    }
}

/// Delivers account messages. The call may block; the queue runs it on a blocking thread.
pub trait Mailer: Send + Sync {
    fn send(&self, email: &str, kind: Kind, token: &str) -> anyhow::Result<()>;
}

/// Used while no mail server is configured: only the kind is logged.
pub struct LoggingMailer;

impl Mailer for LoggingMailer {
    fn send(&self, _email: &str, kind: Kind, _token: &str) -> anyhow::Result<()> {
        tracing::info!(
            "Mail is not configured; a {} message was not delivered",
            kind.as_str()
        );
        Ok(())
    }
}

/// Sends plain text messages through an SMTP relay.
pub struct SmtpMailer {
    transport: SmtpTransport,
    from: Mailbox,
}

impl SmtpMailer {
    /// Fails when the sender address is missing or invalid.
    pub fn new(config: &MailConfig) -> anyhow::Result<Self> {
        let from: Mailbox = config
            .from
            .trim()
            .parse()
            .context("Set MAIL_FROM to the SMTP sender address")?;
        let mut builder = SmtpTransport::builder_dangerous(&config.host)
            .port(config.port)
            .timeout(Some(SMTP_TIMEOUT));
        // Implicit TLS wraps the connection; otherwise STARTTLS is required when it is on.
        if config.ssl {
            builder = builder.tls(Tls::Wrapper(TlsParameters::new(config.host.clone())?));
        } else if config.starttls {
            builder = builder.tls(Tls::Required(TlsParameters::new(config.host.clone())?));
        }
        if config.auth {
            builder = builder.credentials(Credentials::new(
                config.username.clone(),
                config.password.clone(),
            ));
        }
        Ok(Self {
            transport: builder.build(),
            from,
        })
    }
}

impl Mailer for SmtpMailer {
    fn send(&self, email: &str, kind: Kind, token: &str) -> anyhow::Result<()> {
        let (subject, body) = kind.render(token);
        let message = Message::builder()
            .from(self.from.clone())
            .to(email.parse()?)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body)?;
        self.transport.send(&message)?;
        Ok(())
    }
}

type Job = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>>;

/// One worker that runs mail jobs in the order they were submitted.
#[derive(Clone)]
pub struct MailQueue {
    jobs: mpsc::Sender<Job>,
    mailer: Arc<dyn Mailer>,
}

impl MailQueue {
    /// Starts the worker, so it must be called inside a Tokio runtime.
    pub fn start(mailer: Arc<dyn Mailer>) -> Self {
        let (jobs, mut queue) = mpsc::channel::<Job>(QUEUE_CAPACITY);
        tokio::spawn(async move {
            while let Some(job) = queue.recv().await {
                // A separate task, so a panic in one job does not stop the worker.
                if !matches!(tokio::spawn(job).await, Ok(Ok(()))) {
                    tracing::warn!("An account recovery mail job failed");
                }
            }
        });
        Self { jobs, mailer }
    }

    /// Queues the job, or drops it when the queue is full.
    pub fn submit(&self, job: impl Future<Output = anyhow::Result<()>> + Send + 'static) {
        if self.jobs.try_send(Box::pin(job)).is_err() {
            tracing::warn!("An account recovery mail job was not queued");
        }
    }

    /// Delivers one message. Call it only after the transaction that created the token committed.
    pub fn deliver(&self, email: String, kind: Kind, token: String) {
        self.submit(self.delivery(email, kind, token));
    }

    /// The delivery itself, for jobs that are already running on the worker.
    pub fn delivery(
        &self,
        email: String,
        kind: Kind,
        token: String,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static {
        let mailer = self.mailer.clone();
        async move { tokio::task::spawn_blocking(move || mailer.send(&email, kind, &token)).await? }
    }

    /// Waits until every job submitted before this call has run.
    pub async fn flush(&self) {
        let (done, finished) = oneshot::channel();
        let marker: Job = Box::pin(async move {
            let _ = done.send(());
            Ok(())
        });
        if self.jobs.send(marker).await.is_ok() {
            let _ = finished.await;
        }
    }
}
