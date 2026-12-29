package ru.moscow.hotspot_tracker.common.error;

import java.time.Instant;

/** A temporary login lock with the remaining delay for the HTTP Retry-After header. */
public final class LoginLockedException extends RetryAfterException {

    private static final long serialVersionUID = 1L;

    public LoginLockedException(Instant lockedUntil, Instant now) {
        super(ErrorCode.LOGIN_LOCKED, "Too many login attempts. Try again later.", lockedUntil, now);
    }
}
