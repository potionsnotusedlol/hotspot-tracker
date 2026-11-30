package ru.moscow.hotspot_tracker.auth;

import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.LogoutRequest;
import ru.moscow.hotspot_tracker.auth.dto.RefreshRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;
import ru.moscow.hotspot_tracker.auth.dto.TokenResponse;

/**
 * HTTP-реализация регистрации и входа (FR-AUTH-01).
 *
 * <p>Контракт описан в интерфейсе {@link AuthController};
 * здесь добавлены только аннотации Spring MVC и вызовы сервиса.
 */
@RestController
@RequestMapping("/api/v1/auth")
public class AuthControllerImpl implements AuthController {

    private final AuthService authService;

    public AuthControllerImpl(AuthService authService) {
        this.authService = authService;
    }

    /**
     * Регистрирует пользователя и возвращает 201 с профилем.
     */
    @Override
    @PostMapping("/register")
    public ResponseEntity<AuthResponse> register(@RequestBody RegisterRequest body) {
        return ResponseEntity.status(HttpStatus.CREATED).body(authService.register(body));
    }

    /**
     * Проверяет учётные данные и возвращает 200 с профилем.
     */
    @Override
    @PostMapping("/login")
    public ResponseEntity<AuthResponse> login(@RequestBody LoginRequest body) {
        return ResponseEntity.ok(authService.login(body));
    }

    /**
     * Ротирует refresh-токен и возвращает новую пару токенов.
     */
    @Override
    @PostMapping("/refresh")
    public ResponseEntity<TokenResponse> refresh(@RequestBody RefreshRequest body) {
        return ResponseEntity.ok(authService.refresh(body));
    }

    /**
     * Отзывает цепочку refresh-токена и возвращает 204.
     */
    @Override
    @PostMapping("/logout")
    public ResponseEntity<Void> logout(@RequestBody LogoutRequest body) {
        authService.logout(body);
        return ResponseEntity.noContent().build();
    }
}
