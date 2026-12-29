//! Starts the bot with the token from the `BOT_TOKEN` variable, so that the token stays out of the
//! code.

use std::process::ExitCode;

use teloxide::prelude::*;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .init();

    let token = std::env::var("BOT_TOKEN").unwrap_or_default();
    if token.trim().is_empty() {
        eprintln!("Ошибка: не задана переменная окружения BOT_TOKEN.");
        eprintln!("Получите токен у @BotFather и задайте его, см. README.md");
        return ExitCode::FAILURE;
    }

    let bot = Bot::new(token).cache_me();
    if let Err(error) = bot.get_me().await {
        let reason = hotspot_tgbot::describe(&error);
        eprintln!("Не удалось запустить бота. Причина: {reason}");
        eprintln!(
            "Ошибка 401 значит неверный токен. Проверьте BOT_TOKEN и подключение к интернету."
        );
        return ExitCode::FAILURE;
    }

    let mut dispatcher = hotspot_tgbot::dispatcher(bot);
    stop_on_terminate(dispatcher.shutdown_token());
    println!("Бот запущен. Для остановки нажмите Ctrl+C.");
    dispatcher.dispatch().await;
    ExitCode::SUCCESS
}

/// Stops the bot on `SIGTERM`, which is how containers and service managers ask it to quit.
#[cfg(unix)]
fn stop_on_terminate(token: teloxide::dispatching::ShutdownToken) {
    use tokio::signal::unix::{SignalKind, signal};

    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        tracing::warn!("SIGTERM will not stop the bot gracefully");
        return;
    };
    tokio::spawn(async move {
        terminate.recv().await;
        if let Ok(stopped) = token.shutdown() {
            stopped.await;
        }
    });
}

#[cfg(not(unix))]
fn stop_on_terminate(_token: teloxide::dispatching::ShutdownToken) {}
