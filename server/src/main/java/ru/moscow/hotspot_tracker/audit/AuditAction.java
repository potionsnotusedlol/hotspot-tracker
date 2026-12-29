package ru.moscow.hotspot_tracker.audit;

/**
 * Events that must be recorded (FR-AUTH-08).
 */
public enum AuditAction {
    LOGIN,
    PASSWORD_RESET,
    ROLE_CHANGED,
    IMPORT,
    REPORT_GENERATED,
    MODEL_PARAMETERS_CHANGED
}
