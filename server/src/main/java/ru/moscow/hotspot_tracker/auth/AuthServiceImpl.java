package ru.moscow.hotspot_tracker.auth;

import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.LogoutRequest;
import ru.moscow.hotspot_tracker.auth.dto.RefreshRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;
import ru.moscow.hotspot_tracker.auth.dto.TokenResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

import java.util.Locale;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * Регистрация и вход по email и паролю (FR-AUTH-01).
 *
 * <p>Сервис сам проверяет входные данные, чтобы не зависеть от Bean Validation:
 * ошибки возвращаются как problem+json с кодом {@code validation_failed}.
 */
@Service
public class AuthServiceImpl implements AuthService {

    private static final int EMAIL_MAX_LENGTH = 254;
    private static final int PASSWORD_MIN_LENGTH = 12;
    private static final int PASSWORD_MAX_LENGTH = 128;

    /**
     * Достаточно строгая проверка адреса: локальная часть до 64 символов,
     * домен из меток до 63 символов, обязательная точка и TLD.
     */
    private static final Pattern EMAIL_PATTERN = Pattern.compile(
            "^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]{1,64}@"
                    + "[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?"
                    + "(?:\\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)+$");

    private final AppUserRepository users;
    private final PasswordHasher passwordHasher;
    private final RefreshTokenService refreshTokens;
    private final JwtService jwtService;
    private final JwtProperties jwtProperties;

    public AuthServiceImpl(AppUserRepository users,
                           PasswordHasher passwordHasher,
                           RefreshTokenService refreshTokens,
                           JwtService jwtService,
                           JwtProperties jwtProperties) {
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.refreshTokens = refreshTokens;
        this.jwtService = jwtService;
        this.jwtProperties = jwtProperties;
    }

    /**
     * Создаёт пользователя с ролью USER.
     *
     * <p>Сначала проверяет занятость email, затем полагается на уникальный индекс
     * как на финальную защиту от одновременных регистраций.
     */
    @Override
    @Transactional
    public AuthResponse register(RegisterRequest request) {
        String email = validatedEmail(request == null ? null : request.email());
        String password = validatedPassword(request == null ? null : request.password());
        String normalized = email.toLowerCase(Locale.ROOT);

        if (users.existsByEmailNormalized(normalized)) {
            throw emailTaken();
        }

        AppUser user = new AppUser();
        user.setEmail(email);
        user.setEmailNormalized(normalized);
        user.setPasswordHash(passwordHasher.hash(password));
        user.setRole(Role.USER);
        user.setEnabled(true);

        try {
            return toResponse(users.saveAndFlush(user));
        } catch (DataIntegrityViolationException ex) {
            // Гонка двух регистраций: уникальный индекс app_user_email_normalized_uq.
            throw emailTaken();
        }
    }

    /**
     * Проверяет пароль и возвращает профиль вместе с парой токенов.
     *
     * <p>Неизвестный email и неверный пароль дают одинаковый ответ,
     * чтобы нельзя было перебором узнать, зарегистрирован ли адрес.
     */
    @Override
    @Transactional
    public LoginResponse login(LoginRequest request) {
        String email = validatedEmail(request == null ? null : request.email());
        String password = validatedPassword(request == null ? null : request.password());
        String normalized = email.toLowerCase(Locale.ROOT);

        AppUser user = users.findByEmailNormalized(normalized).orElse(null);
        if (user == null || !passwordHasher.matches(password, user.getPasswordHash())) {
            throw new ApiException(401, ErrorCode.INVALID_CREDENTIALS, "Invalid email or password.");
        }
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }

        String refreshToken = refreshTokens.issue(user.getId());
        String accessToken = jwtService.issueAccessToken(principalOf(user));

        return new LoginResponse(
                user.getId(),
                user.getEmail(),
                user.getRole(),
                accessToken,
                refreshToken,
                "Bearer",
                jwtProperties.getAccessTtl().toSeconds(),
                jwtProperties.getRefreshTtl().toSeconds());
    }

    /**
     * Ротирует refresh-токен и выпускает новую пару токенов.
     *
     * <p>Старый refresh-токен становится недействительным. Если его
     * предъявят повторно, сервис refresh-токенов отзовёт всю цепочку.
     */
    @Override
    public TokenResponse refresh(RefreshRequest request) {
        String rawRefreshToken = request == null ? null : request.refreshToken();
        RefreshTokenService.RotatedToken rotated = refreshTokens.rotate(rawRefreshToken);

        AppUser user = users.findById(rotated.userId())
                .orElseThrow(() -> new ApiException(401, ErrorCode.INVALID_REFRESH_TOKEN,
                        "Refresh token is invalid."));
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }

        AuthenticatedUser principal = principalOf(user);
        String accessToken = jwtService.issueAccessToken(principal);

        return new TokenResponse(
                accessToken,
                rotated.rawToken(),
                "Bearer",
                jwtProperties.getAccessTtl().toSeconds(),
                jwtProperties.getRefreshTtl().toSeconds());
    }

    /**
     * Отзывает цепочку refresh-токена. Повторный вызов и неизвестный
     * токен не являются ошибкой, поэтому logout идемпотентен.
     */
    @Override
    public void logout(LogoutRequest request) {
        refreshTokens.revokeFamily(request == null ? null : request.refreshToken());
    }

    /** Обрезает пробелы по краям и проверяет длину и формат адреса. */
    private static String validatedEmail(String rawEmail) {
        String email = rawEmail == null ? "" : rawEmail.trim();
        if (email.isEmpty() || email.length() > EMAIL_MAX_LENGTH || !EMAIL_PATTERN.matcher(email).matches()) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Email is invalid.",
                    Map.of("email", "must be a valid address of at most 254 characters"));
        }
        return email;
    }

    /** Проверяет длину пароля: от 12 до 128 символов включительно. */
    private static String validatedPassword(String password) {
        if (password == null || password.length() < PASSWORD_MIN_LENGTH || password.length() > PASSWORD_MAX_LENGTH) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Password is invalid.",
                    Map.of("password", "must be between 12 and 128 characters"));
        }
        return password;
    }

    /** Ошибка занятого email без раскрытия самого адреса. */
    private static ApiException emailTaken() {
        return new ApiException(409, ErrorCode.EMAIL_TAKEN, "Email is already registered.");
    }

    /** Преобразует сущность в публичный профиль без хэша пароля. */
    private static AuthResponse toResponse(AppUser user) {
        return new AuthResponse(user.getId(), user.getEmail(), user.getRole());
    }

    /** Principal для выпуска access-токена: роль и версия токена из БД. */
    private static AuthenticatedUser principalOf(AppUser user) {
        return new AuthenticatedUser(
                user.getId(), user.getEmail(), user.getRole(), user.getTokenVersion());
    }
}
