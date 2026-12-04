package ru.moscow.hotspot_tracker.auth;

/**
 * Authorization-code client for one external provider (FR-AUTH-03).
 */
public interface OAuthIdentityProvider {

    String name();

    boolean isConfigured();

    String authorizationUrl(String state);

    OAuthIdentity exchange(String code);
}
