package ru.moscow.hotspot_tracker.auth;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Base64;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Propagation;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.OAuthStartResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Starts an OAuth authorization and turns the callback into a local session (FR-AUTH-03).
 */
@Service
public class OAuthLoginService {

    private final OAuthProviderRegistry providers;
    private final OAuthStateService states;
    private final OAuthSessionService sessions;

    public OAuthLoginService(OAuthProviderRegistry providers, OAuthStateService states, OAuthSessionService sessions) {
        this.providers = providers;
        this.states = states;
        this.sessions = sessions;
    }

    public OAuthStartResponse start(String providerName) {
        OAuthIdentityProvider provider = providers.require(providerName);
        OAuthState row = states.create(provider.name());
        return new OAuthStartResponse(
                provider.authorizationUrl(row.getState(), codeChallenge(row.getCodeVerifier())), row.getState());
    }

    @Transactional(propagation = Propagation.NEVER)
    public LoginResponse callback(String providerName, String code, String state, String cookieState) {
        OAuthIdentityProvider provider = providers.require(providerName);
        if (!sameState(cookieState, state)) {
            throw OAuthStateService.invalidState();
        }
        String verifier = states.consume(provider.name(), state);
        if (code == null || code.isBlank()) {
            throw OAuthStateService.invalidState();
        }
        OAuthIdentity identity = provider.exchange(code, verifier);
        if (identity.subject() == null
                || identity.subject().isBlank()
                || identity.subject().length() > 255
                || identity.email() == null
                || identity.email().isBlank()
                || identity.email().trim().length() > 254) {
            throw new ApiException(502, ErrorCode.OAUTH_PROVIDER_ERROR, "The identity provider rejected the request.");
        }
        if (!identity.emailVerified()) {
            throw new ApiException(403, ErrorCode.FORBIDDEN, "The provider did not confirm the email.");
        }
        return sessions.signIn(provider.name(), identity);
    }

    private static boolean sameState(String cookieState, String queryState) {
        if (cookieState == null || cookieState.isBlank() || queryState == null || queryState.isBlank()) {
            return false;
        }
        byte[] left = sha256(cookieState);
        byte[] right = sha256(queryState);
        return MessageDigest.isEqual(left, right);
    }

    private static byte[] sha256(String value) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));
        } catch (java.security.NoSuchAlgorithmException ex) {
            throw new IllegalStateException("SHA-256 is not available", ex);
        }
    }

    /** S256 challenge for the verifier stored with the state. */
    private static String codeChallenge(String verifier) {
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(verifier.getBytes(StandardCharsets.US_ASCII));
            return Base64.getUrlEncoder().withoutPadding().encodeToString(digest);
        } catch (java.security.NoSuchAlgorithmException ex) {
            throw new IllegalStateException("SHA-256 is not available", ex);
        }
    }
}
