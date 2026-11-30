package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;

/**
 * HTTP implementation of registration and login (FR-AUTH-01).
 *
 * <p>The contract lives in {@link AuthController};
 * this class only adds Spring MVC annotations and service calls.
 */
@RestController
@RequestMapping("/api/v1/auth")
public class AuthControllerImpl implements AuthController {

    private final AuthService authService;

    public AuthControllerImpl(AuthService authService) {
        this.authService = authService;
    }

    /**
     * Registers a user and returns 201 with the profile.
     */
    @Override
    @PostMapping("/register")
    public ResponseEntity<AuthResponse> register(@RequestBody RegisterRequest body) {
        return ResponseEntity.status(HttpStatus.CREATED).body(authService.register(body));
    }

    /**
     * Checks the credentials and returns 200 with the profile.
     */
    @Override
    @PostMapping("/login")
    public ResponseEntity<AuthResponse> login(@RequestBody LoginRequest body) {
        return ResponseEntity.ok(authService.login(body));
    }
}
