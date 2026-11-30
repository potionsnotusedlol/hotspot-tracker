package ru.moscow.hotspot_tracker.auth.dto;

/**
 * Registration request body (FR-AUTH-01).
 * email is a valid address of at most 254 characters, password is 12 to 128 characters.
 */
public record RegisterRequest(String email, String password) {
}
