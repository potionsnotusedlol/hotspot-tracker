//! A demo Telegram bot: a few commands, a button menu and an echo of any other text.

use jiff::ZonedDateTime;
use teloxide::RequestError;
use teloxide::adaptors::CacheMe;
use teloxide::dispatching::{DefaultKey, Dispatcher, UpdateFilterExt};
use teloxide::dptree;
use teloxide::prelude::*;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup};

const HELP: &str = "Доступные команды:
/start — приветствие
/help — эта справка
/time — текущее время
/roll — случайное число от 1 до 100
/menu — меню с кнопками

Любой другой текст я просто повторю.";

/// What the bot answers to a text message.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// A plain message.
    Text(String),
    /// A message with the button menu under it.
    Menu,
}

/// Chooses the answer to a text message.
///
/// The command is the first word in any letter case. In groups it arrives as `/start@my_bot`, so
/// everything from the `@` on is dropped. `first_name` is the sender's, if Telegram says who wrote,
/// and `roll` is the number `/roll` reports.
pub fn reply(text: &str, first_name: Option<&str>, now: &ZonedDateTime, roll: u8) -> Reply {
    let text = text.trim_matches(|symbol| symbol <= ' ');
    let word = text.split(is_separator).next().unwrap_or_default();
    let command = word.split('@').next().unwrap_or_default().to_lowercase();

    Reply::Text(match command.as_str() {
        "/start" => format!(
            "Привет, {}! 👋\nЯ простой бот на Rust.\nНапиши /help, чтобы увидеть команды.",
            first_name.unwrap_or("друг")
        ),
        "/help" => HELP.to_owned(),
        "/time" => time_line(now),
        "/roll" => roll_line(roll),
        "/menu" => return Reply::Menu,
        _ => format!("Ты написал: {text}"),
    })
}

/// The new text of the menu message after a button press. `data` tells which button it was.
pub fn button_reply(data: &str, now: &ZonedDateTime, roll: u8) -> String {
    let answer = match data {
        "time" => time_line(now),
        "roll" => roll_line(roll),
        "about" => "Я учебный бот на Rust + библиотека teloxide.".to_owned(),
        _ => "Неизвестная кнопка".to_owned(),
    };
    format!("{answer}\n\nВыбери ещё что-нибудь:")
}

/// The error followed by its causes: "a network error" alone does not say what went wrong.
pub fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(next) = cause {
        let message = next.to_string();
        if !text.ends_with(&message) {
            text.push_str(": ");
            text.push_str(&message);
        }
        cause = next.source();
    }
    text
}

/// The bot that asks Telegram who it is only once.
///
/// The dispatcher asks again when it starts and panics if that request fails, so the answer the
/// program has already received is reused.
pub type CachedBot = CacheMe<Bot>;

/// The bot connected to its handlers, ready to poll Telegram for updates.
///
/// Updates of one chat are handled in the order they arrive. A failed request is logged and does not
/// stop the bot.
pub fn dispatcher(bot: CachedBot) -> Dispatcher<CachedBot, RequestError, DefaultKey> {
    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(on_message))
        .branch(Update::filter_callback_query().endpoint(on_button));

    Dispatcher::builder(bot, handler)
        .enable_ctrlc_handler()
        .build()
}

/// Answers a text message; anything else, such as a photo or a sticker, is ignored.
async fn on_message(bot: CachedBot, message: Message) -> ResponseResult<()> {
    let Some(text) = message.text() else {
        return Ok(());
    };
    let first_name = message.from.as_ref().map(|user| user.first_name.as_str());

    match reply(text, first_name, &ZonedDateTime::now(), roll()) {
        Reply::Text(answer) => bot.send_message(message.chat.id, answer).await?,
        Reply::Menu => {
            bot.send_message(message.chat.id, "Выбери действие:")
                .reply_markup(menu())
                .await?
        }
    };
    Ok(())
}

/// Stops the spinner on the pressed button and rewrites the menu message, keeping the buttons.
async fn on_button(bot: CachedBot, query: CallbackQuery) -> ResponseResult<()> {
    bot.answer_callback_query(query.id.clone()).await?;

    if let Some(message) = &query.message {
        let data = query.data.as_deref().unwrap_or_default();
        let text = button_reply(data, &ZonedDateTime::now(), roll());
        bot.edit_message_text(message.chat().id, message.id(), text)
            .reply_markup(menu())
            .await?;
    }
    Ok(())
}

fn menu() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new([
        vec![
            InlineKeyboardButton::callback("🕒 Время", "time"),
            InlineKeyboardButton::callback("🎲 Число", "roll"),
        ],
        vec![InlineKeyboardButton::callback("ℹ️ О боте", "about")],
    ])
}

/// The date, the time and the name of the time zone; the offset stands in for an unnamed zone.
fn time_line(now: &ZonedDateTime) -> String {
    let zone = match now.time_zone().iana_name() {
        Some(name) => name.to_owned(),
        None => now.strftime("%:z").to_string(),
    };
    format!("🕒 {} ({zone})", now.strftime("%d.%m.%Y %H:%M:%S"))
}

fn roll_line(roll: u8) -> String {
    format!("🎲 Выпало: {roll}")
}

fn roll() -> u8 {
    rand::random_range(1..=100)
}

/// The ASCII white space that ends a command.
fn is_separator(symbol: char) -> bool {
    matches!(symbol, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}
