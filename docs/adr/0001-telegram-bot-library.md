# 0001. TelegramBots for the Telegram bot

Status: accepted, 2026-12-30. Requirements: FR-TG-01, FR-TG-09.

## Context

The bot receives messages by long polling and answers in the HTML mode. The server runs on Java 25 and Spring Boot 4.1. The logic lives in the service layer, so the bot has to reach the services.

## Decision

Use `org.telegram:telegrambots-longpolling` and `org.telegram:telegrambots-client` 10.4.0, without a Spring Boot starter: `telegrambots-springboot-longpolling-starter` 10.4.0 is built against Spring Boot 3.5.5.

The bot is part of the server, in the package `bot`, behind the Spring profile `bot`, and calls the services in the same process.

## Consequences

- The library is wired by hand in `BotConfig`.
- Only one running instance may have the profile: Telegram gives the updates of one token to one consumer.
- With the profile, the application does not start without a token, and also not if Telegram is unreachable or refuses the token at that moment.
- The library brings OkHttp 4.12 and the Kotlin standard library.
- The token is a part of the address of every request, and `toString` of the library's `BotSession` contains it, so the session is never kept or logged.

## Running

```bash
SPRING_PROFILES_ACTIVE=bot TELEGRAM_BOT_TOKEN=<token from BotFather> ./gradlew bootRun
```

The token comes from the environment only and is never committed.
