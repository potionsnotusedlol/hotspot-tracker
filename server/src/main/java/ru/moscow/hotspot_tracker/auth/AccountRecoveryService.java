package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;

import java.time.Duration;
import java.time.Instant;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;

/**
 * Email confirmation and password reset (FR-AUTH-07).
 */
@Service
public class AccountRecoveryService {

    private static final Duration VERIFY_TTL = Duration.ofHours(24);
    private static final Duration RESET_TTL = Duration.ofHours(1);
    private static final int RESETS_PER_HOUR = 3;

    private final EmailTokenRepository tokens;
    private final AppUserRepository users;
    private final TokenGenerator generator;
    private final PasswordHasher passwordHasher;
    private final EmailSender mail;
    private final RefreshTokenService refreshTokens;

    public AccountRecoveryService(EmailTokenRepository tokens,
                                  AppUserRepository users,
                                  TokenGenerator generator,
                                  PasswordHasher passwordHasher,
                                  EmailSender mail,
                                  RefreshTokenService refreshTokens) {
        this.tokens = tokens;
        this.users = users;
        this.generator = generator;
        this.passwordHasher = passwordHasher;
        this.mail = mail;
        this.refreshTokens = refreshTokens;
    }

    @Transactional
    public void sendVerification(AppUser user) {
        String token = issue(user.getId(), EmailToken.Purpose.VERIFY, VERIFY_TTL);
        mail.send(user.getEmail(), "confirm-email", token);
    }

    @Transactional
    public void confirmEmail(String rawToken) {
        EmailToken token = consume(rawToken, EmailToken.Purpose.VERIFY);
        AppUser user = users.findById(token.getUserId())
                .orElseThrow(AccountRecoveryService::invalid);
        user.setEmailVerified(true);
        users.save(user);
    }

    /**
     * Always completes. An unknown address is not an error, so the caller cannot discover accounts.
     */
    @Transactional
    public void forgotPassword(String rawEmail) {
        if (rawEmail == null || rawEmail.isBlank()) {
            return;
        }
        users.findByEmailNormalized(rawEmail.trim().toLowerCase(Locale.ROOT)).ifPresent(user -> {
            if (!user.isEnabled()) {
                return;
            }
            long recent = tokens.countIssuedSince(
                    user.getId(), EmailToken.Purpose.RESET, Instant.now().minus(Duration.ofHours(1)));
            if (recent >= RESETS_PER_HOUR) {
                return;
            }
            String token = issue(user.getId(), EmailToken.Purpose.RESET, RESET_TTL);
            mail.send(user.getEmail(), "reset-password", token);
        });
    }

    @Transactional
    public void resetPassword(String rawToken, String password) {
        PasswordRules.require(password);
        EmailToken token = consume(rawToken, EmailToken.Purpose.RESET);
        AppUser user = users.findById(token.getUserId())
                .orElseThrow(AccountRecoveryService::invalid);
        user.setPasswordHash(passwordHasher.hash(password));
        user.setTokenVersion(user.getTokenVersion() + 1);
        users.save(user);
        refreshTokens.revokeAllForUser(user.getId());
    }

    private String issue(UUID userId, EmailToken.Purpose purpose, Duration ttl) {
        Instant now = Instant.now();
        tokens.invalidateUnused(userId, purpose, now);
        String raw = generator.generate();
        EmailToken token = new EmailToken();
        token.setUserId(userId);
        token.setPurpose(purpose);
        token.setTokenHash(generator.hash(raw));
        token.setExpiresAt(now.plus(ttl));
        token.setIssuedAt(now);
        tokens.save(token);
        return raw;
    }

    private EmailToken consume(String rawToken, EmailToken.Purpose purpose) {
        if (rawToken == null || rawToken.isBlank()) {
            throw invalid();
        }
        EmailToken token = tokens.findByTokenHashForUpdate(generator.hash(rawToken))
                .filter(row -> row.getPurpose() == purpose)
                .orElseThrow(AccountRecoveryService::invalid);
        if (token.getUsedAt() != null || token.getExpiresAt().isBefore(Instant.now())) {
            throw invalid();
        }
        token.setUsedAt(Instant.now());
        return tokens.save(token);
    }

    private static ApiException invalid() {
        return new ApiException(401, ErrorCode.INVALID_EMAIL_TOKEN, "Email token is invalid.");
    }
}
