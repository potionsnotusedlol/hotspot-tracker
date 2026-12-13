package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

import java.time.Instant;
import java.util.Optional;
import java.util.UUID;

public interface TelegramLinkCodeRepository extends JpaRepository<TelegramLinkCode, UUID> {

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select c from TelegramLinkCode c where c.codeHash = :codeHash")
    Optional<TelegramLinkCode> findByCodeHashForUpdate(@Param("codeHash") String codeHash);

    @Modifying(flushAutomatically = true)
    @Query("delete from TelegramLinkCode c where c.expiresAt < :now")
    int deleteExpired(@Param("now") Instant now);
}
