package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.UUID;

/**
 * Ротация и отзыв refresh-токенов (FR-AUTH-02).
 */
public interface RefreshTokenService {

    /**
     * Создаёт новую цепочку и первый refresh-токен пользователя.
     */
    String issue(UUID userId);

    /**
     * Проверяет предъявленный токен, помечает его использованным
     * и возвращает новый токен той же цепочки.
     *
     * <p>Повторное использование уже потраченного токена отзывает
     * всю цепочку и даёт ошибку {@code refresh_token_reused}.
     */
    RotatedToken rotate(String rawRefreshToken);

    /**
     * Отзывает всю цепочку предъявленного токена.
     */
    void revokeFamily(String rawRefreshToken);

    /**
     * Отзывает все цепочки пользователя.
     */
    void revokeAllForUser(UUID userId);

    /**
     * Удаляет истёкшие токены.
     */
    void deleteExpired(Instant now);

    /**
     * Результат ротации: новое значение refresh-токена и его владелец.
     */
    record RotatedToken(String rawToken, UUID userId, Instant expiresAt) {
    }
}
