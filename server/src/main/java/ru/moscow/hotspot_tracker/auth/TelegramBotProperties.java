package ru.moscow.hotspot_tracker.auth;

import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

/**
 * Shared secret the Telegram bot sends in {@code X-Bot-Token} (FR-AUTH-05).
 */
@Component
@ConfigurationProperties(prefix = "app.telegram")
public class TelegramBotProperties {

    private String botToken = "";

    public String getBotToken() {
        return botToken;
    }

    public void setBotToken(String botToken) {
        this.botToken = botToken;
    }
}
