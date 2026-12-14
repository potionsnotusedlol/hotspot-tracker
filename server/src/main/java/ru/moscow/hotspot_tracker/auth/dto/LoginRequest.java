package ru.moscow.hotspot_tracker.auth.dto;

/**
 * Login request body (FR-AUTH-01).
 */
public record LoginRequest(String email, String password) {
}
