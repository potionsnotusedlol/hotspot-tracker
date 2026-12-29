package ru.moscow.hotspot_tracker.bot;

import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.function.Function;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;
import org.telegram.telegrambots.meta.api.methods.ParseMode;
import org.telegram.telegrambots.meta.api.methods.send.SendMessage;
import org.telegram.telegrambots.meta.api.objects.Update;
import org.telegram.telegrambots.meta.api.objects.message.Message;

/**
 * Reads an update, chooses the command and returns the answer. It does not touch the network.
 *
 * <p>Logs never hold the text of a message, so also not the message of an exception, which may quote it.
 */
@Component
@Profile(BotProperties.PROFILE)
public class UpdateRouter {

    static final String HINT = "Не понимаю такое сообщение. Список команд: /help";
    static final String FAILURE = "Что-то пошло не так. Попробуйте ещё раз позже.";

    private static final Logger LOG = LoggerFactory.getLogger(UpdateRouter.class);

    // "/name", then optionally "@name_of_the_bot", then optionally the arguments
    private static final Pattern COMMAND = Pattern.compile("/([^\\s@]*+)(?:@\\S*+)?(?:\\s++(.*))?", Pattern.DOTALL);

    private final Map<String, CommandHandler> handlers;

    private final ChatRateLimiter limiter;

    public UpdateRouter(List<CommandHandler> handlers, ChatRateLimiter limiter) {
        this.limiter = limiter;
        // Two commands of one name stop the application
        this.handlers = handlers.stream().collect(Collectors.toMap(CommandHandler::command, Function.identity()));
    }

    /**
     * Answers an update. Only messages of private chats are answered, and the limit of the chat applies.
     *
     * @param update what Telegram sent
     * @return the message to send back, empty if there is nothing to answer
     */
    public Optional<SendMessage> route(Update update) {
        Message message = update.getMessage();
        if (message == null || !message.getChat().isUserChat()) {
            return Optional.empty();
        }
        long chatId = message.getChatId();
        return switch (limiter.register(chatId)) {
            case ALLOWED -> Optional.of(answer(chatId, reply(chatId, message.getText())));
            case WARN -> Optional.of(answer(chatId, ChatRateLimiter.WARNING));
            case IGNORE -> Optional.empty();
        };
    }

    private static SendMessage answer(long chatId, String html) {
        return SendMessage.builder()
                .chatId(chatId)
                .text(html)
                .parseMode(ParseMode.HTML)
                .build();
    }

    // Whatever a command throws, the chat gets an answer without details
    @SuppressWarnings("PMD.AvoidCatchingGenericException")
    String reply(long chatId, String text) {
        Matcher command = COMMAND.matcher(text == null ? "" : text.strip());
        if (!command.matches()) {
            return HINT;
        }
        String name = command.group(1).toLowerCase(Locale.ROOT);
        CommandHandler handler = handlers.get(name);
        if (handler == null) {
            return HINT;
        }
        String arguments = Objects.requireNonNullElse(command.group(2), "").strip();
        try {
            return handler.reply(chatId, arguments);
        } catch (RuntimeException e) {
            RuntimeException safe = SafeLog.withoutMessage(e);
            LOG.error("Command /{} failed", name, safe);
            return FAILURE;
        }
    }
}
