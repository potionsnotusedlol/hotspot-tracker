package ru.moscow.hotspot_tracker.common.error;

/** Too many requests from one client, with the delay for the Retry-After header. */
public final class RateLimitException extends RetryAfterException {

    private static final long serialVersionUID = 1L;

    public RateLimitException(long retryAfterSeconds) {
        super(ErrorCode.RATE_LIMIT, "Retry the request later.", retryAfterSeconds);
    }
}
