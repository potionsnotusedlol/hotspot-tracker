//! The part of the Bot API that the bot needs. Errors never carry the address of a request, which
//! holds the token, nor the description of Telegram, which may quote a text.

use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// How long Telegram holds an empty request for updates open.
pub const POLL_SECONDS: u64 = 50;

#[derive(Clone, Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
    /// `private`, `group`, `supergroup` or `channel`.
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub chat: Chat,
    pub text: Option<String>,
}

/// One thing that happened; only new messages are of interest.
#[derive(Debug, Deserialize)]
pub struct Update {
    pub message: Option<Message>,
}

#[derive(Debug, thiserror::Error)]
pub enum TelegramError {
    #[error("Telegram refused it with error {0}")]
    Refused(i64),
    #[error("{0}")]
    Request(reqwest::Error),
    #[error("Telegram sent an answer that cannot be read")]
    Unreadable,
}

impl From<reqwest::Error> for TelegramError {
    fn from(error: reqwest::Error) -> Self {
        Self::Request(error.without_url())
    }
}

#[derive(Deserialize)]
struct Answer {
    ok: bool,
    #[serde(default)]
    result: Value,
    error_code: Option<i64>,
}

/// A client of one bot.
pub struct TelegramClient {
    http: reqwest::Client,
    /// Ends with the token.
    base: String,
}

impl TelegramClient {
    /// `api_url` is `https://api.telegram.org` outside tests.
    pub fn new(api_url: &str, token: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(POLL_SECONDS + 15))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            base: format!("{}/bot{token}", api_url.trim_end_matches('/')),
        })
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        body: Value,
    ) -> Result<T, TelegramError> {
        let response = self
            .http
            .post(format!("{}/{method}", self.base))
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        let answer: Answer = match response.json().await {
            Ok(answer) => answer,
            Err(_) if !status.is_success() => {
                return Err(TelegramError::Refused(status.as_u16().into()));
            }
            Err(_) => return Err(TelegramError::Unreadable),
        };
        if !answer.ok {
            let code = answer.error_code.unwrap_or(status.as_u16().into());
            return Err(TelegramError::Refused(code));
        }
        serde_json::from_value(answer.result).map_err(|_| TelegramError::Unreadable)
    }

    /// Updates are received by polling, so a webhook set earlier is removed. It also checks the
    /// token.
    pub async fn delete_webhook(&self) -> Result<(), TelegramError> {
        self.call::<bool>("deleteWebhook", json!({})).await?;
        Ok(())
    }

    /// Updates from `offset` on, which confirms the earlier ones. They are returned as they came,
    /// so that one unexpected update does not block the others.
    pub async fn updates(&self, offset: i64) -> Result<Vec<Value>, TelegramError> {
        let body = json!({ "offset": offset, "timeout": POLL_SECONDS });
        self.call("getUpdates", body).await
    }

    /// Sends a message in the HTML mode.
    pub async fn send_message(&self, chat_id: i64, html: &str) -> Result<(), TelegramError> {
        let body = json!({ "chat_id": chat_id, "text": html, "parse_mode": "HTML" });
        self.call::<Value>("sendMessage", body).await?;
        Ok(())
    }
}
