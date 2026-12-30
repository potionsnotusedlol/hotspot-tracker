# 0001. Telegram bot inside the server, on the Bot API over reqwest

Status: accepted, 2026-12-30. Requirements: FR-TG-01, FR-TG-09.

## Context

The bot receives messages by long polling and answers in the HTML mode. The logic lives in the service layer, so the bot has to reach the services. The server already has `reqwest` for HTTP.

## Decision

The bot is part of the server, in the module `bot`, off unless `TELEGRAM_BOT_ENABLED=true`, and calls the services in the same process.

It needs three methods of the Bot API (`deleteWebhook`, `getUpdates`, `sendMessage`), so it calls them with `reqwest` instead of a bot library.

## Consequences

- A new method or field of the Bot API is added by hand in `bot/telegram.rs`.
- A new command is a `CommandHandler` in the list of `bot/polling.rs`; `/help` lists it by itself.
- Only one running instance may have the bot: Telegram gives the updates of one token to one consumer.
- With the bot enabled, the server does not start without a token, and also not if Telegram is unreachable or refuses the token at that moment.
- The token is a part of the address of every request, so errors of requests are kept without their address.

## Running

```bash
TELEGRAM_BOT_ENABLED=true TELEGRAM_BOT_TOKEN=<token from BotFather> cargo run
```

`TELEGRAM_BOT_RATE_LIMIT` is the number of messages of one chat answered within a minute, 20 by default. The token comes from the environment only and is never committed.
