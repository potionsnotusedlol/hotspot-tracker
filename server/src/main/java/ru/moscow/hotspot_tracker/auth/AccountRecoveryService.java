package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import java.time.Instant;
import java.util.Locale;
import java.util.UUID;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.transaction.support.TransactionTemplate;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;

/**
 * Email confirmation and password reset (FR-AUTH-07).
 */
@Service
public class AccountRecoveryService {

    private static final Duration VERIFY_TTL = Duration.ofHours(24);
    private static final Duration RESET_TTL = Duration.ofHours(1);
    private static final int RESETS_PER_HOUR = 3;
    private static final int TOKEN_MAX_LENGTH = 128;
    private static final int EMAIL_MAX_LENGTH = 254;

    private final EmailTokenRepository tokens;
    private final AppUserRepository users;
    private final TokenGenerator generator;
    private final PasswordHasher passwordHasher;
    private final RecoveryMailQueue mail;
    private final AccountRecoveryEffects effects;
    private final TransactionTemplate transactions;

    public AccountRecoveryService(
            EmailTokenRepository tokens,
            AppUserRepository users,
            TokenGenerator generator,
            PasswordHasher passwordHasher,
            RecoveryMailQueue mail,
            AccountRecoveryEffects effects,
            TransactionTemplate transactions) {
        this.tokens = tokens;
        this.users = users;
        this.generator = generator;
        this.passwordHasher = passwordHasher;
        this.mail = mail;
        this.effects = effects;
        this.transactions = transactions;
    }

    @Transactional
    public void sendVerification(AppUser user) {
        String token = issue(user.getId(), EmailToken.Purpose.VERIFY, VERIFY_TTL);
        mail.afterCommit(user.getEmail(), RecoveryMailQueue.CONFIRM, token);
    }

    @Transactional
    public void confirmEmail(String rawToken) {
        AppUser user = consume(rawToken, EmailToken.Purpose.VERIFY);
        user.setEmailVerified(true);
        users.save(user);
    }

    /**
     * Completes for any supplied address within the length limit, without revealing whether it exists.
     */
    public void forgotPassword(String rawEmail) {
        if (rawEmail == null || rawEmail.length() > EMAIL_MAX_LENGTH) {
            throw new ApiException(
                    400, ErrorCode.VALIDATION_FAILED, "Email is required and must be at most 254 characters.");
        }
        String normalized = rawEmail.trim().toLowerCase(Locale.ROOT);
        mail.submit(() -> transactions.executeWithoutResult(status -> prepareReset(normalized)));
    }

    private void prepareReset(String normalized) {
        users.findByEmailForUpdate(normalized).ifPresent(user -> {
            if (!user.isEnabled()) {
                return;
            }
            long recent = tokens.countIssuedSince(
                    user.getId(), EmailToken.Purpose.RESET, Instant.now().minus(Duration.ofHours(1)));
            if (recent >= RESETS_PER_HOUR) {
                return;
            }
            String token = issue(user.getId(), EmailToken.Purpose.RESET, RESET_TTL);
            mail.afterCommit(user.getEmail(), RecoveryMailQueue.RESET, token);
        });
    }

    @Transactional
    public void resetPassword(String rawToken, String password) {
        PasswordRules.require(password);
        AppUser user = consume(rawToken, EmailToken.Purpose.RESET);
        user.setPasswordHash(passwordHasher.hash(password));
        user.setEmailVerified(true);
        user.setTokenVersion(user.getTokenVersion() + 1);
        users.save(user);
        effects.passwordReset(user.getId(), user.getEmailNormalized());
        mail.afterCommit(user.getEmail(), RecoveryMailQueue.PASSWORD_CHANGED, "");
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

    private AppUser consume(String rawToken, EmailToken.Purpose purpose) {
        if (rawToken == null || rawToken.length() > TOKEN_MAX_LENGTH) {
            throw new ApiException(
                    400, ErrorCode.VALIDATION_FAILED, "Token is required and must be at most 128 characters.");
        }
        if (rawToken.isBlank()) {
            throw invalid();
        }
        String hash = generator.hash(rawToken);
        AppUser user = tokens.findOwnerByHashAndPurpose(hash, purpose)
                .flatMap(users::findForUpdate)
                .filter(AppUser::isEnabled)
                .orElseThrow(AccountRecoveryService::invalid);
        EmailToken token = tokens.findByTokenHashForUpdate(hash)
                .filter(row -> row.getPurpose() == purpose)
                .orElseThrow(AccountRecoveryService::invalid);
        Instant now = Instant.now();
        if (token.getUsedAt() != null || !token.getExpiresAt().isAfter(now)) {
            throw invalid();
        }
        token.setUsedAt(now);
        return user;
    }

    private static ApiException invalid() {
        return new ApiException(400, ErrorCode.INVALID_EMAIL_TOKEN, "Email token is invalid.");
    }
}
