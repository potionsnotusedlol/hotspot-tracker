package ru.moscow.hotspot_tracker.auth;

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
     * @return true when this attempt locked the address
     */
    boolean onFailure(String emailNormalized);

    /**
     * Clears the counter after a successful login.
     */
    void onSuccess(String emailNormalized);
}
