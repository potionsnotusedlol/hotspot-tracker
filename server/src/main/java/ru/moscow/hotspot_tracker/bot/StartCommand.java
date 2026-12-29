package ru.moscow.hotspot_tracker.bot;

import org.springframework.context.annotation.Profile;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;

/** {@code /start}: the greeting (FR-TG-01). */
@Component
@Order(1)
@Profile(BotProperties.PROFILE)
public class StartCommand implements CommandHandler {

    @Override
    public String command() {
        return "start";
    }

    @Override
    public String description() {
        return "приветствие";
    }

    @Override
    public String reply(long chatId, String arguments) {
        return "Здравствуйте! Это бот LineAccess о точках городского Wi-Fi Москвы.\n"
                + "Что он умеет сейчас, покажет /help.";
    }
}
