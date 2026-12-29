package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.verifyNoInteractions;
import static org.mockito.Mockito.when;

import java.util.Optional;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.telegram.telegrambots.meta.api.methods.send.SendMessage;
import org.telegram.telegrambots.meta.api.objects.Update;
import org.telegram.telegrambots.meta.exceptions.TelegramApiException;
import org.telegram.telegrambots.meta.exceptions.TelegramApiRequestException;
import org.telegram.telegrambots.meta.generics.TelegramClient;

@ExtendWith(OutputCaptureExtension.class)
class LongPollingBotTest {

    private final UpdateRouter router = mock(UpdateRouter.class);
    private final TelegramClient client = mock(TelegramClient.class);
    private final LongPollingBot bot = new LongPollingBot(router, client);
    private final Update update = TelegramUpdates.text("private", "личное");
    private final SendMessage answer =
            SendMessage.builder().chatId(5L).text("ответ").build();

    @Test
    void sendsWhatTheRouterAnswers() throws TelegramApiException {
        when(router.route(update)).thenReturn(Optional.of(answer));

        bot.consume(update);

        verify(client).execute(answer);
    }

    @Test
    void sendsNothingWithoutAnAnswer() {
        when(router.route(update)).thenReturn(Optional.empty());

        bot.consume(update);

        verifyNoInteractions(client);
    }

    @Test
    void aFailedSendDoesNotPutTheDescriptionInTheLog(CapturedOutput output) throws TelegramApiException {
        when(router.route(update)).thenReturn(Optional.of(answer));
        when(client.execute(any(SendMessage.class))).thenThrow(new TelegramApiException("cannot parse: личное"));

        bot.consume(update);

        assertThat(output)
                .contains("An answer was not sent: TelegramApiException")
                .doesNotContain("личное");
    }

    @Test
    void aRefusedSendLogsOnlyTheErrorCode(CapturedOutput output) throws TelegramApiException {
        TelegramApiRequestException refused = mock(TelegramApiRequestException.class);
        when(refused.getErrorCode()).thenReturn(403);
        when(refused.getMessage()).thenReturn("blocked: личное");
        when(router.route(update)).thenReturn(Optional.of(answer));
        when(client.execute(any(SendMessage.class))).thenThrow(refused);

        bot.consume(update);

        assertThat(output).contains("Telegram refused it with error 403").doesNotContain("личное");
    }

    @Test
    void aFailedUpdateStaysOnThisSide(CapturedOutput output) {
        when(router.route(update)).thenThrow(new IllegalStateException("личное"));

        bot.consume(update);

        assertThat(output)
                .contains("An update was not handled", "java.lang.IllegalStateException")
                .doesNotContain("личное");
    }
}
