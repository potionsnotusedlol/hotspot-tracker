package ru.moscow.hotspot_tracker.bot;

import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicReference;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Component;

/**
 * Limits the messages of one chat within a minute (FR-TG-09). The first message over the limit is answered
 * with a warning, the next ones are ignored until the minute ends. The counters live in memory.
 */
@Component
@Profile(BotProperties.PROFILE)
public class ChatRateLimiter {

    /** What to do with a message. */
    public enum Verdict {
        ALLOWED,
        WARN,
        IGNORE
    }

    static final String WARNING = "Слишком много сообщений. Подождите минуту.";

    private static final Duration WINDOW = Duration.ofMinutes(1);

    private final int limit;
    private final Clock clock;
    private final Map<Long, Window> windows = new ConcurrentHashMap<>();
    private final AtomicReference<Instant> nextCleanup = new AtomicReference<>(Instant.MIN);

    @Autowired
    public ChatRateLimiter(BotProperties properties) {
        this(properties.getRateLimit(), Clock.systemUTC());
    }

    ChatRateLimiter(int limit, Clock clock) {
        this.limit = limit;
        this.clock = clock;
    }

    /**
     * Counts a message of a chat.
     *
     * @param chatId the chat
     * @return what to do with the message
     */
    public Verdict register(long chatId) {
        Instant now = clock.instant();
        forgetEndedWindows(now);
        Window window = windows.compute(
                chatId, (id, old) -> old == null || old.endedBy(now) ? new Window(now, 1) : old.next(limit));
        if (window.count() <= limit) {
            return Verdict.ALLOWED;
        }
        return window.count() == limit + 1 ? Verdict.WARN : Verdict.IGNORE;
    }

    int trackedChats() {
        return windows.size();
    }

    // Without this the map keeps every chat that has ever written
    private void forgetEndedWindows(Instant now) {
        Instant due = nextCleanup.get();
        if (!now.isBefore(due) && nextCleanup.compareAndSet(due, now.plus(WINDOW))) {
            windows.values().removeIf(window -> window.endedBy(now));
        }
    }

    private record Window(Instant start, int count) {

        boolean endedBy(Instant now) {
            return !now.isBefore(start.plus(WINDOW));
        }

        // The count stops growing once the chat is ignored
        Window next(int limit) {
            return new Window(start, Math.min(count + 1, limit + 2));
        }
    }
}
