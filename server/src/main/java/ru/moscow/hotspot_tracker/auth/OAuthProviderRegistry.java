package ru.moscow.hotspot_tracker.auth;

import java.util.Locale;
import java.util.Map;
import org.springframework.stereotype.Component;
import org.springframework.web.client.RestClient;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import tools.jackson.databind.ObjectMapper;

/**
 * Google and Yandex ID clients (FR-AUTH-03).
 */
@Component
public class OAuthProviderRegistry {

    private final Map<String, OAuthIdentityProvider> providers;

    public OAuthProviderRegistry(OAuthClientProperties properties) {
        var requestFactory = new org.springframework.http.client.SimpleClientHttpRequestFactory();
        requestFactory.setConnectTimeout(java.time.Duration.ofSeconds(3));
        requestFactory.setReadTimeout(java.time.Duration.ofSeconds(5));
        RestClient http = RestClient.builder().requestFactory(requestFactory).build();
        ObjectMapper json = new ObjectMapper();
        providers = Map.of(
                "google",
                        new HttpOAuthIdentityProvider(
                                "google",
                                "https://accounts.google.com/o/oauth2/v2/auth",
                                "https://oauth2.googleapis.com/token",
                                "https://openidconnect.googleapis.com/v1/userinfo",
                                "openid email",
                                false,
                                properties.getGoogle(),
                                http,
                                json),
                "yandex",
                        new HttpOAuthIdentityProvider(
                                "yandex",
                                "https://oauth.yandex.ru/authorize",
                                "https://oauth.yandex.ru/token",
                                "https://login.yandex.ru/info?format=json",
                                "",
                                true,
                                properties.getYandex(),
                                http,
                                json));
    }

    public OAuthIdentityProvider require(String rawProvider) {
        String provider = rawProvider == null ? "" : rawProvider.trim().toLowerCase(Locale.ROOT);
        OAuthIdentityProvider found = providers.get(provider);
        if (found == null) {
            throw new ApiException(404, ErrorCode.NOT_FOUND, "OAuth provider is not supported.");
        }
        if (!found.isConfigured()) {
            throw new ApiException(503, ErrorCode.OAUTH_NOT_CONFIGURED, "OAuth provider is not configured.");
        }
        return found;
    }
}
