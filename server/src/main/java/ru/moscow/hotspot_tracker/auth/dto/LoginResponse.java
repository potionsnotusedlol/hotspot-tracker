package ru.moscow.hotspot_tracker.auth.dto;

import ru.moscow.hotspot_tracker.user.Role;

import java.util.UUID;

/**
 * Response to a successful login (FR-AUTH-01, FR-AUTH-02).
 *
 * <p>The client receives the profile and a ready token pair at once, so
 * it does not need a separate request for the session. The profile fields match
 * {@link AuthResponse}, so an existing client reads
 * {@code id}, {@code email} and {@code role} without changes.
 *
 * <p>Lifetimes are given in seconds.
 */
public record LoginResponse(
        UUID id,
        String email,
        Role role,
        String accessToken,
        String refreshToken,
        String tokenType,
        long expiresIn,
        long refreshExpiresIn
) {
}
