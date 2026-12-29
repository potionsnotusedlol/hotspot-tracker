package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.URLDecoder;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import org.junit.jupiter.api.Test;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * OAuth providers as the application configures them (FR-AUTH-03), up to the point where the provider is called.
 *
 * <p>Contract from the description of PR #78: {@code google} and {@code yandex} are supported; an unknown provider is
 * 404; a provider without client credentials is 503 {@code oauth_not_configured}; {@code start} returns the
 * authorization address with a {@code state} and a PKCE challenge ({@code S256}); a callback with an unknown {@code state} is 401
 * {@code invalid_oauth_state}. Here Google is configured and Yandex is not.
 */
@SpringBootTest(
        webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT,
        properties = {
            "app.oauth.google.client-id=test-client",
            "app.oauth.google.client-secret=test-secret",
            "app.oauth.google.redirect-uri=http://localhost/callback",
            "app.oauth.yandex.client-id=",
            "app.oauth.yandex.client-secret="
        })
class OAuthProviderContractTest extends AbstractIntegrationTest {

    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Test
    void startReturnsTheAuthorizationAddressWithTheState() throws Exception {
        Response response = get("/api/v1/auth/oauth/google/start");

        assertThat(response.status()).isEqualTo(200);
        String state = response.read("$.state");
        String address = URLDecoder.decode(response.read("$.authorizationUrl"), StandardCharsets.UTF_8);
        assertThat(state).isNotBlank();
        assertThat(address)
                .startsWith("https://accounts.google.com/")
                .contains("response_type=code")
                .contains("client_id=test-client")
                .contains("redirect_uri=http://localhost/callback")
                .contains("state=" + state)
                .doesNotContain("test-secret");
    }

    @Test
    void authorizationAddressCarriesAPkceChallenge() throws Exception {
        String address = URLDecoder.decode(
                get("/api/v1/auth/oauth/google/start").read("$.authorizationUrl"), StandardCharsets.UTF_8);

        assertThat(address)
                .contains("code_challenge_method=S256")
                .containsPattern("code_challenge=[A-Za-z0-9_-]{43}(&|$)");
    }

    @Test
    void everyStartGetsItsOwnState() throws Exception {
        String first = get("/api/v1/auth/oauth/google/start").read("$.state");
        String second = get("/api/v1/auth/oauth/google/start").read("$.state");

        assertThat(first).isNotEqualTo(second);
    }

    @Test
    void unknownProviderIsNotFound() throws Exception {
        assertProblem(get("/api/v1/auth/oauth/unknown/start"), 404, ErrorCode.NOT_FOUND);
        assertProblem(get("/api/v1/auth/oauth/unknown/callback?code=c&state=s"), 404, ErrorCode.NOT_FOUND);
    }

    @Test
    void providerWithoutCredentialsIsUnavailable() throws Exception {
        assertProblem(get("/api/v1/auth/oauth/yandex/start"), 503, ErrorCode.OAUTH_NOT_CONFIGURED);
        assertProblem(get("/api/v1/auth/oauth/yandex/callback?code=c&state=s"), 503, ErrorCode.OAUTH_NOT_CONFIGURED);
    }

    @Test
    void callbackWithAnUnknownStateIsRejectedBeforeTheProviderIsCalled() throws Exception {
        assertProblem(
                get("/api/v1/auth/oauth/google/callback?code=c&state=never-issued", "never-issued"),
                401,
                ErrorCode.INVALID_OAUTH_STATE);
        assertProblem(get("/api/v1/auth/oauth/google/callback?code=c"), 401, ErrorCode.INVALID_OAUTH_STATE);
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    private Response get(String path) throws IOException, InterruptedException {
        return get(path, null);
    }

    private Response get(String path, String stateCookie) throws IOException, InterruptedException {
        HttpRequest.Builder request = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .GET();
        if (stateCookie != null) {
            request.header("Cookie", "oauth_state=" + stateCookie);
        }
        HttpResponse<String> response = HTTP.send(request.build(), HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.body());
    }

    private record Response(int status, String contentType, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
