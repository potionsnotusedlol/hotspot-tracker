package ru.moscow.hotspot_tracker.auth;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.OAuthStartResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

import java.time.Duration;
import java.time.Instant;
import java.util.Locale;
import java.util.UUID;

/**
 * Starts an OAuth authorization and turns the callback into a local session (FR-AUTH-03).
 */
@Service
public class OAuthLoginService {

    private static final Duration STATE_TTL = Duration.ofMinutes(10);

    private final OAuthProviderRegistry providers;
    private final OAuthStateRepository states;
    private final OAuthAccountRepository accounts;
    private final AppUserRepository users;
    private final PasswordHasher passwordHasher;
    private final TokenGenerator tokens;
    private final RefreshTokenService refreshTokens;
    private final JwtService jwtService;
    private final JwtProperties jwtProperties;

    public OAuthLoginService(OAuthProviderRegistry providers,
                             OAuthStateRepository states,
                             OAuthAccountRepository accounts,
                             AppUserRepository users,
                             PasswordHasher passwordHasher,
                             TokenGenerator tokens,
                             RefreshTokenService refreshTokens,
                             JwtService jwtService,
                             JwtProperties jwtProperties) {
        this.providers = providers;
        this.states = states;
        this.accounts = accounts;
        this.users = users;
        this.passwordHasher = passwordHasher;
        this.tokens = tokens;
        this.refreshTokens = refreshTokens;
        this.jwtService = jwtService;
        this.jwtProperties = jwtProperties;
    }

    @Transactional
    public OAuthStartResponse start(String providerName) {
        OAuthIdentityProvider provider = providers.require(providerName);
        String state = tokens.generate();
        OAuthState row = new OAuthState();
        row.setState(state);
        row.setProvider(provider.name());
        row.setExpiresAt(Instant.now().plus(STATE_TTL));
        states.save(row);
        return new OAuthStartResponse(provider.authorizationUrl(state), state);
    }

    @Transactional
    public LoginResponse callback(String providerName, String code, String state) {
        OAuthIdentityProvider provider = providers.require(providerName);
        OAuthState stored = states.findById(state == null ? "" : state)
                .filter(row -> row.getProvider().equals(provider.name()))
                .filter(row -> row.getExpiresAt().isAfter(Instant.now()))
                .orElseThrow(() -> new ApiException(401, ErrorCode.INVALID_OAUTH_STATE, "OAuth state is invalid."));
        states.delete(stored);
        if (code == null || code.isBlank()) {
            throw new ApiException(401, ErrorCode.INVALID_OAUTH_STATE, "OAuth state is invalid.");
        }
        OAuthIdentity identity = provider.exchange(code);
        if (identity.subject() == null || identity.subject().isBlank()
                || identity.email() == null || identity.email().isBlank()) {
            throw new ApiException(502, ErrorCode.OAUTH_PROVIDER_ERROR, "The identity provider rejected the request.");
        }
        AppUser user = accounts.findByProviderAndSubject(provider.name(), identity.subject())
                .flatMap(link -> users.findById(link.getUserId()))
                .orElseGet(() -> findOrCreate(provider.name(), identity));
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }
        String refresh = refreshTokens.issue(user.getId());
        String access = jwtService.issueAccessToken(new AuthenticatedUser(
                user.getId(), user.getEmail(), user.getRole(), user.getTokenVersion()));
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

    private AppUser findOrCreate(String provider, OAuthIdentity identity) {
        String normalized = identity.email().trim().toLowerCase(Locale.ROOT);
        AppUser user = users.findByEmailNormalized(normalized).orElseGet(() -> createUser(identity, normalized));
        OAuthAccount link = new OAuthAccount();
        link.setProvider(provider);
        link.setSubject(identity.subject());
        link.setUserId(user.getId());
        accounts.save(link);
        return user;
    }

    private AppUser createUser(OAuthIdentity identity, String normalized) {
        AppUser user = new AppUser();
        user.setEmail(identity.email().trim());
        user.setEmailNormalized(normalized);
        user.setPasswordHash(passwordHasher.hash(tokens.generate()));
        user.setRole(Role.USER);
        user.setEnabled(true);
        return users.save(user);
    }
}
