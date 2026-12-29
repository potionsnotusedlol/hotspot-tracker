package ru.moscow.hotspot_tracker.main;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.Mockito.verify;

import org.junit.jupiter.api.Test;
import org.springframework.test.context.ActiveProfiles;
import org.springframework.test.context.TestPropertySource;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.telegram.telegrambots.longpolling.TelegramBotsLongPollingApplication;
import ru.moscow.hotspot_tracker.bot.LongPollingBot;

/** The whole application with the profile of the bot; only the connection to Telegram is replaced. */
@ActiveProfiles("bot")
@TestPropertySource(properties = "app.bot.token=123:test")
class BotWiringTest extends AbstractIntegrationTest {

    @MockitoBean
    private TelegramBotsLongPollingApplication telegramBots;

    @Test
    void theStartedApplicationRegistersTheBot() throws Exception {
        verify(telegramBots).registerBot(eq("123:test"), any(LongPollingBot.class));
    }
}
