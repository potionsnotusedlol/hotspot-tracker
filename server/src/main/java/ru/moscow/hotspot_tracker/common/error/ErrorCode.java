package ru.moscow.hotspot_tracker.common.error;

/**
 * Error codes for the code field of a problem+json response.
 */
public enum ErrorCode {
    VALIDATION_FAILED,
    MALFORMED_BODY,
    INVALID_CREDENTIALS,
    EMAIL_TAKEN,
    USER_DISABLED,
    EMAIL_NOT_VERIFIED,
    INVALID_EMAIL_TOKEN,
    UNAUTHORIZED,
    FORBIDDEN,
    NOT_FOUND,
    INVALID_TOKEN,
    TOKEN_EXPIRED,
    INVALID_REFRESH_TOKEN,
    REFRESH_TOKEN_REUSED,
    INVALID_LINK_CODE,
    TELEGRAM_ALREADY_LINKED,
    LOGIN_LOCKED,
    WRONG_PASSWORD,
    RATE_LIMIT,
    INTERNAL_ERROR
}
