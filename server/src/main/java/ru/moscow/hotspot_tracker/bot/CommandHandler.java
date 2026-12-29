package ru.moscow.hotspot_tracker.bot;

/** One command of the bot. Every bean of this type is reachable and listed by {@code /help}. */
public interface CommandHandler {

    /**
     * The name of the command.
     *
     * @return the name in lower case, without the slash
     */
    String command();

    /**
     * The line of the command in {@code /help}.
     *
     * @return plain text, {@code /help} escapes it
     */
    String description();

    /**
     * Answers the command.
     *
     * @param chatId the private chat that sent it
     * @param arguments the text after the command, empty if there is none
     * @return the answer in the HTML mode of Telegram; text of the user and of the data is escaped with
     *     {@link Html#escape}
     */
    String reply(long chatId, String arguments);
}
