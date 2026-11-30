package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.time.Instant;
import java.util.UUID;

/**
 * Реализация ротации refresh-токенов (FR-AUTH-02).
 *
 * <p>Каждый refresh создаёт новый токен в той же цепочке, а старый
 * помечается использованным. Если старый токен предъявят повторно,
 * это признак кражи: вся цепочка отзывается.
 */
@Service
public class RefreshTokenServiceImpl implements RefreshTokenService {

    private final RefreshTokenRepository tokens;
    private final TokenGenerator generator;
    private final JwtProperties properties;

    public RefreshTokenServiceImpl(RefreshTokenRepository tokens,
                                   TokenGenerator generator,
                                   JwtProperties properties) {
        this.tokens = tokens;
        this.generator = generator;
        this.properties = properties;
    }

    /**
     * Выпускает первый токен новой цепочки.
     */
    @Override
    @Transactional
    public String issue(UUID userId) {
        Instant now = Instant.now();
        String rawToken = generator.generate();

        RefreshToken token = new RefreshToken();
        token.setUserId(userId);
        token.setFamilyId(UUID.randomUUID());
        token.setTokenHash(generator.hash(rawToken));
        token.setIssuedAt(now);
        token.setExpiresAt(now.plus(properties.getRefreshTtl()));
        tokens.save(token);

        return rawToken;
    }

    /**
     * Ротирует токен. При повторном использовании отзывает цепочку
     * и всё равно выбрасывает ошибку.
     *
     * <p>{@code noRollbackFor} нужен, чтобы отзыв цепочки сохранился,
     * несмотря на исключение о повторном использовании.
     */
    @Override
    @Transactional(noRollbackFor = ApiException.class)
    public RotatedToken rotate(String rawRefreshToken) {
        String rawToken = requireToken(rawRefreshToken);
        String tokenHash = generator.hash(rawToken);

        RefreshToken current = tokens.findByTokenHashForUpdate(tokenHash)
                .orElseThrow(RefreshTokenServiceImpl::invalidRefresh);
        Instant now = Instant.now();

        if (current.getRevokedAt() != null || current.getExpiresAt().isBefore(now)) {
            throw invalidRefresh();
        }
        if (current.getUsedAt() != null) {
            tokens.revokeFamily(current.getFamilyId(), now);
            throw new ApiException(401, ErrorCode.REFRESH_TOKEN_REUSED,
                    "Refresh token has already been used. The token family was revoked.");
        }

        current.setUsedAt(now);

        String newRawToken = generator.generate();
        RefreshToken next = new RefreshToken();
        next.setUserId(current.getUserId());
        next.setFamilyId(current.getFamilyId());
        next.setTokenHash(generator.hash(newRawToken));
        next.setIssuedAt(now);
        next.setExpiresAt(now.plus(properties.getRefreshTtl()));
        tokens.saveAndFlush(next);

        current.setReplacedBy(next.getId());
        tokens.save(current);

        return new RotatedToken(newRawToken, current.getUserId(), next.getExpiresAt());
    }

    /**
     * Отзывает цепочку. Неизвестный или уже отозванный токен не считается ошибкой.
     */
    @Override
    @Transactional
    public void revokeFamily(String rawRefreshToken) {
        if (rawRefreshToken == null || rawRefreshToken.isBlank()) {
            return;
        }
        tokens.findByTokenHash(generator.hash(rawRefreshToken))
                .ifPresent(token -> tokens.revokeFamily(token.getFamilyId(), Instant.now()));
    }

    @Override
    @Transactional
    public void revokeAllForUser(UUID userId) {
        tokens.revokeAllByUser(userId, Instant.now());
    }

    @Override
    @Transactional
    public void deleteExpired(Instant now) {
        tokens.deleteExpired(now);
    }

    /** Пустой токен обрабатывается так же, как неизвестный. */
    private static String requireToken(String rawRefreshToken) {
        if (rawRefreshToken == null || rawRefreshToken.isBlank()) {
            throw invalidRefresh();
        }
        return rawRefreshToken;
    }

    /** Единый ответ на неизвестный, истёкший или отозванный токен. */
    private static ApiException invalidRefresh() {
        return new ApiException(401, ErrorCode.INVALID_REFRESH_TOKEN, "Refresh token is invalid.");
    }
}
