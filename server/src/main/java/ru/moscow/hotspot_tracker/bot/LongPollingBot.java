package ru.moscow.hotspot_tracker.bot;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;
import org.telegram.telegrambots.longpolling.util.DefaultLongPollingUpdateConsumer;
import org.telegram.telegrambots.meta.api.methods.send.SendMessage;
import org.telegram.telegrambots.meta.api.objects.Update;
import org.telegram.telegrambots.meta.exceptions.TelegramApiException;
import org.telegram.telegrambots.meta.exceptions.TelegramApiRequestException;
import org.telegram.telegrambots.meta.generics.TelegramClient;

/** Takes the updates of Telegram one by one, on one thread, and sends what the router answers (FR-TG-01). */
@Component
@Profile(BotProperties.PROFILE)
public class LongPollingBot extends DefaultLongPollingUpdateConsumer {

    private static final Logger LOG = LoggerFactory.getLogger(LongPollingBot.class);

    private final UpdateRouter router;
    private final TelegramClient client;

    public LongPollingBot(UpdateRouter router, TelegramClient client) {
        this.router = router;
        this.client = client;
    }

    @Override
    // An exception that gets out reaches the thread of the library, which prints its message
    @SuppressWarnings("PMD.AvoidCatchingGenericException")
    public void consume(Update update) {
        try {
            router.route(update).ifPresent(this::send);
        } catch (RuntimeException e) {
            RuntimeException safe = SafeLog.withoutMessage(e);
            LOG.error("An update was not handled", safe);
        }
    }

    private void send(SendMessage message) {
        try {
            client.execute(message);
        } catch (TelegramApiRequestException e) {
            // Not the description of Telegram: it may quote the text of the answer
            Integer code = e.getErrorCode();
            LOG.warn("An answer was not sent: Telegram refused it with error {}", code);
        } catch (TelegramApiException e) {
            String reason = e.getClass().getSimpleName();
            LOG.warn("An answer was not sent: {}", reason);
        }
    }
}
