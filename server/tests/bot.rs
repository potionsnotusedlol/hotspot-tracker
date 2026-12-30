//! The bot against a local server that plays Telegram: no network and no real token.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use hotspot_server::bot::polling::Bot;
use hotspot_server::config::BotConfig;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing_subscriber::fmt::MakeWriter;

const TOKEN: &str = "123456:secret-token-of-the-test";

/// What Telegram answers: the status and the body.
type Answer = (StatusCode, String);

fn ok(result: Value) -> Answer {
    (
        StatusCode::OK,
        json!({ "ok": true, "result": result }).to_string(),
    )
}

fn refused(status: StatusCode) -> Answer {
    let body = json!({ "ok": false, "error_code": status.as_u16(), "description": "no: личное" });
    (status, body.to_string())
}

fn text(update_id: i64, chat_id: i64, text: &str) -> Value {
    json!({
        "update_id": update_id,
        "message": { "message_id": 1, "chat": { "id": chat_id, "type": "private" }, "text": text },
    })
}

/// Answers prepared in advance; a method without one gets the usual answer of Telegram.
#[derive(Default)]
struct Script {
    webhook: VecDeque<Answer>,
    polls: VecDeque<Answer>,
    sends: VecDeque<Answer>,
}

struct Telegram {
    script: Mutex<Script>,
    calls: mpsc::UnboundedSender<(String, Value)>,
}

async fn answer(State(telegram): State<Arc<Telegram>>, uri: Uri, body: Bytes) -> Answer {
    let method = uri
        .path()
        .strip_prefix(&format!("/bot{TOKEN}/"))
        .expect("the token is in the path")
        .to_owned();
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let _ = telegram.calls.send((method.clone(), body));
    let prepared = {
        let mut script = telegram.script.lock().unwrap();
        match method.as_str() {
            "deleteWebhook" => script.webhook.pop_front(),
            "getUpdates" => script.polls.pop_front(),
            "sendMessage" => script.sends.pop_front(),
            other => panic!("unexpected method {other}"),
        }
    };
    match prepared {
        Some(answer) => answer,
        None if method == "getUpdates" => {
            // The real Telegram holds an empty poll open.
            tokio::time::sleep(Duration::from_millis(100)).await;
            ok(json!([]))
        }
        None if method == "sendMessage" => ok(json!({ "message_id": 2 })),
        None => ok(json!(true)),
    }
}

/// Starts the fake and returns the settings of a bot that talks to it, with the calls it receives.
async fn telegram(script: Script) -> (BotConfig, mpsc::UnboundedReceiver<(String, Value)>) {
    let (calls, received) = mpsc::unbounded_channel();
    let telegram = Arc::new(Telegram {
        script: Mutex::new(script),
        calls,
    });
    let app = Router::new().fallback(answer).with_state(telegram);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut config = BotConfig::new(TOKEN);
    config.api_url = format!("http://{address}");
    (config, received)
}

/// The next call of the method, skipping the others.
async fn next(calls: &mut mpsc::UnboundedReceiver<(String, Value)>, method: &str) -> Value {
    let found = async {
        loop {
            let (name, body) = calls.recv().await.expect("the fake is running");
            if name == method {
                return body;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), found)
        .await
        .unwrap_or_else(|_| panic!("no call of {method}"))
}

/// Everything logged on this thread while the guard lives.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let log = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .with_writer(log.clone())
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        (log, guard)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Log {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[tokio::test]
async fn a_start_message_is_answered_through_telegram() {
    let script = Script {
        polls: VecDeque::from([ok(json!([text(7, 5, "/start")]))]),
        ..Script::default()
    };
    let (config, mut calls) = telegram(script).await;

    let bot = Bot::start(&config).await.unwrap();
    assert_eq!(calls.recv().await.unwrap().0, "deleteWebhook");
    let polling = tokio::spawn(bot.run());

    let first = next(&mut calls, "getUpdates").await;
    assert_eq!(first, json!({ "offset": 0, "timeout": 50 }));
    let sent = next(&mut calls, "sendMessage").await;
    assert_eq!(sent["chat_id"], 5);
    assert_eq!(sent["parse_mode"], "HTML");
    assert!(
        sent["text"].as_str().unwrap().contains("LineAccess"),
        "{sent}"
    );
    // The update is confirmed by the next request.
    assert_eq!(next(&mut calls, "getUpdates").await["offset"], 8);
    polling.abort();
}

#[tokio::test]
async fn failures_of_telegram_do_not_stop_the_bot_and_stay_out_of_the_log() {
    let (log, _guard) = Log::capture();
    let script = Script {
        polls: VecDeque::from([
            (StatusCode::BAD_GATEWAY, "<html>bad gateway</html>".into()),
            refused(StatusCode::CONFLICT),
            ok(json!([
                { "update_id": 1, "message": { "chat": "личное" } },
                { "update_id": 2, "edited_message": { "chat": { "id": 5, "type": "private" } } },
                text(3, 5, "личное"),
                text(4, 6, "/help"),
            ])),
        ]),
        sends: VecDeque::from([refused(StatusCode::FORBIDDEN)]),
        ..Script::default()
    };
    let (config, mut calls) = telegram(script).await;

    let polling = tokio::spawn(Bot::start(&config).await.unwrap().run());

    // The first answer is refused, the second one still goes out.
    assert_eq!(next(&mut calls, "sendMessage").await["chat_id"], 5);
    let help = next(&mut calls, "sendMessage").await;
    assert_eq!(help["chat_id"], 6);
    assert!(help["text"].as_str().unwrap().contains("/start"), "{help}");
    assert_eq!(next(&mut calls, "getUpdates").await["offset"], 5);
    polling.abort();

    let log = log.text();
    for expected in [
        "GetUpdates failed",
        "error=Telegram refused it with error 502",
        "error=Telegram refused it with error 409",
        "An update was not handled",
        "An answer was not sent: Telegram refused it with error 403",
    ] {
        assert!(log.contains(expected), "{expected}: {log}");
    }
    assert!(!log.contains(TOKEN) && !log.contains("личное"), "{log}");
}

#[tokio::test]
async fn the_bot_does_not_start_with_a_refused_token_or_without_telegram() {
    let script = Script {
        webhook: VecDeque::from([refused(StatusCode::UNAUTHORIZED)]),
        ..Script::default()
    };
    let (config, _calls) = telegram(script).await;
    // Nothing listens on the port of a listener that is already closed.
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut unreachable = BotConfig::new(TOKEN);
    unreachable.api_url = format!("http://{closed}");

    for config in [config, unreachable] {
        let Err(error) = Bot::start(&config).await else {
            panic!("the bot started");
        };
        let shown = format!("{error:?} {error:#}");
        assert!(shown.contains("The bot did not start"), "{shown}");
        assert!(
            !shown.contains(TOKEN) && !shown.contains("личное"),
            "{shown}"
        );
    }
    assert!(!format!("{:?}", BotConfig::new(TOKEN)).contains(TOKEN));
}
