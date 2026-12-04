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
     * Counts a failed attempt. The attempt that crosses the threshold locks the address.
     */
    void onFailure(String emailNormalized);

    /**
     * Clears the counter after a successful login.
     */
    void onSuccess(String emailNormalized);
}
