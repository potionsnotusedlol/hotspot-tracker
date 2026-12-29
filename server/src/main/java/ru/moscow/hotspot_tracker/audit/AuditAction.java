package ru.moscow.hotspot_tracker.audit;

/**
 * Events that must be recorded (FR-AUTH-08).
 */
public enum AuditAction {
    LOGIN,
    ROLE_CHANGED,
    USER_ENABLED,
    USER_DISABLED,
    PASSWORD_RESET,
    USERS_LISTED,
    IMPORT,
    REPORT_GENERATED,
    MODEL_PARAMETERS_CHANGED
}
