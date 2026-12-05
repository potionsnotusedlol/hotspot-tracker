package ru.moscow.hotspot_tracker.auth;

import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.util.Map;

/**
 * Shared password length check (FR-AUTH-01, FR-AUTH-07).
 */
public final class PasswordRules {

    public static final int MIN_LENGTH = 12;
    public static final int MAX_LENGTH = 128;

    private PasswordRules() {
    }

    public static String require(String password) {
        if (password == null || password.length() < MIN_LENGTH || password.length() > MAX_LENGTH) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Password is invalid.",
                    Map.of("password", "must be between 12 and 128 characters"));
        }
        return password;
    }
}
