package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import java.time.Instant;
import java.util.Optional;
import java.util.UUID;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

/**
 * Access to the refresh_token table (FR-AUTH-02).
 *
 * <p>The {@link #findByTokenHashForUpdate(String)} method locks the row
 * for the duration of the transaction: two concurrent refreshes with the
 * same token cannot both complete rotation.
 */
public interface RefreshTokenRepository extends JpaRepository<RefreshToken, UUID> {

    /**
     * Reads a token by hash and locks the row until the transaction ends.
     */
    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select t from RefreshToken t where t.tokenHash = :tokenHash")
    Optional<RefreshToken> findByTokenHashForUpdate(@Param("tokenHash") String tokenHash);

    @Query("select t.userId from RefreshToken t where t.tokenHash = :hash")
    Optional<UUID> findOwnerByHash(@Param("hash") String tokenHash);

    /**
     * Reads a token by hash without locking.
     */
    Optional<RefreshToken> findByTokenHash(String tokenHash);

    /**
     * Revokes all not-yet-revoked tokens in the chain.
     */
    @Modifying(clearAutomatically = true, flushAutomatically = true)
    @Query("update RefreshToken t set t.revokedAt = :revokedAt "
            + "where t.familyId = :familyId and t.revokedAt is null")
    int revokeFamily(@Param("familyId") UUID familyId, @Param("revokedAt") Instant revokedAt);

    /**
     * Revokes all tokens of a user.
     */
    @Modifying(clearAutomatically = true, flushAutomatically = true)
    @Query("update RefreshToken t set t.revokedAt = :revokedAt " + "where t.userId = :userId and t.revokedAt is null")
    int revokeAllByUser(@Param("userId") UUID userId, @Param("revokedAt") Instant revokedAt);

    /**
     * Deletes expired tokens.
     */
    @Modifying(clearAutomatically = true, flushAutomatically = true)
    @Query("delete from RefreshToken t where t.expiresAt < :now")
    int deleteExpired(@Param("now") Instant now);
}
