package ru.moscow.hotspot_tracker.bot;

import org.springframework.beans.factory.InitializingBean;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;

/** Settings of the bot. The application does not start with the profile "bot" and without a token. */
@Component
@Profile(BotProperties.PROFILE)
@ConfigurationProperties(prefix = "app.bot")
public class BotProperties implements InitializingBean {

    static final String PROFILE = "bot";

    private String token = "";
    private int rateLimit = 20;

    @Override
    public void afterPropertiesSet() {
        if (token == null || token.isBlank()) {
            throw new IllegalStateException("app.bot.token is empty: set TELEGRAM_BOT_TOKEN to start the bot");
        }
        if (rateLimit < 1) {
            throw new IllegalStateException("app.bot.rate-limit must be at least 1");
        }
    }

    public String getToken() {
        return token;
    }

    public void setToken(String token) {
        this.token = token;
    }

    public int getRateLimit() {
        return rateLimit;
    }

    public void setRateLimit(int rateLimit) {
        this.rateLimit = rateLimit;
    }
}
