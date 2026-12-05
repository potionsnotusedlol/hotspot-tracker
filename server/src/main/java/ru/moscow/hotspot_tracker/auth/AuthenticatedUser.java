package ru.moscow.hotspot_tracker.auth;

import java.util.UUID;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Authenticated principal restored from an access token (FR-AUTH-02).
 */
public record AuthenticatedUser(UUID id, String email, Role role, long tokenVersion) {}
