package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.transaction.support.TransactionTemplate;
import ru.moscow.hotspot_tracker.audit.AuditAction;
import ru.moscow.hotspot_tracker.audit.AuditService;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.auth.dto.LoginRequest;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.LogoutRequest;
import ru.moscow.hotspot_tracker.auth.dto.RefreshRequest;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;
import ru.moscow.hotspot_tracker.auth.dto.TokenResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.common.error.LoginLockedException;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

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

    private static final int LOCAL_MAX_LENGTH = 64;
    private static final int LABEL_MAX_LENGTH = 63;

    /** Extra characters allowed in the local part, besides ASCII letters and digits. */
    private static final String LOCAL_EXTRA = ".!#$%&'*+/=?^_`{|}~-";

    /**
     * Name of the password field in a validation error.
     * This is not a credential; Sonar treats the word itself as one (java:S2068).
     */
    @SuppressWarnings({"java:S2068", "squid:S2068"})
    private static final String PASSWORD_FIELD = "password";

    private final AppUserRepository users;
    private final PasswordHasher passwordHasher;
    private final RefreshTokenService refreshTokens;
    private final JwtService jwtService;
    private final JwtProperties jwtProperties;
    private final LoginThrottleService loginThrottle;
    private final AuditService audit;
    private final TransactionTemplate transactions;

    public AuthServiceImpl(
            AppUserRepository users,
            PasswordHasher passwordHasher,
            RefreshTokenService refreshTokens,
            JwtService jwtService,
            JwtProperties jwtProperties,
            LoginThrottleService loginThrottle,
            AuditService audit,
            TransactionTemplate transactions) {
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.refreshTokens = refreshTokens;
        this.jwtService = jwtService;
        this.jwtProperties = jwtProperties;
        this.loginThrottle = loginThrottle;
        this.audit = audit;
        this.transactions = transactions;
    }

    /**
     * Creates a user with the USER role.
     *
     * <p>First checks whether the email is taken, then relies on the unique index
     * as the final protection against concurrent registrations.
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
            // Race between two registrations: the app_user_email_normalized_uq unique index.
            throw emailTaken(ex);
        }
    }

    /**
     * Validates the password and returns the profile together with a token pair.
     *
     * <p>An unknown email and a wrong password produce the same response
     * so that brute force cannot reveal whether an address is registered.
     * The account lookup, counter update and token issuance must not share an outer transaction.
     */
    @Override
    @Transactional(propagation = Propagation.NEVER)
    public LoginResponse login(LoginRequest request) {
        String email = validatedEmail(request == null ? null : request.email());
        String password = validatedPassword(request == null ? null : request.password());
        String normalized = email.toLowerCase(Locale.ROOT);
        loginThrottle.checkAllowed(normalized);

        AppUser user = users.findByEmailNormalized(normalized).orElse(null);
        if (user == null || !passwordHasher.matches(password, user.getPasswordHash())) {
            loginThrottle.onFailure(normalized).ifPresent(lockedUntil -> {
                throw new LoginLockedException(lockedUntil, Instant.now());
            });
            throw new ApiException(401, ErrorCode.INVALID_CREDENTIALS, "Invalid email or password.");
        }
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }
        return Objects.requireNonNull(transactions.execute(status -> completeLogin(user, normalized)));
    }

    private LoginResponse completeLogin(AppUser user, String normalized) {
        loginThrottle.onSuccess(normalized);

        String refreshToken = refreshTokens.issue(user.getId());
        String accessToken = jwtService.issueAccessToken(principalOf(user));
        audit.record(user.getId(), AuditAction.LOGIN, null, null, java.util.Map.of());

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
     * Rotates the refresh token and issues a new token pair.
     *
     * <p>The old refresh token becomes invalid. If it is
     * presented again, the refresh token service revokes the whole chain.
     */
    @Override
    public TokenResponse refresh(RefreshRequest request) {
        String rawRefreshToken = request == null ? null : request.refreshToken();
        RefreshTokenService.RotatedToken rotated = refreshTokens.rotate(rawRefreshToken);

        AppUser user = users.findById(rotated.userId())
                .orElseThrow(() -> new ApiException(401, ErrorCode.INVALID_REFRESH_TOKEN, "Refresh token is invalid."));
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
     * Revokes the refresh token chain. A repeated call and an unknown
     * token are not errors, so logout is idempotent.
     */
    @Override
    public void logout(LogoutRequest request) {
        refreshTokens.revokeFamily(request == null ? null : request.refreshToken());
    }

    /** Trims surrounding whitespace and checks the length and format of the address. */
    private static String validatedEmail(String rawEmail) {
        String email = rawEmail == null ? "" : rawEmail.trim();
        if (email.isEmpty() || email.length() > EMAIL_MAX_LENGTH || !isValidEmail(email)) {
            throw new ApiException(
                    400,
                    ErrorCode.VALIDATION_FAILED,
                    "Email is invalid.",
                    Map.of("email", "must be a valid address of at most 254 characters"));
        }
        return email;
    }

    /** Checks the password length: from 12 to 128 characters inclusive. */
    private static String validatedPassword(String password) {
        if (password == null || password.length() < PASSWORD_MIN_LENGTH || password.length() > PASSWORD_MAX_LENGTH) {
            throw new ApiException(
                    400,
                    ErrorCode.VALIDATION_FAILED,
                    "Password is invalid.",
                    Map.of(PASSWORD_FIELD, "must be between 12 and 128 characters"));
        }
        return password;
    }

    /**
     * Same address rules as before, but without a nested regex repetition.
     * Java compiles a repeated group that itself contains a quantifier into
     * recursive calls, so a long input can overflow the stack (java:S5998).
     */
    private static boolean isValidEmail(String email) {
        int at = email.indexOf('@');
        if (at <= 0 || at != email.lastIndexOf('@') || at == email.length() - 1) {
            return false;
        }
        String local = email.substring(0, at);
        if (local.length() > LOCAL_MAX_LENGTH || !isLocalPart(local)) {
            return false;
        }
        String[] labels = email.substring(at + 1).split("\\.", -1);
        if (labels.length < 2) {
            return false;
        }
        for (String label : labels) {
            if (!isDomainLabel(label)) {
                return false;
            }
        }
        return true;
    }

    /** Local part: 1 to 64 characters from the allowed ASCII set. */
    private static boolean isLocalPart(String local) {
        for (int i = 0; i < local.length(); i++) {
            char c = local.charAt(i);
            if (!isAsciiAlphanumeric(c) && LOCAL_EXTRA.indexOf(c) < 0) {
                return false;
            }
        }
        return !local.isEmpty();
    }

    /**
     * Domain label: 1 to 63 characters, alphanumeric at both ends,
     * hyphens allowed only in the middle.
     */
    private static boolean isDomainLabel(String label) {
        int length = label.length();
        if (length == 0 || length > LABEL_MAX_LENGTH) {
            return false;
        }
        if (!isAsciiAlphanumeric(label.charAt(0)) || !isAsciiAlphanumeric(label.charAt(length - 1))) {
            return false;
        }
        for (int i = 1; i < length - 1; i++) {
            char c = label.charAt(i);
            if (!isAsciiAlphanumeric(c) && c != '-') {
                return false;
            }
        }
        return true;
    }

    private static boolean isAsciiAlphanumeric(char c) {
        return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9');
    }

    /** Error for a taken email that does not reveal the address itself. */
    private static ApiException emailTaken() {
        return emailTaken(null);
    }

    /**
     * Same as {@link #emailTaken()}, keeping the database error that revealed the duplicate.
     *
     * <p>The PostgreSQL message of the unique index contains the duplicated email, so this exception must never be
     * logged together with its cause.
     */
    private static ApiException emailTaken(Throwable cause) {
        return new ApiException(409, ErrorCode.EMAIL_TAKEN, "Email is already registered.", Map.of(), cause);
    }

    /** Converts the entity into a public profile without the password hash. */
    private static AuthResponse toResponse(AppUser user) {
        return new AuthResponse(user.getId(), user.getEmail(), user.getRole());
    }

    /** Principal for issuing an access token: role and token version from the database. */
    private static AuthenticatedUser principalOf(AppUser user) {
        return new AuthenticatedUser(user.getId(), user.getEmail(), user.getRole(), user.getTokenVersion());
    }
}
