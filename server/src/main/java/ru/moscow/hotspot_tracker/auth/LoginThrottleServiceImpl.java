package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.time.Instant;

/**
 * Stores only the normalized email and a counter (FR-AUTH-06).
 *
 * <p>Failure and success run in their own transaction. Login always ends by throwing
 * when the password is wrong, and that rollback must not erase the counter.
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
        throttles.findById(emailNormalized).ifPresent(row -> {
            if (isLocked(row, Instant.now())) {
                throw locked();
            }
        });
    }

    @Override
    @Transactional(propagation = Propagation.REQUIRES_NEW)
    public boolean onFailure(String emailNormalized) {
        Instant now = Instant.now();
        throttles.insertIfAbsent(emailNormalized);
        LoginThrottle row = throttles.findForUpdate(emailNormalized)
                .orElseThrow(() -> new IllegalStateException("login throttle row was not created"));
        if (row.getLockedUntil() != null && !row.getLockedUntil().isAfter(now)) {
            row.setFailedCount(0);
            row.setLockedUntil(null);
        }
        if (isLocked(row, now)) {
            return true;
        }
        int failed = row.getFailedCount() + 1;
        if (failed >= properties.getMaxAttempts()) {
            row.setFailedCount(0);
            row.setLockedUntil(now.plus(properties.getLockDuration()));
            throttles.save(row);
            return true;
        }
        row.setFailedCount(failed);
        throttles.save(row);
        return false;
    }

    @Override
    @Transactional(propagation = Propagation.REQUIRES_NEW)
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
