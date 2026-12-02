package ru.moscow.hotspot_tracker.auth;

/**
 * Password hashing contract (FR-AUTH-01).
 * The algorithm is Argon2id; parameters are set by configuration.
 */
public interface PasswordHasher {

    /**
     * Returns the password hash for storage in app_user.password_hash.
     */
    String hash(String rawPassword);

    /**
     * Checks a password against the stored hash.
     */
    boolean matches(String rawPassword, String passwordHash);
}
