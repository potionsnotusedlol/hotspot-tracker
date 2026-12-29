package ru.moscow.hotspot_tracker.common.error;

import java.time.Duration;
import java.time.Instant;

/** A 429 with a delay expressed as a positive, rounded-up number of seconds. */
public class RetryAfterException extends ApiException {

    private static final long serialVersionUID = 1L;
    private final long retryAfterSeconds;

    public RetryAfterException(ErrorCode code, String message, Instant retryAt, Instant now) {
        this(code, message, roundedUpSeconds(Duration.between(now, retryAt)));
    }

    public RetryAfterException(ErrorCode code, String message, long retryAfterSeconds) {
        super(429, code, message);
        this.retryAfterSeconds = Math.max(1, retryAfterSeconds);
    }

    public long getRetryAfterSeconds() {
        return retryAfterSeconds;
    }

    private static long roundedUpSeconds(Duration remaining) {
        return remaining.getSeconds() + (remaining.getNano() == 0 ? 0 : 1);
    }
}
