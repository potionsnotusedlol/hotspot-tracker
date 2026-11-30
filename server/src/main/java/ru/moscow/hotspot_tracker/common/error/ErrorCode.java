package ru.moscow.hotspot_tracker.common.error;

/**
 * Error codes for the code field of a problem+json response (FR-AUTH-01).
 */
public enum ErrorCode {
    VALIDATION_FAILED,
    MALFORMED_BODY,
    INVALID_CREDENTIALS,
    EMAIL_TAKEN,
    USER_DISABLED,
    UNAUTHORIZED,
    INTERNAL_ERROR
}
