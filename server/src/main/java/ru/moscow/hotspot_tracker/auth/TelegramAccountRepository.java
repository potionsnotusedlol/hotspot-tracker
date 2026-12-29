package ru.moscow.hotspot_tracker.auth;

import java.util.Optional;
import java.util.UUID;
import org.springframework.data.jpa.repository.JpaRepository;

public interface TelegramAccountRepository extends JpaRepository<TelegramAccount, UUID> {

    Optional<TelegramAccount> findByTelegramId(long telegramId);
}
