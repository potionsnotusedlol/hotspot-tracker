# Telegram bot

A demo bot built with [teloxide](https://github.com/teloxide/teloxide). It polls Telegram for updates,
so it needs no public address.

Commands: `/start`, `/help`, `/time`, `/roll`, `/menu` (buttons). Any other text is repeated back.

## 1. Get a token

1. Open [@BotFather](https://t.me/BotFather) in Telegram.
2. Send `/newbot` and pick a name and a username (it has to end with `bot`).
3. BotFather replies with a token such as `123456789:AAH...`. Keep it secret.

## 2. Build

Install Rust with [rustup](https://rustup.rs/), then run in this folder:

```powershell
cargo build --release
```

The result is `target\release\hotspot-tgbot.exe` (`target/release/hotspot-tgbot` elsewhere).

## 3. Run

Double-click `run.bat`: it asks for the token if `BOT_TOKEN` is not set. Or run it by hand:

```powershell
$env:BOT_TOKEN = "YOUR_TOKEN"
cargo run --release
```

Stop it with `Ctrl+C`. Then open your bot in Telegram, press **Start** and send `/help`.

`RUST_LOG` changes what is logged; the default is `info`.

## Test

```powershell
cargo test
```

The tests need no token and no network: they run the bot against a stand-in for the Bot API.

## How it is put together

- `src/main.rs` reads the token from `BOT_TOKEN` and starts polling.
- `src/lib.rs` handles messages and button presses. A new command is a new branch in `reply`.

## Common problems

| Symptom | Cause |
|---|---|
| The bot asks for the `BOT_TOKEN` variable | No token was given, see step 3 |
| `Invalid bot token` at start | Wrong token, copy it from BotFather again |
| A network error at start | Telegram cannot be reached from this network |
| The bot does not answer | Check that it is running and that the chat is with this bot; a second copy with the same token causes a conflict (`409`) |
