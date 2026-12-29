package ru.moscow.hotspot_tracker.bot;

import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.Function;
import java.util.stream.Collectors;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;

/**
 * Chooses the command for a message and returns its answer. It does not touch the network.
 *
 * <p>Logs never hold the text of a message, so also not the message of an exception, which may quote it.
 */
@Component
@Profile(BotProperties.PROFILE)
public class UpdateRouter {

    static final String HINT = "Не понимаю такое сообщение. Список команд: /help";
    static final String FAILURE = "Что-то пошло не так. Попробуйте ещё раз позже.";

    private static final Logger LOG = LoggerFactory.getLogger(UpdateRouter.class);

    private final Map<String, CommandHandler> handlers;

    public UpdateRouter(List<CommandHandler> handlers) {
        // Two commands of one name stop the application
        this.handlers = handlers.stream().collect(Collectors.toMap(CommandHandler::command, Function.identity()));
    }

    /**
     * Answers a message of a private chat.
     *
     * @param chatId the chat
     * @param text the text of the message, {@code null} for a photo, a sticker and the like
     * @return the answer in the HTML mode of Telegram
     */
    // Whatever a command throws, the chat gets an answer without details
    @SuppressWarnings("PMD.AvoidCatchingGenericException")
    public String reply(long chatId, String text) {
        String message = text == null ? "" : text.strip();
        if (!message.startsWith("/")) {
            return HINT;
        }
        String[] parts = message.substring(1).split("\\s+", 2);
        // "/help@name_of_the_bot" is "/help"
        String name = parts[0].split("@", 2)[0].toLowerCase(Locale.ROOT);
        CommandHandler handler = handlers.get(name);
        if (handler == null) {
            return HINT;
        }
        try {
            return handler.reply(chatId, parts.length > 1 ? parts[1].strip() : "");
        } catch (RuntimeException e) {
            RuntimeException withoutMessage =
                    new IllegalStateException(e.getClass().getName());
            withoutMessage.setStackTrace(e.getStackTrace());
            LOG.error("Command /{} failed", name, withoutMessage);
            return FAILURE;
        }
    }
}
