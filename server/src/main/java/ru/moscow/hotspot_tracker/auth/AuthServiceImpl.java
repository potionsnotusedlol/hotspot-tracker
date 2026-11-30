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
 * Registration and login by email and password (FR-AUTH-01).
 *
 * <p>The service validates input itself to avoid depending on Bean Validation:
 * errors are returned as problem+json with the {@code validation_failed} code.
 */
@Service
public class AuthServiceImpl implements AuthService {

    private static final int EMAIL_MAX_LENGTH = 254;
    private static final int PASSWORD_MIN_LENGTH = 12;
    private static final int PASSWORD_MAX_LENGTH = 128;

    /**
     * Fairly strict address check: a local part of up to 64 characters,
     * a domain of labels up to 63 characters, a mandatory dot and a TLD.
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
     * Creates a user with the USER role.
     *
     * <p>Checks that the email is free first, then relies on the unique index
     * as the final guard against concurrent registrations.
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
            // Two registrations raced: unique index app_user_email_normalized_uq.
            throw emailTaken();
        }
    }

    /**
     * Checks the password and returns the profile.
     *
     * <p>An unknown email and a wrong password produce the same response,
     * so an address cannot be discovered by enumeration.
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

    /** Trims the address and checks its length and format. */
    private static String validatedEmail(String rawEmail) {
        String email = rawEmail == null ? "" : rawEmail.trim();
        if (email.isEmpty() || email.length() > EMAIL_MAX_LENGTH || !EMAIL_PATTERN.matcher(email).matches()) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Email is invalid.",
                    Map.of("email", "must be a valid address of at most 254 characters"));
        }
        return email;
    }

    /** Checks the password length: 12 to 128 characters inclusive. */
    private static String validatedPassword(String password) {
        if (password == null || password.length() < PASSWORD_MIN_LENGTH || password.length() > PASSWORD_MAX_LENGTH) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Password is invalid.",
                    Map.of("password", "must be between 12 and 128 characters"));
        }
        return password;
    }

    /** Taken-email error that does not echo the address. */
    private static ApiException emailTaken() {
        return new ApiException(409, ErrorCode.EMAIL_TAKEN, "Email is already registered.");
    }

    /** Maps the entity to a public profile without the password hash. */
    private static AuthResponse toResponse(AppUser user) {
        return new AuthResponse(user.getId(), user.getEmail(), user.getRole());
    }
}
