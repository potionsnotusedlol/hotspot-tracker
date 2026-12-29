package ru.moscow.hotspot_tracker.auth;

import java.util.UUID;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;

/** Telegram account linking. Confirmation is called only by the in-process bot, never over HTTP. */
public interface TelegramLinkService {

    TelegramLinkCodeResponse issue(UUID userId, String password);

    void confirm(String code, Long telegramId);

    void unlink(UUID userId, String password);

    /** Removes the link and pending codes in the verified password-reset transaction. */
    void revokeForPasswordReset(UUID userId);
}
