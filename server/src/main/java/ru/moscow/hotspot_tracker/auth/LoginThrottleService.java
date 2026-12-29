package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.Optional;

/**
 * Temporary login lock after repeated failures (FR-AUTH-06).
 */
public interface LoginThrottleService {

    /**
     * Rejects the attempt when the address is still locked.
     */
    void checkAllowed(String emailNormalized);

    /**
     * Counts a failed attempt and commits it even if the login request then fails.
     *
     * @return the expiration of the active lock, if any
     */
    Optional<Instant> onFailure(String emailNormalized);

    /**
     * Clears the counter after a successful login.
     */
    void onSuccess(String emailNormalized);

    /** A verified password reset removes the counter, including any active lock. */
    void clearAfterPasswordReset(String emailNormalized);
}
