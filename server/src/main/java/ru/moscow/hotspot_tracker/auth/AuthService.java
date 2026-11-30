package ru.moscow.hotspot_tracker.auth;

import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.LogoutRequest;
import ru.moscow.hotspot_tracker.auth.dto.RefreshRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;
import ru.moscow.hotspot_tracker.auth.dto.TokenResponse;

/**
 * Contract for registration and login (FR-AUTH-01).
 * Refresh token rotation and revocation were added in FR-AUTH-02.
 */
public interface AuthService {

    /**
     * Ensures the email is free, hashes the password with Argon2id,
     * saves the user with the USER role and returns the profile.
     * Errors: 409 email_taken, 400 validation_failed.
     */
    AuthResponse register(RegisterRequest request);

    /**
     * Validates the email and password and returns the profile and a token pair:
     * a short-lived access token and a refresh token for rotation.
     * Errors: 401 invalid_credentials, 403 user_disabled.
     */
    LoginResponse login(LoginRequest request);

    /**
     * Rotates the refresh token and issues a new access token.
     * Errors: 401 invalid_refresh_token, 401 refresh_token_reused.
     */
    TokenResponse refresh(RefreshRequest request);

    /**
     * Revokes the refresh token family of the presented token.
     */
    void logout(LogoutRequest request);
}
