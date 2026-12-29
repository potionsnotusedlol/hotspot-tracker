package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.UUID;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;

/**
 * Refresh token rotation implementation (FR-AUTH-02).
 *
 * <p>Each refresh creates a new token in the same chain, while the old one
 * is marked as used. If the old token is presented again, that signals theft:
 * the whole chain is revoked.
 */
@Service
public class RefreshTokenServiceImpl implements RefreshTokenService {

    private final RefreshTokenRepository tokens;
    private final TokenGenerator generator;
    private final JwtProperties properties;
    private final AppUserRepository users;

    public RefreshTokenServiceImpl(
            RefreshTokenRepository tokens,
            TokenGenerator generator,
            JwtProperties properties,
            AppUserRepository users) {
        this.tokens = tokens;
        this.generator = generator;
        this.properties = properties;
        this.users = users;
    }

    /**
     * Issues the first token of a new chain.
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
     * Rotates the token. On reuse, revokes the chain
     * and still throws the error.
     *
     * <p>{@code noRollbackFor} is needed so that the chain revocation is persisted
     * despite the reuse exception.
     */
    @Override
    @Transactional(noRollbackFor = ApiException.class)
    public RotatedToken rotate(String rawRefreshToken) {
        String rawToken = requireToken(rawRefreshToken);
        String tokenHash = generator.hash(rawToken);

        AppUser user = tokens.findOwnerByHash(tokenHash)
                .flatMap(users::findForUpdate)
                .orElseThrow(RefreshTokenServiceImpl::invalidRefresh);
        RefreshToken current =
                tokens.findByTokenHashForUpdate(tokenHash).orElseThrow(RefreshTokenServiceImpl::invalidRefresh);
        Instant now = Instant.now();

        if (current.getRevokedAt() != null || current.getExpiresAt().isBefore(now)) {
            throw invalidRefresh();
        }
        if (current.getUsedAt() != null) {
            tokens.revokeFamily(current.getFamilyId(), now);
            throw new ApiException(
                    401,
                    ErrorCode.REFRESH_TOKEN_REUSED,
                    "Refresh token has already been used. The token family was revoked.");
        }
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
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
     * Revokes the chain. An unknown or already revoked token is not an error.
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

    /** An empty token is handled the same way as an unknown one. */
    private static String requireToken(String rawRefreshToken) {
        if (rawRefreshToken == null || rawRefreshToken.isBlank()) {
            throw invalidRefresh();
        }
        return rawRefreshToken;
    }

    /** Single response for an unknown, expired or revoked token. */
    private static ApiException invalidRefresh() {
        return new ApiException(401, ErrorCode.INVALID_REFRESH_TOKEN, "Refresh token is invalid.");
    }
}
