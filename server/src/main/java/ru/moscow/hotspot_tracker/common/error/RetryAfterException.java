package ru.moscow.hotspot_tracker.common.error;

import java.time.Duration;
import java.time.Instant;

/** A 429 with a delay expressed as a positive, rounded-up number of seconds. */
public class RetryAfterException extends ApiException {

    private static final long serialVersionUID = 1L;
    private final long retryAfterSeconds;

    public RetryAfterException(ErrorCode code, String message, Instant retryAt, Instant now) {
        super(429, code, message);
        Duration remaining = Duration.between(now, retryAt);
        retryAfterSeconds = Math.max(1, remaining.getSeconds() + (remaining.getNano() == 0 ? 0 : 1));
    }

    public long getRetryAfterSeconds() {
        return retryAfterSeconds;
    }
}
