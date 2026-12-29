package ru.moscow.hotspot_tracker.common.error;

import java.time.Duration;
import java.time.Instant;

/** A temporary login lock with the remaining delay for the HTTP Retry-After header. */
public final class LoginLockedException extends ApiException {

    private static final long serialVersionUID = 1L;
    private final long retryAfterSeconds;

    public LoginLockedException(Instant lockedUntil, Instant now) {
        super(429, ErrorCode.LOGIN_LOCKED, "Too many login attempts. Try again later.");
        Duration remaining = Duration.between(now, lockedUntil);
        retryAfterSeconds = Math.max(1, remaining.getSeconds() + (remaining.getNano() == 0 ? 0 : 1));
    }

    public long getRetryAfterSeconds() {
        return retryAfterSeconds;
    }
}
