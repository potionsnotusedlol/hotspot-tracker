package ru.moscow.hotspot_tracker.bot;

import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.springframework.beans.factory.ObjectProvider;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;

/** {@code /help}: the commands that work (FR-TG-01). */
@Component
@Profile(BotProperties.PROFILE)
public class HelpCommand implements CommandHandler {

    // Looked up on each call: a list taken in the constructor would need this command itself
    private final ObjectProvider<CommandHandler> handlers;

    public HelpCommand(ObjectProvider<CommandHandler> handlers) {
        this.handlers = handlers;
    }

    @Override
    public String command() {
        return "help";
    }

    @Override
    public String description() {
        return "список команд";
    }

    @Override
    public String reply(long chatId, String arguments) {
        // Spring does not hand a bean to itself, so /help adds its own line, the last one
        return Stream.concat(
                        handlers.orderedStream().filter(handler -> !command().equals(handler.command())),
                        Stream.of(this))
                .map(handler -> "/" + handler.command() + " — " + Html.escape(handler.description()))
                .collect(Collectors.joining("\n", "Доступные команды:\n", ""));
    }
}
