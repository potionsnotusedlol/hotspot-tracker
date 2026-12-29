package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.UUID;
import org.springframework.core.io.ClassPathResource;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.data.redis.core.script.DefaultRedisScript;
import org.springframework.stereotype.Component;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.common.error.RetryAfterException;

/** Applies a sliding request window shared by every API instance. */
@Component
public class RecoveryIpLimiter {

    static final String VERIFY_PATH = "/api/v1/auth/email/verify";
    static final String FORGOT_PATH = "/api/v1/auth/password/forgot";
    static final String RESET_PATH = "/api/v1/auth/password/reset";

    private static final String KEY_PREFIX = "auth:recovery:ip:";
    private static final Duration TOKEN_WINDOW = Duration.ofMinutes(15);
    private static final Duration FORGOT_WINDOW = Duration.ofHours(1);
    private static final DefaultRedisScript<Long> WINDOW_SCRIPT = windowScript();

    private final StringRedisTemplate redis;
    private final TokenGenerator tokens;

    public RecoveryIpLimiter(StringRedisTemplate redis, TokenGenerator tokens) {
        this.redis = redis;
        this.tokens = tokens;
    }

    public void check(String path, String remoteAddress) {
        Rule rule = switch (path) {
            case VERIFY_PATH -> new Rule("verify", 30, TOKEN_WINDOW);
            case FORGOT_PATH -> new Rule("forgot", 10, FORGOT_WINDOW);
            case RESET_PATH -> new Rule("reset", 30, TOKEN_WINDOW);
            default -> throw new IllegalArgumentException("Unsupported recovery route.");
        };
        Long delay = redis.execute(
                WINDOW_SCRIPT,
                List.of(KEY_PREFIX + rule.operation() + ":" + tokens.hash(remoteAddress)),
                Long.toString(rule.window().toMillis()),
                Integer.toString(rule.limit()),
                UUID.randomUUID().toString());
        if (delay == null) {
            throw new ApiException(500, ErrorCode.INTERNAL_ERROR, "The request limit could not be checked.");
        }
        if (delay > 0) {
            Instant now = Instant.now();
            throw new RetryAfterException(
                    ErrorCode.RATE_LIMIT, "Retry the request later.", now.plusSeconds(delay), now);
        }
    }

    private static DefaultRedisScript<Long> windowScript() {
        var script = new DefaultRedisScript<Long>();
        script.setLocation(new ClassPathResource("redis/recovery-rate-limit.lua"));
        script.setResultType(Long.class);
        return script;
    }

    private record Rule(String operation, int limit, Duration window) {}
}
