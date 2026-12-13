package ru.moscow.hotspot_tracker.auth;

import org.springframework.data.jpa.repository.JpaRepository;

import java.util.Optional;
import java.util.UUID;

public interface TelegramAccountRepository extends JpaRepository<TelegramAccount, UUID> {

    Optional<TelegramAccount> findByTelegramId(long telegramId);
}
