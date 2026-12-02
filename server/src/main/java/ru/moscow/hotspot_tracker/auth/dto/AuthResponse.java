package ru.moscow.hotspot_tracker.auth.dto;

import ru.moscow.hotspot_tracker.user.Role;

import java.util.UUID;

/**
 * Result of a successful registration or login (FR-AUTH-01).
 * Issuing access and refresh tokens was added in FR-AUTH-02.
 */
public record AuthResponse(UUID id, String email, Role role) {
}
