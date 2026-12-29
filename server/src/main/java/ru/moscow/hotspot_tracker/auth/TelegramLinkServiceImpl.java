package ru.moscow.hotspot_tracker.auth;

import java.security.SecureRandom;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.UUID;
import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.transaction.support.TransactionTemplate;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.common.error.LoginLockedException;
import ru.moscow.hotspot_tracker.common.error.RetryAfterException;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;

/**
 * Issues and consumes one-time Telegram link codes (FR-AUTH-05).
 * Issue, confirm and unlink serialize on the same account row.
 */
@Service
public class TelegramLinkServiceImpl implements TelegramLinkService {

    static final Duration ISSUE_WINDOW = Duration.ofHours(1);
    private static final Duration CODE_TTL = Duration.ofMinutes(10);
    private static final int ISSUE_LIMIT = 5;
    private static final int CODE_LENGTH = 8;
    private static final String ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    private static final SecureRandom RANDOM = new SecureRandom();

    private final TelegramLinkCodeRepository codes;
    private final TelegramAccountRepository accounts;
    private final TokenGenerator tokens;
    private final AppUserRepository users;
    private final PasswordHasher passwordHasher;
    private final LoginThrottleService throttle;
    private final TransactionTemplate transactions;

    public TelegramLinkServiceImpl(
            TelegramLinkCodeRepository codes,
            TelegramAccountRepository accounts,
            TokenGenerator tokens,
            AppUserRepository users,
            PasswordHasher passwordHasher,
            LoginThrottleService throttle,
            TransactionTemplate transactions) {
        this.codes = codes;
        this.accounts = accounts;
        this.tokens = tokens;
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.throttle = throttle;
        this.transactions = transactions;
    }

    @Override
    @Transactional(propagation = Propagation.NEVER)
    public TelegramLinkCodeResponse issue(UUID userId, String password) {
        long version = confirmPassword(userId, password);
        return Objects.requireNonNull(transactions.execute(status -> issueCode(userId, version)));
    }

    private TelegramLinkCodeResponse issueCode(UUID userId, long checkedVersion) {
        requireCurrentPassword(userId, checkedVersion);
        Instant now = Instant.now();
        List<Instant> issued = codes.recentIssueTimes(userId, now.minus(ISSUE_WINDOW));
        if (issued.size() >= ISSUE_LIMIT) {
            throw new RetryAfterException(
                    ErrorCode.RATE_LIMIT,
                    "Retry the request later.",
                    issued.getFirst().plus(ISSUE_WINDOW),
                    now);
        }
        codes.cancelActive(userId, now);
        String code = randomCode();
        TelegramLinkCode row = new TelegramLinkCode();
        row.setUserId(userId);
        row.setCodeHash(tokens.hash(code));
        row.setCreatedAt(now);
        row.setExpiresAt(now.plus(CODE_TTL));
        codes.save(row);
        return new TelegramLinkCodeResponse(code, CODE_TTL.toSeconds());
    }

    @Override
    @Transactional
    public void confirm(String rawCode, Long telegramId) {
        if (rawCode == null || rawCode.isBlank() || telegramId == null) {
            throw invalid();
        }
        String hash = tokens.hash(rawCode.trim());
        UUID userId = codes.findUserIdByHash(hash)
                .flatMap(users::findForUpdate)
                .filter(AppUser::isEnabled)
                .orElseThrow(TelegramLinkServiceImpl::invalid)
                .getId();
        TelegramLinkCode code = codes.findByCodeHashForUpdate(hash).orElseThrow(TelegramLinkServiceImpl::invalid);
        Instant now = Instant.now();
        if (code.getUsedAt() != null || !code.getExpiresAt().isAfter(now)) {
            throw invalid();
        }
        accounts.findByTelegramId(telegramId).ifPresent(existing -> {
            if (!existing.getUserId().equals(code.getUserId())) {
                throw alreadyLinked(null);
            }
        });
        TelegramAccount account = accounts.findById(userId).orElseGet(TelegramAccount::new);
        account.setUserId(userId);
        account.setTelegramId(telegramId);
        account.setLinkedAt(now);
        try {
            accounts.saveAndFlush(account);
        } catch (DataIntegrityViolationException ex) {
            throw alreadyLinked(ex);
        }
        code.setUsedAt(now);
        codes.save(code);
    }

    @Override
    @Transactional(propagation = Propagation.NEVER)
    public void unlink(UUID userId, String password) {
        long version = confirmPassword(userId, password);
        transactions.executeWithoutResult(status -> {
            requireCurrentPassword(userId, version);
            removeLink(userId);
        });
    }

    @Override
    @Transactional(propagation = Propagation.MANDATORY)
    public void revokeForPasswordReset(UUID userId) {
        removeLink(userId);
    }

    private void removeLink(UUID userId) {
        accounts.deleteById(userId);
        codes.cancelActive(userId, Instant.now());
    }

    private void requireCurrentPassword(UUID userId, long checkedVersion) {
        if (users.findForUpdate(userId)
                .filter(user -> user.isEnabled() && user.getTokenVersion() == checkedVersion)
                .isEmpty()) {
            throw unauthorized();
        }
    }

    private long confirmPassword(UUID userId, String password) {
        if (password == null || password.isEmpty() || password.length() > 128) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED, "Password must be 1 to 128 characters.");
        }
        AppUser user =
                users.findById(userId).filter(AppUser::isEnabled).orElseThrow(TelegramLinkServiceImpl::unauthorized);
        String email = user.getEmailNormalized();
        throttle.checkAllowed(email);
        if (!passwordHasher.matches(password, user.getPasswordHash())) {
            throttle.onFailure(email).ifPresent(lockedUntil -> {
                throw new LoginLockedException(lockedUntil, Instant.now());
            });
            throw new ApiException(403, ErrorCode.WRONG_PASSWORD, "The current password is incorrect.");
        }
        throttle.onSuccess(email);
        return user.getTokenVersion();
    }

    private static ApiException unauthorized() {
        return new ApiException(401, ErrorCode.UNAUTHORIZED, "Authentication is required.");
    }

    private static String randomCode() {
        StringBuilder code = new StringBuilder(CODE_LENGTH);
        for (int i = 0; i < CODE_LENGTH; i++) {
            code.append(ALPHABET.charAt(RANDOM.nextInt(ALPHABET.length())));
        }
        return code.toString();
    }

    private static ApiException invalid() {
        return new ApiException(401, ErrorCode.INVALID_LINK_CODE, "Telegram link code is invalid.");
    }

    private static ApiException alreadyLinked(Throwable cause) {
        // The database conflict may contain the Telegram ID; do not log or return the cause.
        return new ApiException(
                409, ErrorCode.TELEGRAM_ALREADY_LINKED, "This Telegram account is already linked.", Map.of(), cause);
    }
}
