package ru.moscow.hotspot_tracker.auth;

import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.when;

import java.time.Duration;
import java.time.Instant;
import java.util.Optional;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Lockout rules without a database (FR-AUTH-06).
 */
@ExtendWith(MockitoExtension.class)
class LoginThrottleServiceImplTest {

    @Mock
    private LoginThrottleRepository repository;

    private final LoginLockProperties properties = new LoginLockProperties();
    private LoginThrottleService service;
    private LoginThrottle row;

    @BeforeEach
    void setUp() {
        properties.setMaxAttempts(3);
        properties.setLockDuration(Duration.ofMinutes(15));
        service = new LoginThrottleServiceImpl(repository, properties);
        row = new LoginThrottle("user@example.com");
        when(repository.findForUpdate("user@example.com")).thenReturn(Optional.of(row));
        when(repository.save(any())).thenAnswer(invocation -> invocation.getArgument(0));
    }

    @Test
    void locksOnTheAttemptThatCrossesTheThreshold() {
        service.onFailure("user@example.com");
        service.onFailure("user@example.com");
        assertThatThrownBy(() -> service.onFailure("user@example.com"))
                .isInstanceOf(ApiException.class)
                .extracting(ex -> ((ApiException) ex).getCode())
                .isEqualTo(ErrorCode.LOGIN_LOCKED);
        assertThatThrownBy(() -> service.checkAllowed("user@example.com"))
                .isInstanceOf(ApiException.class)
                .extracting(ex -> ((ApiException) ex).getCode())
                .isEqualTo(ErrorCode.LOGIN_LOCKED);
    }

    @Test
    void successClearsTheCounter() {
        row.setFailedCount(2);
        service.onSuccess("user@example.com");
        service.onFailure("user@example.com");
        service.checkAllowed("user@example.com");
    }

    @Test
    void expiredLockStartsTheCounterAgain() {
        row.setFailedCount(0);
        row.setLockedUntil(Instant.now().minusSeconds(5));
        service.onFailure("user@example.com");
        service.checkAllowed("user@example.com");
    }
}
