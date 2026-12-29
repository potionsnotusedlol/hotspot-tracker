package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.time.Instant;

/**
 * Stores only the normalized email and a counter (FR-AUTH-06).
 *
 * <p>Login does not hold a transaction. The counter commits before an HTTP error is raised,
 * without requiring a second database connection from the same request.
 */
@Service
public class LoginThrottleServiceImpl implements LoginThrottleService {

    private final LoginThrottleRepository throttles;
    private final LoginLockProperties properties;

    public LoginThrottleServiceImpl(LoginThrottleRepository throttles, LoginLockProperties properties) {
        this.throttles = throttles;
        this.properties = properties;
    }

    @Override
    @Transactional(readOnly = true)
    public void checkAllowed(String emailNormalized) {
        if (throttles.existsByEmailNormalizedAndLockedUntilAfter(emailNormalized, Instant.now())) {
            throw locked();
        }
    }

    @Override
    @Transactional
    public boolean onFailure(String emailNormalized) {
        throttles.ensureLockedRow(emailNormalized);
        LoginThrottle row = throttles.findForUpdate(emailNormalized)
                .orElseThrow(() -> new IllegalStateException("login throttle row was not created"));
        Instant now = Instant.now();
        if (row.getLockedUntil() != null && !row.getLockedUntil().isAfter(now)) {
            row.setFailedCount(0);
            row.setLockedUntil(null);
        }
        if (isLocked(row, now)) {
            return true;
        }
        row.setUpdatedAt(now);
        int failed = row.getFailedCount() + 1;
        if (failed >= properties.getMaxAttempts()) {
            row.setFailedCount(0);
            row.setLockedUntil(now.plus(properties.getLockDuration()));
            return true;
        }
        row.setFailedCount(failed);
        return false;
    }

    @Override
    @Transactional
    public void onSuccess(String emailNormalized) {
        throttles.findForUpdate(emailNormalized).ifPresent(row -> {
            if (isLocked(row, Instant.now())) {
                throw locked();
            }
            throttles.delete(row);
        });
    }

    private static boolean isLocked(LoginThrottle row, Instant now) {
        return row.getLockedUntil() != null && row.getLockedUntil().isAfter(now);
    }

    private static ApiException locked() {
        return new ApiException(429, ErrorCode.LOGIN_LOCKED, "Too many login attempts. Try again later.");
    }
}
