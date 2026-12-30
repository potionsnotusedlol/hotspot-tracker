//! The bot against a stand-in for the Telegram Bot API that records what the bot asks of it.

use std::collections::VecDeque;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::routing::any;
use axum::{Json, Router};
use serde_json::{Value, json};
use teloxide::prelude::*;

const TOKEN: &str = "123456:test-token";
const CHAT: i64 = 42;

#[derive(Clone, Default)]
struct Telegram {
    updates: Arc<Mutex<VecDeque<Value>>>,
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    refusals: Arc<Mutex<u32>>,
    identified: Arc<Mutex<u32>>,
}

impl Telegram {
    /// Serves the stand-in on a free local port and returns a bot that talks to it.
    async fn start(&self) -> Bot {
        let app = Router::new()
            .route("/{token}/{method}", any(serve))
            .with_state(self.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a free local port");
        let address = listener.local_addr().expect("the bound address");
        tokio::spawn(async move { axum::serve(listener, app).await });

        let url = format!("http://{address}").parse().expect("a valid URL");
        Bot::new(TOKEN).set_api_url(url)
    }

    fn send_updates(&self, updates: Vec<Value>) {
        self.updates.lock().unwrap().extend(updates);
    }

    /// Runs the bot until it has made `count` calls that answer the user, and returns them.
    async fn run_until(&self, bot: Bot, count: usize) -> Vec<(String, Value)> {
        let mut dispatcher = hotspot_tgbot::dispatcher(bot.cache_me());
        let answered = async {
            while self.calls.lock().unwrap().len() < count {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::select! {
            () = dispatcher.dispatch() => panic!("the bot stopped on its own"),
            result = tokio::time::timeout(Duration::from_secs(20), answered) => {
                result.expect("the bot answered in time");
            }
        }
        self.calls.lock().unwrap().clone()
    }
}

/// Answers one Bot API request. Method names are matched in any case, as Telegram does.
async fn serve(
    State(telegram): State<Telegram>,
    Path((token, method)): Path<(String, String)>,
    body: Bytes,
) -> Json<Value> {
    assert_eq!(token, format!("bot{TOKEN}"));
    let method = method.to_lowercase();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    let result = match method.as_str() {
        "getme" if next(&telegram.identified) > 1 => {
            return Json(json!({ "ok": false, "error_code": 500, "description": "Server Error" }));
        }
        "getme" => json!({
            "id": 1,
            "is_bot": true,
            "first_name": "Hotspot",
            "username": "hotspot_bot",
            "can_join_groups": true,
            "can_read_all_group_messages": false,
            "supports_inline_queries": false,
            "can_connect_to_business": false,
            "has_main_web_app": false
        }),
        "getupdates" => {
            let batch: Vec<Value> = telegram.updates.lock().unwrap().drain(..).collect();
            if batch.is_empty() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            json!(batch)
        }
        "sendmessage" | "editmessagetext" => {
            telegram.calls.lock().unwrap().push((method, body));
            let mut refusals = telegram.refusals.lock().unwrap();
            if *refusals > 0 {
                *refusals -= 1;
                return Json(json!({
                    "ok": false,
                    "error_code": 400,
                    "description": "Bad Request: message is too long"
                }));
            }
            message(100, "sent")
        }
        "answercallbackquery" => {
            telegram.calls.lock().unwrap().push((method, body));
            json!(true)
        }
        _ => json!(true),
    };
    Json(json!({ "ok": true, "result": result }))
}

fn next(counter: &Mutex<u32>) -> u32 {
    let mut count = counter.lock().unwrap();
    *count += 1;
    *count
}

fn user() -> Value {
    json!({ "id": CHAT, "is_bot": false, "first_name": "Иван" })
}

fn message(id: i32, text: &str) -> Value {
    json!({
        "message_id": id,
        "date": 1,
        "chat": { "id": CHAT, "type": "private", "first_name": "Иван" },
        "from": user(),
        "text": text
    })
}

fn text_update(id: i32, text: &str) -> Value {
    json!({ "update_id": id, "message": message(id, text) })
}

fn button_update(id: i32, data: &str) -> Value {
    json!({
        "update_id": id,
        "callback_query": {
            "id": format!("query-{id}"),
            "from": user(),
            "chat_instance": "instance",
            "data": data,
            "message": message(7, "Выбери действие:")
        }
    })
}

fn menu() -> Value {
    json!({ "inline_keyboard": [
        [
            { "text": "🕒 Время", "callback_data": "time" },
            { "text": "🎲 Число", "callback_data": "roll" }
        ],
        [{ "text": "ℹ️ О боте", "callback_data": "about" }]
    ]})
}

#[tokio::test]
async fn messages_are_answered_in_order_and_anything_but_text_is_ignored() {
    let telegram = Telegram::default();
    let bot = telegram.start().await;
    let mut location = message(2, "");
    location.as_object_mut().unwrap().remove("text");
    location["location"] = json!({ "latitude": 55.75, "longitude": 37.62 });
    telegram.send_updates(vec![
        text_update(1, "/start"),
        json!({ "update_id": 2, "message": location }),
        text_update(3, "/menu"),
        text_update(4, "привет"),
        text_update(5, "/roll"),
    ]);

    let calls = telegram.run_until(bot, 4).await;

    assert!(
        calls
            .iter()
            .all(|(method, body)| method == "sendmessage" && body["chat_id"] == CHAT),
        "{calls:?}"
    );
    assert_eq!(
        calls[0].1["text"],
        "Привет, Иван! 👋\nЯ простой бот на Rust.\nНапиши /help, чтобы увидеть команды."
    );
    assert_eq!(calls[1].1["text"], "Выбери действие:");
    assert_eq!(calls[1].1["reply_markup"], menu());
    assert_eq!(calls[2].1["text"], "Ты написал: привет");

    let rolled = calls[3].1["text"].as_str().unwrap();
    let number: u32 = rolled
        .strip_prefix("🎲 Выпало: ")
        .expect("the roll has its usual words")
        .parse()
        .expect("a number");
    assert!((1..=100).contains(&number), "{rolled}");
}

#[tokio::test]
async fn a_button_press_is_confirmed_and_rewrites_the_menu() {
    let telegram = Telegram::default();
    let bot = telegram.start().await;
    telegram.send_updates(vec![button_update(1, "about")]);

    let calls = telegram.run_until(bot, 2).await;

    assert_eq!(calls[0].0, "answercallbackquery");
    assert_eq!(calls[0].1["callback_query_id"], "query-1");
    assert_eq!(calls[1].0, "editmessagetext");
    assert_eq!(calls[1].1["chat_id"], CHAT);
    assert_eq!(calls[1].1["message_id"], 7);
    assert_eq!(
        calls[1].1["text"],
        "Я учебный бот на Rust + библиотека teloxide.\n\nВыбери ещё что-нибудь:"
    );
    assert_eq!(calls[1].1["reply_markup"], menu());
}

#[tokio::test]
async fn a_refused_request_does_not_stop_the_bot() {
    let telegram = Telegram::default();
    let bot = telegram.start().await;
    *telegram.refusals.lock().unwrap() = 1;
    telegram.send_updates(vec![text_update(1, "первое"), text_update(2, "второе")]);

    let calls = telegram.run_until(bot, 2).await;

    assert_eq!(calls[1].1["text"], "Ты написал: второе");
}

/// The program checks the token first; the network may fail right after that.
#[tokio::test]
async fn starting_does_not_ask_telegram_who_the_bot_is_again() {
    let telegram = Telegram::default();
    let bot = telegram.start().await.cache_me();
    bot.get_me().await.expect("the first request succeeds");
    telegram.send_updates(vec![text_update(1, "привет")]);

    let mut dispatcher = hotspot_tgbot::dispatcher(bot);
    let answered = async {
        while telegram.calls.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        () = dispatcher.dispatch() => panic!("the bot stopped on its own"),
        result = tokio::time::timeout(Duration::from_secs(20), answered) => {
            result.expect("the bot answered in time");
        }
    }
    assert_eq!(*telegram.identified.lock().unwrap(), 1);
}

#[tokio::test]
async fn the_token_stays_out_of_errors() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a free local port");
    let url = format!("http://{}", listener.local_addr().unwrap())
        .parse()
        .expect("a valid URL");
    drop(listener);

    let error = Bot::new(TOKEN)
        .set_api_url(url)
        .get_me()
        .await
        .expect_err("nothing listens on the port");

    let reason = hotspot_tgbot::describe(&error);
    let shown = format!("{reason} {error:?}");
    assert!(!shown.contains("test-token"), "{shown}");
    assert!(
        reason.to_lowercase().contains("connect"),
        "the cause is missing from: {reason}"
    );
}

#[test]
fn without_a_token_the_bot_refuses_to_start() {
    let output = Command::new(env!("CARGO_BIN_EXE_hotspot-tgbot"))
        .env_remove("BOT_TOKEN")
        .output()
        .expect("the bot runs");

    assert!(!output.status.success());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("не задана переменная окружения BOT_TOKEN"),
        "{message}"
    );
}
