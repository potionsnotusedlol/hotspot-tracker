//! What the bot says, without Telegram.

use hotspot_tgbot::{Reply, button_reply, reply};
use jiff::ZonedDateTime;
use jiff::civil::date;
use jiff::tz::{TimeZone, offset};

fn moment() -> ZonedDateTime {
    date(2026, 12, 30)
        .at(0, 5, 9, 0)
        .in_tz("Europe/Moscow")
        .expect("the time zone database knows Moscow")
}

fn answer(text: &str) -> Reply {
    reply(text, Some("Анна"), &moment(), 42)
}

fn said(text: &str) -> Reply {
    Reply::Text(text.to_owned())
}

#[test]
fn start_greets_the_sender_by_name() {
    assert_eq!(
        answer("/start"),
        said("Привет, Анна! 👋\nЯ простой бот на Rust.\nНапиши /help, чтобы увидеть команды.")
    );
}

#[test]
fn start_without_a_sender_greets_a_friend() {
    let Reply::Text(text) = reply("/start", None, &moment(), 42) else {
        panic!("a greeting is a text message");
    };
    assert!(text.starts_with("Привет, друг!"), "{text}");
}

#[test]
fn help_lists_every_command() {
    let Reply::Text(text) = answer("/help") else {
        panic!("the help is a text message");
    };
    for command in ["/start", "/help", "/time", "/roll", "/menu"] {
        assert!(text.contains(command), "{command} is missing from:\n{text}");
    }
    assert!(text.starts_with("Доступные команды:\n"), "{text}");
    assert!(
        text.ends_with("Любой другой текст я просто повторю."),
        "{text}"
    );
}

#[test]
fn time_names_the_time_zone() {
    assert_eq!(
        answer("/time"),
        said("🕒 30.12.2026 00:05:09 (Europe/Moscow)")
    );
}

#[test]
fn time_gives_the_offset_of_an_unnamed_zone() {
    let now = date(2026, 1, 2)
        .at(3, 4, 5, 0)
        .to_zoned_datetime(TimeZone::fixed(offset(3)))
        .expect("a fixed offset fits any time");
    assert_eq!(
        reply("/time", None, &now, 1),
        said("🕒 02.01.2026 03:04:05 (+03:00)")
    );
}

#[test]
fn roll_reports_the_number() {
    assert_eq!(answer("/roll"), said("🎲 Выпало: 42"));
}

#[test]
fn menu_asks_for_the_buttons() {
    assert_eq!(answer("/menu"), Reply::Menu);
}

#[test]
fn a_command_may_be_written_in_any_case_with_the_bot_name_and_extra_words() {
    for text in [
        "/ROLL",
        "  /roll  ",
        "/roll@hotspot_bot",
        "/Roll@hotspot_bot now",
        "/roll\nplease",
    ] {
        assert_eq!(answer(text), said("🎲 Выпало: 42"), "{text:?}");
    }
}

#[test]
fn other_text_is_repeated_without_the_outer_spaces() {
    assert_eq!(answer("  Привет, бот  "), said("Ты написал: Привет, бот"));
    assert_eq!(answer("/rolls"), said("Ты написал: /rolls"));
    assert_eq!(answer("roll"), said("Ты написал: roll"));
    assert_eq!(answer("скажи /help"), said("Ты написал: скажи /help"));
}

/// The first version split these into nothing and failed on them.
#[test]
fn a_lone_at_sign_is_repeated_like_any_other_text() {
    for text in ["@", "@@", "@someone"] {
        assert_eq!(answer(text), said(&format!("Ты написал: {text}")), "{text}");
    }
}

#[test]
fn every_button_has_its_answer() {
    let cases = [
        ("time", "🕒 30.12.2026 00:05:09 (Europe/Moscow)"),
        ("roll", "🎲 Выпало: 7"),
        ("about", "Я учебный бот на Rust + библиотека teloxide."),
        ("", "Неизвестная кнопка"),
        ("Time", "Неизвестная кнопка"),
    ];
    for (data, expected) in cases {
        assert_eq!(
            button_reply(data, &moment(), 7),
            format!("{expected}\n\nВыбери ещё что-нибудь:"),
            "{data:?}"
        );
    }
}
