package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.ResponseEntity;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.security.core.annotation.AuthenticationPrincipal;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkRequest;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Binds a Telegram account with a one-time code (FR-AUTH-05).
 */
@RestController
@RequestMapping("/api/v1/auth/telegram")
public class TelegramLinkController {

    private final TelegramLinkService links;

    public TelegramLinkController(TelegramLinkService links) {
        this.links = links;
    }

    @PostMapping("/code")
    @PreAuthorize("isAuthenticated()")
    public TelegramLinkCodeResponse issue(@AuthenticationPrincipal AuthenticatedUser user) {
        if (user == null) {
            throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Authentication is required.");
        }
        return links.issue(user.id());
    }

    /**
     * Called by the bot. The code is the secret; an access token is not required.
     */
    @PostMapping("/link")
    public ResponseEntity<Void> link(@RequestBody TelegramLinkRequest body) {
        links.link(body == null ? null : body.code(), body == null ? null : body.telegramId());
        return ResponseEntity.noContent().build();
    }
}
