package ru.moscow.hotspot_tracker.auth;

import java.util.Locale;
import java.util.Map;
import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.audit.AuditAction;
import ru.moscow.hotspot_tracker.audit.AuditService;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

/** Resolves a verified provider subject and issues a local session in one database transaction. */
@Service
public class OAuthSessionService {

    private final OAuthAccountRepository accounts;
    private final AppUserRepository users;
    private final PasswordHasher passwordHasher;
    private final TokenGenerator tokens;
    private final RefreshTokenService refreshTokens;
    private final JwtService jwtService;
    private final JwtProperties jwtProperties;
    private final AuditService audit;

    public OAuthSessionService(
            OAuthAccountRepository accounts,
            AppUserRepository users,
            PasswordHasher passwordHasher,
            TokenGenerator tokens,
            RefreshTokenService refreshTokens,
            JwtService jwtService,
            JwtProperties jwtProperties,
            AuditService audit) {
        this.accounts = accounts;
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.tokens = tokens;
        this.refreshTokens = refreshTokens;
        this.jwtService = jwtService;
        this.jwtProperties = jwtProperties;
        this.audit = audit;
    }

    @Transactional
    public LoginResponse signIn(String provider, OAuthIdentity identity) {
        AppUser user = accounts.findByProviderAndSubject(provider, identity.subject())
                .flatMap(link -> users.findById(link.getUserId()))
                .orElseGet(() -> register(provider, identity));
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }
        String refresh = refreshTokens.issue(user.getId());
        String access = jwtService.issueAccessToken(
                new AuthenticatedUser(user.getId(), user.getEmail(), user.getRole(), user.getTokenVersion()));
        audit.record(user.getId(), AuditAction.LOGIN, null, null, Map.of());
        return new LoginResponse(
                user.getId(),
                user.getEmail(),
                user.getRole(),
                access,
                refresh,
                "Bearer",
                jwtProperties.getAccessTtl().toSeconds(),
                jwtProperties.getRefreshTtl().toSeconds());
    }

    private AppUser register(String provider, OAuthIdentity identity) {
        String email = identity.email().trim();
        String normalized = email.toLowerCase(Locale.ROOT);
        if (users.existsByEmailNormalized(normalized)) {
            throw linkRequired(null);
        }
        AppUser user = new AppUser();
        user.setEmail(email);
        user.setEmailNormalized(normalized);
        user.setPasswordHash(passwordHasher.hash(tokens.generate()));
        user.setRole(Role.USER);
        user.setEnabled(true);
        user.setEmailVerified(identity.emailVerified());
        try {
            AppUser created = users.saveAndFlush(user);
            OAuthAccount link = new OAuthAccount();
            link.setProvider(provider);
            link.setSubject(identity.subject());
            link.setUserId(created.getId());
            accounts.saveAndFlush(link);
            return created;
        } catch (DataIntegrityViolationException ex) {
            // A concurrent registration can claim the email or provider subject first.
            throw linkRequired(ex);
        }
    }

    private static ApiException linkRequired(Throwable cause) {
        return new ApiException(
                409,
                ErrorCode.OAUTH_ACCOUNT_LINK_REQUIRED,
                "Sign in to the existing account before linking a provider.",
                Map.of(),
                cause);
    }
}
