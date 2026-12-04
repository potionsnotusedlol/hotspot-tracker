package ru.moscow.hotspot_tracker.auth;

/**
 * Identity returned by an external provider (FR-AUTH-03).
 */
public record OAuthIdentity(String subject, String email, boolean emailVerified) {
}
