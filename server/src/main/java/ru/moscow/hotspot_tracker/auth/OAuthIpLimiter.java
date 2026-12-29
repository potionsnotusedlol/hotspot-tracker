package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import java.util.List;
import java.util.UUID;
import org.springframework.core.io.ClassPathResource;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.data.redis.core.script.DefaultRedisScript;
import org.springframework.stereotype.Component;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.common.error.RateLimitException;

/** Shared sliding window for the two public OAuth operations. */
@Component
public class OAuthIpLimiter {

    static final String START = "start";
    static final String CALLBACK = "callback";

    private static final Duration WINDOW = Duration.ofMinutes(15);
    private static final int LIMIT = 30;
    private static final DefaultRedisScript<Long> WINDOW_SCRIPT = windowScript();

    private final StringRedisTemplate redis;
    private final TokenGenerator tokens;

    public OAuthIpLimiter(StringRedisTemplate redis, TokenGenerator tokens) {
        this.redis = redis;
        this.tokens = tokens;
    }

    public void check(String operation, String remoteAddress) {
        Long delay = redis.execute(
                WINDOW_SCRIPT,
                List.of("auth:oauth:ip:" + operation + ":" + tokens.hash(remoteAddress)),
                Long.toString(WINDOW.toMillis()),
                Integer.toString(LIMIT),
                UUID.randomUUID().toString());
        if (delay == null) {
            throw new ApiException(500, ErrorCode.INTERNAL_ERROR, "The request limit could not be checked.");
        }
        if (delay > 0) {
            throw new RateLimitException(delay);
        }
    }

    private static DefaultRedisScript<Long> windowScript() {
        var script = new DefaultRedisScript<Long>();
        script.setLocation(new ClassPathResource("redis/oauth-rate-limit.lua"));
        script.setResultType(Long.class);
        return script;
    }
}
