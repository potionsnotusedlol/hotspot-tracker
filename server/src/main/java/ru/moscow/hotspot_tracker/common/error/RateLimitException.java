package ru.moscow.hotspot_tracker.common.error;

/** Too many requests from one client, with the delay for the Retry-After header. */
public final class RateLimitException extends ApiException {

    private static final long serialVersionUID = 1L;
    private final long retryAfterSeconds;

    public RateLimitException(long retryAfterSeconds) {
        super(429, ErrorCode.RATE_LIMIT, "Retry the request later.");
        this.retryAfterSeconds = Math.max(1, retryAfterSeconds);
    }

    public long getRetryAfterSeconds() {
        return retryAfterSeconds;
    }
}
