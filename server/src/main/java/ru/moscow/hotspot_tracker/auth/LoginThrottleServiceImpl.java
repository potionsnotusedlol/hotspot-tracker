package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.time.Instant;

/**
 * Stores only the normalized email and a counter (FR-AUTH-06).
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
    @Transactional
    public void checkAllowed(String emailNormalized) {
        throttles.findForUpdate(emailNormalized).ifPresent(row -> {
            if (isLocked(row, Instant.now())) {
                throw locked();
            }
        });
    }

    @Override
    @Transactional
    public void onFailure(String emailNormalized) {
        Instant now = Instant.now();
        LoginThrottle row = throttles.findForUpdate(emailNormalized).orElseGet(() -> new LoginThrottle(emailNormalized));
        if (row.getLockedUntil() != null && !row.getLockedUntil().isAfter(now)) {
            row.setFailedCount(0);
            row.setLockedUntil(null);
        }
        if (isLocked(row, now)) {
            throw locked();
        }
        int failed = row.getFailedCount() + 1;
        if (failed >= properties.getMaxAttempts()) {
            row.setFailedCount(0);
            row.setLockedUntil(now.plus(properties.getLockDuration()));
            throttles.save(row);
            throw locked();
        }
        row.setFailedCount(failed);
        throttles.save(row);
    }

    @Override
    @Transactional
    public void onSuccess(String emailNormalized) {
        throttles.findForUpdate(emailNormalized).ifPresent(row -> {
            row.setFailedCount(0);
            row.setLockedUntil(null);
            throttles.save(row);
        });
    }

    private static boolean isLocked(LoginThrottle row, Instant now) {
        return row.getLockedUntil() != null && row.getLockedUntil().isAfter(now);
    }

    private static ApiException locked() {
        return new ApiException(429, ErrorCode.LOGIN_LOCKED, "Too many login attempts. Try again later.");
    }
}
