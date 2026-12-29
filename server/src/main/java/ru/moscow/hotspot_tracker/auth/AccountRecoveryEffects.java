package ru.moscow.hotspot_tracker.auth;

import java.util.Map;
import java.util.UUID;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.audit.AuditAction;
import ru.moscow.hotspot_tracker.audit.AuditService;

/** Applies the reset's side effects in the same transaction as the locked account update. */
@Service
public class AccountRecoveryEffects {

    private final LoginThrottleService throttle;
    private final TelegramLinkService telegram;
    private final RefreshTokenService refreshTokens;
    private final AuditService audit;

    public AccountRecoveryEffects(
            LoginThrottleService throttle,
            TelegramLinkService telegram,
            RefreshTokenService refreshTokens,
            AuditService audit) {
        this.throttle = throttle;
        this.telegram = telegram;
        this.refreshTokens = refreshTokens;
        this.audit = audit;
    }

    @Transactional(propagation = Propagation.MANDATORY)
    public void passwordReset(UUID userId, String normalizedEmail) {
        throttle.clearAfterPasswordReset(normalizedEmail);
        telegram.revokeForPasswordReset(userId);
        refreshTokens.revokeAllForUser(userId);
        audit.record(userId, AuditAction.PASSWORD_RESET, "USER", userId.toString(), Map.of());
    }
}
