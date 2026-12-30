//! Long polling: takes the updates one by one and sends what the router answers (FR-TG-01).

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use serde_json::Value;

use crate::bot::limiter::ChatRateLimiter;
use crate::bot::router::{CommandHandler, StartCommand, UpdateRouter};
use crate::bot::telegram::{TelegramClient, Update};
use crate::config::BotConfig;

const FIRST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

/// The bot with its commands, ready to poll.
pub struct Bot {
    client: TelegramClient,
    router: UpdateRouter,
}

impl Bot {
    /// Connects to Telegram; the server does not start if the bot cannot.
    pub async fn start(config: &BotConfig) -> anyhow::Result<Self> {
        let client = TelegramClient::new(&config.api_url, &config.token)?;
        let commands: Vec<Arc<dyn CommandHandler>> = vec![Arc::new(StartCommand)];
        let router = UpdateRouter::new(commands, ChatRateLimiter::new(config.rate_limit))?;
        client
            .delete_webhook()
            .await
            .context("The bot did not start: Telegram is unreachable or refused the token")?;
        Ok(Self { client, router })
    }

    /// Polls until the task is dropped. A failed request is repeated after a growing pause.
    pub async fn run(self) {
        let mut offset = 0;
        let mut pause = FIRST_PAUSE;
        loop {
            match self.client.updates(offset).await {
                Ok(updates) => {
                    pause = FIRST_PAUSE;
                    for update in updates {
                        if let Some(id) = update["update_id"].as_i64() {
                            offset = offset.max(id.saturating_add(1));
                        }
                        self.handle(update).await;
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "GetUpdates failed");
                    tokio::time::sleep(pause).await;
                    pause = (pause * 2).min(LONGEST_PAUSE);
                }
            }
        }
    }

    async fn handle(&self, update: Value) {
        let Ok(update) = serde_json::from_value::<Update>(update) else {
            tracing::error!("An update was not handled: it cannot be read");
            return;
        };
        let Some(message) = update.message else {
            return;
        };
        let Some(answer) = self.router.route(&message).await else {
            return;
        };
        if let Err(error) = self.client.send_message(message.chat.id, &answer).await {
            tracing::warn!("An answer was not sent: {error}");
        }
    }
}
