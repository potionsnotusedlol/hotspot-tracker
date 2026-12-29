package ru.moscow.hotspot_tracker.auth;

/**
 * Authorization-code client for one external provider (FR-AUTH-03).
 */
public interface OAuthIdentityProvider {

    String name();

    boolean isConfigured();

    String authorizationUrl(String state);

    /**
     * Adds the PKCE challenge. A fake provider may ignore it.
     */
    default String authorizationUrl(String state, String codeChallenge) {
        return authorizationUrl(state);
    }

    OAuthIdentity exchange(String code);

    /**
     * Sends the PKCE verifier with the code. A fake provider may ignore it.
     */
    default OAuthIdentity exchange(String code, String codeVerifier) {
        return exchange(code);
    }
}
