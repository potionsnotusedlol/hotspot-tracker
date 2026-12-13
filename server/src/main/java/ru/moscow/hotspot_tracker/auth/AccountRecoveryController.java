package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.ForgotPasswordRequest;
import ru.moscow.hotspot_tracker.auth.dto.ResetPasswordRequest;
import ru.moscow.hotspot_tracker.auth.dto.TokenRequest;

/**
 * Email confirmation and password reset (FR-AUTH-07).
 */
@RestController
@RequestMapping("/api/v1/auth")
public class AccountRecoveryController {

    private final AccountRecoveryService recovery;

    public AccountRecoveryController(AccountRecoveryService recovery) {
        this.recovery = recovery;
    }

    @PostMapping("/email/verify")
    public ResponseEntity<Void> verify(@RequestBody TokenRequest body) {
        recovery.confirmEmail(body == null ? null : body.token());
        return ResponseEntity.noContent().build();
    }

    @PostMapping("/password/forgot")
    public ResponseEntity<Void> forgot(@RequestBody ForgotPasswordRequest body) {
        recovery.forgotPassword(body == null ? null : body.email());
        return ResponseEntity.noContent().build();
    }

    @PostMapping("/password/reset")
    public ResponseEntity<Void> reset(@RequestBody ResetPasswordRequest body) {
        recovery.resetPassword(body == null ? null : body.token(), body == null ? null : body.password());
        return ResponseEntity.noContent().build();
    }
}
