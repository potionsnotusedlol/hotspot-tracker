package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;

/**
 * HTTP contract for registration and login (FR-AUTH-01).
 * 
 */
@RequestMapping("/api/v1/auth")
public interface AuthController {

    /**
     * Registers a user and returns 201 with the profile.
     */
    @PostMapping("/register")
    ResponseEntity<AuthResponse> register(@RequestBody RegisterRequest body);

    /**
     * Checks the credentials and returns 200 with the profile.
     */
    @PostMapping("/login")
    ResponseEntity<AuthResponse> login(@RequestBody LoginRequest body);
}
