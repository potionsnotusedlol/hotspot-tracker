package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.Column;
import jakarta.persistence.Entity;
import jakarta.persistence.Id;
import jakarta.persistence.Table;

import java.time.Instant;
import java.util.UUID;

/**
 * Telegram account bound to one user (FR-AUTH-05).
 */
@Entity
@Table(name = "telegram_account")
public class TelegramAccount {

    @Id
    @Column(name = "user_id")
    private UUID userId;

    @Column(name = "telegram_id", nullable = false, unique = true)
    private long telegramId;

    @Column(name = "linked_at", nullable = false)
    private Instant linkedAt;

    public UUID getUserId() {
        return userId;
    }

    public void setUserId(UUID userId) {
        this.userId = userId;
    }

    public long getTelegramId() {
        return telegramId;
    }

    public void setTelegramId(long telegramId) {
        this.telegramId = telegramId;
    }

    public Instant getLinkedAt() {
        return linkedAt;
    }

    public void setLinkedAt(Instant linkedAt) {
        this.linkedAt = linkedAt;
    }
}
