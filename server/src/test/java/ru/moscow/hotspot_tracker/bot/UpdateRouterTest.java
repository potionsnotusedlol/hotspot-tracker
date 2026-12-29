package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.time.Clock;
import java.util.List;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.NullAndEmptySource;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.springframework.context.annotation.AnnotationConfigApplicationContext;
import org.telegram.telegrambots.meta.api.methods.ParseMode;

@ExtendWith(OutputCaptureExtension.class)
class UpdateRouterTest {

    private AnnotationConfigApplicationContext context;
    private UpdateRouter router;

    @BeforeEach
    void start() {
        context = new AnnotationConfigApplicationContext();
        context.getEnvironment().setActiveProfiles(BotProperties.PROFILE);
        context.registerBean(ChatRateLimiter.class, () -> new ChatRateLimiter(20, Clock.systemUTC()));
        context.register(StartCommand.class, HelpCommand.class, UpdateRouter.class);
        context.refresh();
        router = context.getBean(UpdateRouter.class);
    }

    @AfterEach
    void stop() {
        context.close();
    }

    @Test
    void startGreetsAndPointsToHelp() {
        assertThat(router.reply(1, "/start")).contains("LineAccess").contains("/help");
    }

    @Test
    void helpListsTheWorkingCommands() {
        assertThat(router.reply(1, "/help"))
                .isEqualTo("Доступные команды:\n/start — приветствие\n/help — список команд");
    }

    @ParameterizedTest
    @ValueSource(strings = {"/help@lineaccess_bot", "  /help  ", "/HELP", "/help now", "/help\nnow"})
    void helpIsFoundInAllItsForms(String text) {
        assertThat(router.reply(1, text)).isEqualTo(router.reply(1, "/help"));
    }

    @ParameterizedTest
    @NullAndEmptySource
    @ValueSource(strings = {"   ", "привет", "/unknown", "/", "/ help", "/helpme", "help", "/@", "/@lineaccess_bot"})
    void anythingElseGetsAHint(String text) {
        assertThat(router.reply(1, text)).isEqualTo(UpdateRouter.HINT);
    }

    @Test
    void aCommandGetsItsChatAndArguments() {
        UpdateRouter echo = routerOf(command("echo", (chatId, arguments) -> chatId + ":" + arguments));

        assertThat(echo.reply(7, "/echo@bot   два слова ")).isEqualTo("7:два слова");
        assertThat(echo.reply(7, "/echo")).isEqualTo("7:");
        assertThat(echo.reply(7, "/echo\nпервая\nвторая")).isEqualTo("7:первая\nвторая");
    }

    @Test
    void aFailedCommandShowsNoDetailsAndKeepsTheTextOutOfTheLog(CapturedOutput output) {
        UpdateRouter failing = routerOf(command("fail", (chatId, arguments) -> {
            throw new IllegalArgumentException("bad input: " + arguments);
        }));

        assertThat(failing.reply(1, "/fail личное")).isEqualTo(UpdateRouter.FAILURE);
        assertThat(output)
                .contains("Command /fail failed", "java.lang.IllegalArgumentException")
                .doesNotContain("личное", "bad input");
    }

    @Test
    void twoCommandsOfOneNameAreRefused() {
        List<CommandHandler> twice = List.of(new StartCommand(), new StartCommand());

        assertThatThrownBy(() -> routerOf(twice.toArray(CommandHandler[]::new)))
                .isInstanceOf(IllegalStateException.class);
    }

    @Test
    void answersAPrivateMessageInTheHtmlMode() {
        assertThat(router.route(TelegramUpdates.text("private", "/start"))).hasValueSatisfying(answer -> {
            assertThat(answer.getChatId()).isEqualTo("5");
            assertThat(answer.getText()).isEqualTo(router.reply(5, "/start"));
            assertThat(answer.getParseMode()).isEqualTo(ParseMode.HTML);
        });
    }

    @ParameterizedTest
    @ValueSource(strings = {"group", "supergroup", "channel"})
    void staysSilentOutsidePrivateChats(String chatType) {
        assertThat(router.route(TelegramUpdates.text(chatType, "/start"))).isEmpty();
    }

    @Test
    void staysSilentForAnUpdateThatIsNotANewMessage() {
        var edited = TelegramUpdates.read("""
                {"update_id": 1, "edited_message": {"message_id": 1, "date": 0,
                 "chat": {"id": 5, "type": "private"}, "text": "/start"}}
                """);

        assertThat(router.route(edited)).isEmpty();
    }

    @Test
    void aPhotoGetsAHint() {
        assertThat(router.route(TelegramUpdates.photo()))
                .hasValueSatisfying(answer -> assertThat(answer.getText()).isEqualTo(UpdateRouter.HINT));
    }

    @Test
    void appliesTheLimitOfTheChat() {
        for (int message = 1; message <= 20; message++) {
            assertThat(router.route(TelegramUpdates.text("private", "/help"))).isPresent();
        }

        assertThat(router.route(TelegramUpdates.text("private", "/help")))
                .hasValueSatisfying(answer -> assertThat(answer.getText()).isEqualTo(ChatRateLimiter.WARNING));
        assertThat(router.route(TelegramUpdates.text("private", "/help"))).isEmpty();
    }

    private static UpdateRouter routerOf(CommandHandler... commands) {
        return new UpdateRouter(List.of(commands), new ChatRateLimiter(20, Clock.systemUTC()));
    }

    private interface Reply {
        String to(long chatId, String arguments);
    }

    private static CommandHandler command(String name, Reply reply) {
        return new CommandHandler() {
            @Override
            public String command() {
                return name;
            }

            @Override
            public String description() {
                return name;
            }

            @Override
            public String reply(long chatId, String arguments) {
                return reply.to(chatId, arguments);
            }
        };
    }
}
