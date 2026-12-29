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
    UNAUTHORIZED,
    FORBIDDEN,
    NOT_FOUND,
    INVALID_TOKEN,
    TOKEN_EXPIRED,
    INVALID_REFRESH_TOKEN,
    OAUTH_NOT_CONFIGURED,
    INVALID_OAUTH_STATE,
    OAUTH_ACCOUNT_LINK_REQUIRED,
    OAUTH_PROVIDER_ERROR,
    REFRESH_TOKEN_REUSED,
    LOGIN_LOCKED,
    INTERNAL_ERROR
}
