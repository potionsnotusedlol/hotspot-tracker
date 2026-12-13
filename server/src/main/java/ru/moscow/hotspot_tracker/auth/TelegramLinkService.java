package ru.moscow.hotspot_tracker.auth;

import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.util.StringUtils;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.time.Duration;
import java.time.Instant;
import java.util.UUID;

/**
 * Issues and consumes a one-time Telegram link code (FR-AUTH-05).
 * Only the bot, which knows which Telegram user sent the code, may call {@link #link}.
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
    private final TelegramBotProperties bot;

    public TelegramLinkService(TelegramLinkCodeRepository codes,
                               TelegramAccountRepository accounts,
                               TokenGenerator tokens,
                               TelegramBotProperties bot) {
        this.codes = codes;
        this.accounts = accounts;
        this.tokens = tokens;
        this.bot = bot;
    }

    @Transactional
    public TelegramLinkCodeResponse issue(UUID userId) {
        codes.deleteExpired(Instant.now());
        String code = randomCode();
        TelegramLinkCode row = new TelegramLinkCode();
        row.setUserId(userId);
        row.setCodeHash(tokens.hash(code));
        row.setExpiresAt(Instant.now().plus(CODE_TTL));
        codes.save(row);
        return new TelegramLinkCodeResponse(code, CODE_TTL.toSeconds());
    }

    @Transactional
    public void link(String botToken, String rawCode, Long telegramId) {
        requireBot(botToken);
        if (rawCode == null || rawCode.isBlank() || telegramId == null) {
            throw invalid();
        }
        TelegramLinkCode code = codes.findByCodeHashForUpdate(tokens.hash(rawCode.trim()))
                .orElseThrow(TelegramLinkService::invalid);
        Instant now = Instant.now();
        if (code.getUsedAt() != null || code.getExpiresAt().isBefore(now)) {
            throw invalid();
        }
        accounts.findByTelegramId(telegramId).ifPresent(existing -> {
            if (!existing.getUserId().equals(code.getUserId())) {
                throw alreadyLinked();
            }
        });
        TelegramAccount account = accounts.findById(code.getUserId()).orElseGet(TelegramAccount::new);
        account.setUserId(code.getUserId());
        account.setTelegramId(telegramId);
        account.setLinkedAt(now);
        try {
            accounts.saveAndFlush(account);
        } catch (DataIntegrityViolationException ex) {
            throw alreadyLinked();
        }
        code.setUsedAt(now);
        codes.save(code);
    }

    /** Compares digests so the check does not stop early on a different length. */
    private void requireBot(String presented) {
        String expected = bot.getBotToken();
        if (!StringUtils.hasText(expected)) {
            throw new ApiException(503, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED, "Telegram bot token is not configured.");
        }
        byte[] left = sha256(expected);
        byte[] right = sha256(presented == null ? "" : presented);
        if (!MessageDigest.isEqual(left, right)) {
            throw new ApiException(401, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED, "Telegram bot token is invalid.");
        }
    }

    private static byte[] sha256(String value) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));
        } catch (java.security.NoSuchAlgorithmException ex) {
            throw new IllegalStateException("SHA-256 is not available", ex);
        }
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

    private static ApiException alreadyLinked() {
        return new ApiException(409, ErrorCode.TELEGRAM_ALREADY_LINKED, "This Telegram account is already linked.");
    }
}
