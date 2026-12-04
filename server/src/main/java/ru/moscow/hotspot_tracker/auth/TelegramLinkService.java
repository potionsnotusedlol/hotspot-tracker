package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.security.SecureRandom;
import java.time.Duration;
import java.time.Instant;
import java.util.UUID;

/**
 * Issues and consumes a one-time Telegram link code (FR-AUTH-05).
 */
@Service
public class TelegramLinkService {

    private static final Duration CODE_TTL = Duration.ofMinutes(10);
    private static final int CODE_LENGTH = 8;
    private static final String ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    private static final SecureRandom RANDOM = new SecureRandom();

    private final TelegramLinkCodeRepository codes;
    private final TelegramAccountRepository accounts;
    private final TokenGenerator tokens;

    public TelegramLinkService(TelegramLinkCodeRepository codes,
                               TelegramAccountRepository accounts,
                               TokenGenerator tokens) {
        this.codes = codes;
        this.accounts = accounts;
        this.tokens = tokens;
    }

    @Transactional
    public TelegramLinkCodeResponse issue(UUID userId) {
        String code = randomCode();
        TelegramLinkCode row = new TelegramLinkCode();
        row.setUserId(userId);
        row.setCodeHash(tokens.hash(code));
        row.setExpiresAt(Instant.now().plus(CODE_TTL));
        codes.save(row);
        return new TelegramLinkCodeResponse(code, CODE_TTL.toSeconds());
    }

    @Transactional
    public void link(String rawCode, Long telegramId) {
        if (rawCode == null || rawCode.isBlank() || telegramId == null) {
            throw invalid();
        }
        TelegramLinkCode code = codes.findByCodeHash(tokens.hash(rawCode.trim())).orElseThrow(TelegramLinkService::invalid);
        Instant now = Instant.now();
        if (code.getUsedAt() != null || code.getExpiresAt().isBefore(now)) {
            throw invalid();
        }
        accounts.findByTelegramId(telegramId).ifPresent(existing -> {
            if (!existing.getUserId().equals(code.getUserId())) {
                throw new ApiException(409, ErrorCode.TELEGRAM_ALREADY_LINKED,
                        "This Telegram account is already linked.");
            }
        });
        TelegramAccount account = accounts.findById(code.getUserId()).orElseGet(TelegramAccount::new);
        account.setUserId(code.getUserId());
        account.setTelegramId(telegramId);
        account.setLinkedAt(now);
        accounts.save(account);
        code.setUsedAt(now);
        codes.save(code);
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
}
