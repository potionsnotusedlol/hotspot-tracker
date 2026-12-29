package ru.moscow.hotspot_tracker.auth;

import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.http.MediaType;
import org.springframework.util.LinkedMultiValueMap;
import org.springframework.web.client.RestClient;
import org.springframework.web.client.RestClientException;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import tools.jackson.databind.JsonNode;
import tools.jackson.databind.ObjectMapper;

/**
 * Authorization-code exchange for Google or Yandex ID (FR-AUTH-03).
 */
public class HttpOAuthIdentityProvider implements OAuthIdentityProvider {

    private static final Logger LOG = LoggerFactory.getLogger(HttpOAuthIdentityProvider.class);

    private final String name;
    private final String authorizeUrl;
    private final String tokenUrl;
    private final String userInfoUrl;
    private final String scope;
    private final boolean yandex;
    private final OAuthClientProperties.Registration registration;
    private final RestClient http;
    private final ObjectMapper json;

    public HttpOAuthIdentityProvider(
            String name,
            String authorizeUrl,
            String tokenUrl,
            String userInfoUrl,
            String scope,
            boolean yandex,
            OAuthClientProperties.Registration registration,
            RestClient http,
            ObjectMapper json) {
        this.name = name;
        this.authorizeUrl = authorizeUrl;
        this.tokenUrl = tokenUrl;
        this.userInfoUrl = userInfoUrl;
        this.scope = scope;
        this.yandex = yandex;
        this.registration = registration;
        this.http = http;
        this.json = json;
    }

    @Override
    public String name() {
        return name;
    }

    @Override
    public boolean isConfigured() {
        return registration.isConfigured();
    }

    @Override
    public String authorizationUrl(String state) {
        return authorizationUrl(state, "");
    }

    @Override
    public String authorizationUrl(String state, String codeChallenge) {
        return authorizeUrl
                + "?response_type=code"
                + "&client_id=" + encode(registration.getClientId())
                + "&redirect_uri=" + encode(registration.getRedirectUri())
                + "&state=" + encode(state)
                + "&code_challenge=" + encode(codeChallenge)
                + "&code_challenge_method=S256"
                + (scope.isBlank() ? "" : "&scope=" + encode(scope));
    }

    @Override
    public OAuthIdentity exchange(String code) {
        return exchange(code, null);
    }

    @Override
    public OAuthIdentity exchange(String code, String codeVerifier) {
        try {
            var form = new LinkedMultiValueMap<String, String>();
            form.add("grant_type", "authorization_code");
            form.add("code", code);
            form.add("client_id", registration.getClientId());
            form.add("client_secret", registration.getClientSecret());
            form.add("redirect_uri", registration.getRedirectUri());
            if (codeVerifier != null && !codeVerifier.isBlank()) {
                form.add("code_verifier", codeVerifier);
            }
            String tokenBody = http.post()
                    .uri(tokenUrl)
                    .contentType(MediaType.APPLICATION_FORM_URLENCODED)
                    .body(form)
                    .retrieve()
                    .body(String.class);
            String accessToken = text(parseBody(tokenBody).path("access_token"));
            if (accessToken.isBlank()) {
                throw providerError(null);
            }
            String info = http.get()
                    .uri(userInfoUrl)
                    .header("Authorization", (yandex ? "OAuth " : "Bearer ") + accessToken)
                    .retrieve()
                    .body(String.class);
            return readIdentity(parseBody(info));
        } catch (RestClientException | tools.jackson.core.JacksonException ex) {
            if (LOG.isWarnEnabled()) {
                LOG.warn(
                        "OAuth provider {} rejected the code exchange: {}",
                        name,
                        ex.getClass().getSimpleName());
            }
            throw providerError(ex);
        }
    }

    private JsonNode parseBody(String content) {
        if (content == null || content.isBlank()) {
            throw providerError(null);
        }
        return json.readTree(content);
    }

    private OAuthIdentity readIdentity(JsonNode info) {
        if (yandex) {
            String email = text(info.path("default_email"));
            boolean verified = info.path("email_verified").asBoolean(false);
            // Yandex ID does not return a verification boolean. With the email right, `emails` is documented as the
            // user's addresses and currently contains only the default address:
            // https://yandex.ru/dev/id/doc/en/user-information
            if (info.path("emails").isArray()) {
                for (JsonNode item : info.path("emails")) {
                    if (email.equals(text(item))) {
                        verified = true;
                    }
                }
            }
            return new OAuthIdentity(text(info.path("id")), email, verified);
        }
        return new OAuthIdentity(
                text(info.path("sub")),
                text(info.path("email")),
                info.path("email_verified").asBoolean(false));
    }

    private static String text(JsonNode node) {
        String value = node.asString();
        return value == null ? "" : value;
    }

    private static String encode(String value) {
        return URLEncoder.encode(value, StandardCharsets.UTF_8);
    }

    private static ApiException providerError(Throwable cause) {
        // HTTP and JSON exceptions may contain credentials; only the class is logged above.
        return new ApiException(
                502, ErrorCode.OAUTH_PROVIDER_ERROR, "The identity provider rejected the request.", Map.of(), cause);
    }
}
