package ru.moscow.hotspot_tracker.auth;

import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;

/**
 * Registration and login contract (FR-AUTH-01).
 */
public interface AuthService {

    /**
     * Checks that the email is free, hashes the password with Argon2id,
     * stores the user with the USER role and returns the profile.
     * Errors: 409 email_taken, 400 validation_failed.
     */
    AuthResponse register(RegisterRequest request);

    /**
     * Checks the email and password and returns the user profile.
     * Errors: 401 invalid_credentials, 403 user_disabled.
     */
    AuthResponse login(LoginRequest request);
}
