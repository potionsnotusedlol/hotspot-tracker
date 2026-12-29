package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.CacheControl;
import org.springframework.http.ResponseEntity;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.security.core.annotation.AuthenticationPrincipal;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.PasswordConfirmation;
import ru.moscow.hotspot_tracker.auth.dto.TelegramLinkCodeResponse;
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

    @PostMapping("/link-code")
    @PreAuthorize("isAuthenticated()")
    public ResponseEntity<TelegramLinkCodeResponse> issue(
            @AuthenticationPrincipal AuthenticatedUser user, @RequestBody PasswordConfirmation body) {
        requireUser(user);
        return ResponseEntity.ok().cacheControl(CacheControl.noStore()).body(links.issue(user.id(), body.password()));
    }

    @PostMapping("/unlink")
    @PreAuthorize("isAuthenticated()")
    public ResponseEntity<Void> unlink(
            @AuthenticationPrincipal AuthenticatedUser user, @RequestBody PasswordConfirmation body) {
        requireUser(user);
        links.unlink(user.id(), body.password());
        return ResponseEntity.noContent().build();
    }

    private static void requireUser(AuthenticatedUser user) {
        if (user == null) {
            throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Authentication is required.");
        }
    }
}
