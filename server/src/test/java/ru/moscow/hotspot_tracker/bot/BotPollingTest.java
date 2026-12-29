package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.Mockito.doThrow;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.times;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.telegram.telegrambots.longpolling.TelegramBotsLongPollingApplication;
import org.telegram.telegrambots.longpolling.interfaces.LongPollingUpdateConsumer;
import org.telegram.telegrambots.meta.exceptions.TelegramApiException;

@ExtendWith(OutputCaptureExtension.class)
class BotPollingTest {

    private final TelegramBotsLongPollingApplication telegramBots = mock(TelegramBotsLongPollingApplication.class);
    private final LongPollingUpdateConsumer bot = mock(LongPollingUpdateConsumer.class);
    private final BotPolling polling = new BotPolling(telegramBots, "123:test", bot);

    @Test
    void registersTheBotAndClosesTheConnectionOnce() throws Exception {
        polling.start();
        assertThat(polling.isRunning()).isTrue();
        verify(telegramBots).registerBot("123:test", bot);

        polling.stop();
        polling.stop();

        assertThat(polling.isRunning()).isFalse();
        verify(telegramBots, times(1)).close();
    }

    @Test
    void aFailedRegistrationStopsTheStart() throws Exception {
        when(telegramBots.registerBot("123:test", bot)).thenThrow(new TelegramApiException("refused"));

        assertThatThrownBy(polling::start)
                .isInstanceOf(IllegalStateException.class)
                .hasMessageContaining("The bot did not start");
        assertThat(polling.isRunning()).isFalse();
        polling.stop();
        verify(telegramBots, never()).close();
    }

    @Test
    void aFailedCloseIsOnlyLogged(CapturedOutput output) throws Exception {
        doThrow(new TelegramApiException("busy")).when(telegramBots).close();
        polling.start();

        polling.stop();

        assertThat(output).contains("The bot did not stop cleanly");
    }
}
