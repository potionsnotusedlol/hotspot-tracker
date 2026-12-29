package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.Optional;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.LoginLockedException;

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
        throttles.findActiveLockUntil(emailNormalized, Instant.now()).ifPresent(lockedUntil -> {
            throw new LoginLockedException(lockedUntil, Instant.now());
        });
    }

    @Override
    @Transactional
    public Optional<Instant> onFailure(String emailNormalized) {
        throttles.ensureLockedRow(emailNormalized);
        LoginThrottle row = throttles
                .findForUpdate(emailNormalized)
                .orElseThrow(() -> new IllegalStateException("login throttle row was not created"));
        Instant now = Instant.now();
        if (row.getLockedUntil() != null && !row.getLockedUntil().isAfter(now)) {
            row.setFailedCount(0);
            row.setLockedUntil(null);
        }
        if (isLocked(row, now)) {
            return Optional.of(row.getLockedUntil());
        }
        row.setUpdatedAt(now);
        int failed = row.getFailedCount() + 1;
        if (failed >= properties.getMaxAttempts()) {
            row.setFailedCount(0);
            Instant lockedUntil = now.plus(properties.getLockDuration());
            row.setLockedUntil(lockedUntil);
            return Optional.of(lockedUntil);
        }
        row.setFailedCount(failed);
        return Optional.empty();
    }

    @Override
    @Transactional
    public void onSuccess(String emailNormalized) {
        throttles.findForUpdate(emailNormalized).ifPresent(row -> {
            Instant now = Instant.now();
            if (isLocked(row, now)) {
                throw new LoginLockedException(row.getLockedUntil(), now);
            }
            throttles.delete(row);
        });
    }

    @Override
    @Transactional(propagation = Propagation.MANDATORY)
    public void clearAfterPasswordReset(String emailNormalized) {
        throttles.clearByEmail(emailNormalized);
    }

    private static boolean isLocked(LoginThrottle row, Instant now) {
        return row.getLockedUntil() != null && row.getLockedUntil().isAfter(now);
    }
}
