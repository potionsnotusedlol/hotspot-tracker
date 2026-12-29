package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;

import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneId;
import java.time.ZoneOffset;
import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.bot.ChatRateLimiter.Verdict;

class ChatRateLimiterTest {

    private final MovableClock clock = new MovableClock();
    private final ChatRateLimiter limiter = new ChatRateLimiter(20, clock);

    @Test
    void warnsOnceAndThenIgnores() {
        for (int message = 1; message <= 20; message++) {
            assertThat(limiter.register(1)).as("message %d", message).isEqualTo(Verdict.ALLOWED);
        }

        assertThat(limiter.register(1)).isEqualTo(Verdict.WARN);
        assertThat(limiter.register(1)).isEqualTo(Verdict.IGNORE);
        assertThat(limiter.register(1)).isEqualTo(Verdict.IGNORE);
    }

    @Test
    void allowsAgainAfterAMinuteAndWarnsAgain() {
        for (int message = 1; message <= 22; message++) {
            limiter.register(1);
        }
        clock.advance(Duration.ofSeconds(59));
        assertThat(limiter.register(1)).isEqualTo(Verdict.IGNORE);

        clock.advance(Duration.ofSeconds(1));
        for (int message = 1; message <= 20; message++) {
            assertThat(limiter.register(1)).as("message %d", message).isEqualTo(Verdict.ALLOWED);
        }
        assertThat(limiter.register(1)).isEqualTo(Verdict.WARN);
    }

    @Test
    void countsEachChatOnItsOwn() {
        ChatRateLimiter strict = new ChatRateLimiter(1, clock);

        assertThat(strict.register(1)).isEqualTo(Verdict.ALLOWED);
        assertThat(strict.register(1)).isEqualTo(Verdict.WARN);
        assertThat(strict.register(2)).isEqualTo(Verdict.ALLOWED);
    }

    @Test
    void forgetsChatsThatStoppedWriting() {
        limiter.register(1);
        limiter.register(2);
        clock.advance(Duration.ofMinutes(2));

        limiter.register(3);

        assertThat(limiter.trackedChats()).isOne();
    }

    private static final class MovableClock extends Clock {
        private Instant now = Instant.parse("2026-12-30T12:00:00Z");

        void advance(Duration duration) {
            now = now.plus(duration);
        }

        @Override
        public Instant instant() {
            return now;
        }

        @Override
        public ZoneId getZone() {
            return ZoneOffset.UTC;
        }

        @Override
        public Clock withZone(ZoneId zone) {
            return this;
        }
    }
}
