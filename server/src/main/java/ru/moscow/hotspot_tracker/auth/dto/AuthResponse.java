package ru.moscow.hotspot_tracker.auth.dto;

import java.util.UUID;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Result of a successful registration or login (FR-AUTH-01).
 * Issuing access and refresh tokens was added in FR-AUTH-02.
 */
public record AuthResponse(UUID id, String email, Role role) {}
