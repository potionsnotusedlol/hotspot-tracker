package ru.moscow.hotspot_tracker.bot;

import java.util.concurrent.atomic.AtomicBoolean;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.context.SmartLifecycle;
import org.telegram.telegrambots.longpolling.TelegramBotsLongPollingApplication;
import org.telegram.telegrambots.longpolling.interfaces.LongPollingUpdateConsumer;
import org.telegram.telegrambots.meta.exceptions.TelegramApiException;

/** Starts the polling when all beans are ready and ends it before they are destroyed. */
class BotPolling implements SmartLifecycle {

    private static final Logger LOG = LoggerFactory.getLogger(BotPolling.class);

    private final TelegramBotsLongPollingApplication telegramBots;
    private final String token;
    private final LongPollingUpdateConsumer bot;
    private final AtomicBoolean running = new AtomicBoolean();

    BotPolling(TelegramBotsLongPollingApplication telegramBots, String token, LongPollingUpdateConsumer bot) {
        this.telegramBots = telegramBots;
        this.token = token;
        this.bot = bot;
    }

    @Override
    public void start() {
        try {
            // The returned session is not kept: its toString holds the token
            telegramBots.registerBot(token, bot);
        } catch (TelegramApiException e) {
            throw new IllegalStateException("The bot did not start: Telegram is unreachable or refused the token", e);
        }
        running.set(true);
    }

    @Override
    // close() of the library declares Exception
    @SuppressWarnings("PMD.AvoidCatchingGenericException")
    public void stop() {
        if (running.compareAndSet(true, false)) {
            try {
                telegramBots.close();
            } catch (Exception e) {
                RuntimeException safe = SafeLog.withoutMessage(e);
                LOG.warn("The bot did not stop cleanly", safe);
            }
        }
    }

    @Override
    public boolean isRunning() {
        return running.get();
    }
}
