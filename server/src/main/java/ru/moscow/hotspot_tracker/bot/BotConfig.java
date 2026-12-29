package ru.moscow.hotspot_tracker.bot;

import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.context.annotation.Profile;
import org.telegram.telegrambots.client.okhttp.OkHttpTelegramClient;
import org.telegram.telegrambots.longpolling.TelegramBotsLongPollingApplication;
import org.telegram.telegrambots.meta.generics.TelegramClient;

/** The connection to Telegram: the client that sends and the long polling that receives (FR-TG-09). */
@Configuration(proxyBeanMethods = false)
@Profile(BotProperties.PROFILE)
public class BotConfig {

    @Bean
    TelegramClient telegramClient(BotProperties properties) {
        return new OkHttpTelegramClient(properties.getToken());
    }

    @Bean
    TelegramBotsLongPollingApplication telegramBots() {
        return new TelegramBotsLongPollingApplication();
    }

    @Bean
    BotPolling botPolling(
            TelegramBotsLongPollingApplication telegramBots, BotProperties properties, LongPollingBot bot) {
        return new BotPolling(telegramBots, properties.getToken(), bot);
    }
}
