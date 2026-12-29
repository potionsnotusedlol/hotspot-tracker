package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

public interface TelegramLinkCodeRepository extends JpaRepository<TelegramLinkCode, UUID> {

    @Query("select c.userId from TelegramLinkCode c where c.codeHash = :hash")
    Optional<UUID> findUserIdByHash(@Param("hash") String hash);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select c from TelegramLinkCode c where c.codeHash = :codeHash")
    Optional<TelegramLinkCode> findByCodeHashForUpdate(@Param("codeHash") String codeHash);

    @Query("select c.createdAt from TelegramLinkCode c where c.userId = :userId and c.createdAt > :cutoff"
            + " order by c.createdAt")
    List<Instant> recentIssueTimes(@Param("userId") UUID userId, @Param("cutoff") Instant cutoff);

    @Modifying
    @Query("update TelegramLinkCode c set c.usedAt = :now"
            + " where c.userId = :userId and c.usedAt is null and c.expiresAt > :now")
    void cancelActive(@Param("userId") UUID userId, @Param("now") Instant now);

    @Modifying
    @Query("delete from TelegramLinkCode c where c.createdAt <= :cutoff and c.expiresAt <= :now")
    void deleteOld(@Param("cutoff") Instant cutoff, @Param("now") Instant now);
}
