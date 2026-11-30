package ru.moscow.hotspot_tracker.auth;

import org.springframework.security.crypto.argon2.Argon2PasswordEncoder;
import org.springframework.stereotype.Component;

/**
 * Password hashing with Argon2id (FR-AUTH-01).
 *
 * <p>Parameters follow the OWASP recommendation: 19 MiB of memory,
 * 2 iterations, 1 lane, a 16-byte salt and a 32-byte hash.
 * The encoded string has the standard form {@code $argon2id$v=19$m=19456,t=2,p=1$...}
 * and fits the 255-character {@code app_user.password_hash} column.
 */
@Component
public class Argon2PasswordHasher implements PasswordHasher {

    private static final int SALT_LENGTH = 16;
    private static final int HASH_LENGTH = 32;
    private static final int PARALLELISM = 1;
    private static final int MEMORY_KIB = 19 * 1024;
    private static final int ITERATIONS = 2;

    private final Argon2PasswordEncoder encoder =
            new Argon2PasswordEncoder(SALT_LENGTH, HASH_LENGTH, PARALLELISM, MEMORY_KIB, ITERATIONS);

    /**
     * Returns a new Argon2id hash with a random salt.
     */
    @Override
    public String hash(String rawPassword) {
        return encoder.encode(rawPassword);
    }

    /**
     * Compares a password with a hash in constant time.
     * A damaged or foreign hash format is a mismatch, not a server error.
     */
    @Override
    public boolean matches(String rawPassword, String passwordHash) {
        if (rawPassword == null || passwordHash == null) {
            return false;
        }
        try {
            return encoder.matches(rawPassword, passwordHash);
        } catch (IllegalArgumentException ex) {
            return false;
        }
    }
}
