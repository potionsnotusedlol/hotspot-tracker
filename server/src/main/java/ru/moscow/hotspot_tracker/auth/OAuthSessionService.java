package ru.moscow.hotspot_tracker.auth;

import java.util.Locale;
import java.util.Map;
import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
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
    private final AccountSessionService sessions;

    public OAuthSessionService(
            OAuthAccountRepository accounts,
            AppUserRepository users,
            PasswordHasher passwordHasher,
            TokenGenerator tokens,
            AccountSessionService sessions) {
        this.accounts = accounts;
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.tokens = tokens;
        this.sessions = sessions;
    }

    @Transactional
    public LoginResponse signIn(String provider, OAuthIdentity identity) {
        // Load the existing account under the reset lock before reading its version.
        AppUser user = accounts.findByProviderAndSubject(provider, identity.subject())
                .flatMap(link -> users.findForUpdate(link.getUserId()))
                .orElseGet(() -> register(provider, identity));
        return sessions.loginWithProvider(user.getId(), user.getTokenVersion());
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
        user.setEmailVerified(true);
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
