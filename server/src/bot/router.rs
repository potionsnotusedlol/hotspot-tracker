//! Reads an update, chooses the command and returns the answer; it does not touch the network
//! (FR-TG-01).

use std::sync::Arc;

use async_trait::async_trait;

use crate::bot::escape_html;
use crate::bot::limiter::{ChatRateLimiter, Verdict, WARNING};
use crate::bot::telegram::Message;

/// Answer to anything that is not a known command.
pub const HINT: &str = "Не понимаю такое сообщение. Список команд: /help";
/// Answer when a command fails, without details.
pub const FAILURE: &str = "Что-то пошло не так. Попробуйте ещё раз позже.";

/// One command of the bot. Every command given to the router is listed by `/help`.
#[async_trait]
pub trait CommandHandler: Send + Sync {
    /// The name of the command in lower case, without the slash.
    fn command(&self) -> &'static str;

    /// The line of the command in `/help`, as plain text.
    fn description(&self) -> &'static str;

    /// The answer in the HTML mode of Telegram; text of the user and of the data is escaped with
    /// [`escape_html`].
    async fn reply(&self, chat_id: i64, arguments: &str) -> anyhow::Result<String>;
}

/// `/start`: the greeting.
pub struct StartCommand;

#[async_trait]
impl CommandHandler for StartCommand {
    fn command(&self) -> &'static str {
        "start"
    }

    fn description(&self) -> &'static str {
        "приветствие"
    }

    async fn reply(&self, _chat_id: i64, _arguments: &str) -> anyhow::Result<String> {
        Ok(
            "Здравствуйте! Это бот LineAccess о точках городского Wi-Fi Москвы.\n\
            Что он умеет сейчас, покажет /help."
                .into(),
        )
    }
}

/// `/help`: the commands that work, itself last.
struct HelpCommand {
    text: String,
}

impl HelpCommand {
    fn new(commands: &[Arc<dyn CommandHandler>]) -> Self {
        let line = |command: &str, description: &str| {
            format!("\n/{command} — {}", escape_html(description))
        };
        let mut text = String::from("Доступные команды:");
        for handler in commands {
            text.push_str(&line(handler.command(), handler.description()));
        }
        text.push_str(&line("help", "список команд"));
        Self { text }
    }
}

#[async_trait]
impl CommandHandler for HelpCommand {
    fn command(&self) -> &'static str {
        "help"
    }

    fn description(&self) -> &'static str {
        "список команд"
    }

    async fn reply(&self, _chat_id: i64, _arguments: &str) -> anyhow::Result<String> {
        Ok(self.text.clone())
    }
}

/// Chooses the command of a message and applies the limit of its chat.
pub struct UpdateRouter {
    handlers: Vec<Arc<dyn CommandHandler>>,
    limiter: ChatRateLimiter,
}

impl UpdateRouter {
    /// Adds `/help` to the commands.
    ///
    /// # Errors
    /// If two commands have the same name.
    pub fn new(
        mut commands: Vec<Arc<dyn CommandHandler>>,
        limiter: ChatRateLimiter,
    ) -> anyhow::Result<Self> {
        let help = HelpCommand::new(&commands);
        commands.push(Arc::new(help));
        for (index, handler) in commands.iter().enumerate() {
            anyhow::ensure!(
                commands[..index]
                    .iter()
                    .all(|other| other.command() != handler.command()),
                "two commands are named /{}",
                handler.command()
            );
        }
        Ok(Self {
            handlers: commands,
            limiter,
        })
    }

    /// The text to send back to the chat of a new message, `None` if there is nothing to answer.
    /// Only private chats are answered.
    pub async fn route(&self, message: &Message) -> Option<String> {
        if message.chat.kind != "private" {
            return None;
        }
        let chat_id = message.chat.id;
        match self.limiter.register(chat_id) {
            Verdict::Allowed => Some(self.reply(chat_id, message.text.as_deref()).await),
            Verdict::Warn => Some(WARNING.into()),
            Verdict::Ignore => None,
        }
    }

    /// The answer to the text of a message, without the limit.
    pub async fn reply(&self, chat_id: i64, text: Option<&str>) -> String {
        let Some((name, arguments)) = text.and_then(parse) else {
            return HINT.into();
        };
        let Some(handler) = self
            .handlers
            .iter()
            .find(|handler| handler.command() == name)
        else {
            return HINT.into();
        };
        match handler.reply(chat_id, arguments).await {
            Ok(answer) => answer,
            // Not the error itself: it may quote the text of the user.
            Err(_) => {
                tracing::error!("Command /{name} failed");
                FAILURE.into()
            }
        }
    }
}

/// The name in lower case and the arguments of `/name`, `/name@bot arguments` and the like.
fn parse(text: &str) -> Option<(String, &str)> {
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r');
    let command = text.trim().strip_prefix('/')?;
    let end = command
        .find(|c| space(c) || c == '@')
        .unwrap_or(command.len());
    let (name, mut rest) = command.split_at(end);
    if rest.starts_with('@') {
        rest = &rest[rest.find(space).unwrap_or(rest.len())..];
    }
    Some((name.to_lowercase(), rest.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::telegram::Chat;

    /// Answers with what it got, or fails.
    struct Echo;

    #[async_trait]
    impl CommandHandler for Echo {
        fn command(&self) -> &'static str {
            "echo"
        }

        fn description(&self) -> &'static str {
            "<echo>"
        }

        async fn reply(&self, chat_id: i64, arguments: &str) -> anyhow::Result<String> {
            anyhow::ensure!(arguments != "fail", "bad input: {arguments}");
            Ok(format!("{chat_id}:{arguments}"))
        }
    }

    fn router() -> UpdateRouter {
        let commands: Vec<Arc<dyn CommandHandler>> = vec![Arc::new(StartCommand), Arc::new(Echo)];
        UpdateRouter::new(commands, ChatRateLimiter::new(20)).unwrap()
    }

    fn message(kind: &str, text: Option<&str>) -> Message {
        Message {
            chat: Chat {
                id: 5,
                kind: kind.into(),
            },
            text: text.map(str::to_owned),
        }
    }

    #[tokio::test]
    async fn start_greets_and_help_lists_the_commands() {
        let router = router();
        let start = router.reply(1, Some("/start")).await;
        assert!(
            start.contains("LineAccess") && start.contains("/help"),
            "{start}"
        );
        let help = "Доступные команды:\n/start — приветствие\n/echo — &lt;echo&gt;\n\
                    /help — список команд";
        for text in [
            "/help",
            "/help@lineaccess_bot",
            "  /help  ",
            "/HELP",
            "/help now",
            "/help\nnow",
        ] {
            assert_eq!(router.reply(1, Some(text)).await, help, "{text}");
        }
    }

    #[tokio::test]
    async fn anything_else_gets_a_hint() {
        let router = router();
        for text in [
            None,
            Some(""),
            Some("   "),
            Some("привет"),
            Some("/unknown"),
            Some("/"),
            Some("/ help"),
            Some("/helpme"),
            Some("help"),
            Some("/@"),
            Some("/@lineaccess_bot"),
        ] {
            assert_eq!(router.reply(1, text).await, HINT, "{text:?}");
        }
    }

    #[tokio::test]
    async fn a_command_gets_its_chat_and_arguments_and_a_failure_shows_nothing() {
        let router = router();
        for (text, expected) in [
            ("/echo@bot   два слова ", "7:два слова"),
            ("/echo", "7:"),
            ("/echo\nпервая\nвторая", "7:первая\nвторая"),
        ] {
            assert_eq!(router.reply(7, Some(text)).await, expected);
        }
        assert_eq!(router.reply(7, Some("/echo fail")).await, FAILURE);
        let twice: Vec<Arc<dyn CommandHandler>> =
            vec![Arc::new(StartCommand), Arc::new(StartCommand)];
        assert!(UpdateRouter::new(twice, ChatRateLimiter::new(20)).is_err());
    }

    #[tokio::test]
    async fn only_private_chats_are_answered_within_the_limit() {
        let router = router();
        for kind in ["group", "supergroup", "channel"] {
            assert_eq!(router.route(&message(kind, Some("/start"))).await, None);
        }
        // A photo has no text.
        let photo = router.route(&message("private", None)).await;
        assert_eq!(photo.as_deref(), Some(HINT));
        for _ in 2..=20 {
            assert!(
                router
                    .route(&message("private", Some("/help")))
                    .await
                    .is_some()
            );
        }
        let over = message("private", Some("/help"));
        assert_eq!(router.route(&over).await.as_deref(), Some(WARNING));
        assert_eq!(router.route(&over).await, None);
    }
}
