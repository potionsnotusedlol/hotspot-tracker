package ru.moscow.hotspot_tracker.auth;

import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;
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

    public AuthServiceImpl(AppUserRepository users, PasswordHasher passwordHasher) {
        this.users = users;
        this.passwordHasher = passwordHasher;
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
     * Проверяет пароль и возвращает профиль.
     *
     * <p>Неизвестный email и неверный пароль дают одинаковый ответ,
     * чтобы нельзя было перебором узнать, зарегистрирован ли адрес.
     */
    @Override
    @Transactional(readOnly = true)
    public AuthResponse login(LoginRequest request) {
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
        return toResponse(user);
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
}
