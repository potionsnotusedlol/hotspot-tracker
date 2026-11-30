package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.UUID;

/**
 * Rotation and revocation of refresh tokens (FR-AUTH-02).
 */
public interface RefreshTokenService {

    /**
     * Creates a new chain and the user's first refresh token.
     */
    String issue(UUID userId);

    /**
     * Validates the presented token, marks it as used
     * and returns a new token of the same chain.
     *
     * <p>Reusing an already spent token revokes
     * the whole chain and yields the {@code refresh_token_reused} error.
     */
    RotatedToken rotate(String rawRefreshToken);

    /**
     * Revokes the whole chain of the presented token.
     */
    void revokeFamily(String rawRefreshToken);

    /**
     * Revokes all chains of a user.
     */
    void revokeAllForUser(UUID userId);

    /**
     * Deletes expired tokens.
     */
    void deleteExpired(Instant now);

    /**
     * Rotation result: the new refresh token value and its owner.
     */
    record RotatedToken(String rawToken, UUID userId, Instant expiresAt) {
    }
}
