package ru.moscow.hotspot_tracker.auth.dto;

import ru.moscow.hotspot_tracker.user.Role;

import java.util.UUID;

/**
 * Ответ на успешный вход (FR-AUTH-01, FR-AUTH-02).
 *
 * <p>Клиент получает профиль и сразу готовую пару токенов, поэтому
 * ему не нужен отдельный запрос за сессией. Поля профиля совпадают
 * с {@link AuthResponse}, поэтому существующий клиент читает
 * {@code id}, {@code email} и {@code role} без изменений.
 *
 * <p>Время жизни указано в секундах.
 */
public record LoginResponse(
        UUID id,
        String email,
        Role role,
        String accessToken,
        String refreshToken,
        String tokenType,
        long expiresIn,
        long refreshExpiresIn
) {
}
