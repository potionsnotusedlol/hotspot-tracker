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

public interface EmailTokenRepository extends JpaRepository<EmailToken, UUID> {

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select t from EmailToken t where t.tokenHash = :tokenHash")
    Optional<EmailToken> findByTokenHashForUpdate(@Param("tokenHash") String tokenHash);

    @Query("select t.userId from EmailToken t where t.tokenHash = :hash and t.purpose = :purpose")
    Optional<UUID> findOwnerByHashAndPurpose(
            @Param("hash") String tokenHash, @Param("purpose") EmailToken.Purpose purpose);

    @Modifying(flushAutomatically = true)
    @Query("update EmailToken t set t.usedAt = :now "
            + "where t.userId = :userId and t.purpose = :purpose and t.usedAt is null")
    int invalidateUnused(
            @Param("userId") UUID userId, @Param("purpose") EmailToken.Purpose purpose, @Param("now") Instant now);

    @Query("select count(t) from EmailToken t "
            + "where t.userId = :userId and t.purpose = :purpose and t.issuedAt > :since")
    long countIssuedSince(
            @Param("userId") UUID userId, @Param("purpose") EmailToken.Purpose purpose, @Param("since") Instant since);
}
