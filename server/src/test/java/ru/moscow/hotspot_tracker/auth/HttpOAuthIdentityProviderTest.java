package ru.moscow.hotspot_tracker.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.springframework.test.web.client.match.MockRestRequestMatchers.content;
import static org.springframework.test.web.client.match.MockRestRequestMatchers.header;
import static org.springframework.test.web.client.match.MockRestRequestMatchers.method;
import static org.springframework.test.web.client.match.MockRestRequestMatchers.requestTo;
import static org.springframework.test.web.client.response.MockRestResponseCreators.withBadRequest;
import static org.springframework.test.web.client.response.MockRestResponseCreators.withSuccess;

import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.http.HttpHeaders;
import org.springframework.http.HttpMethod;
import org.springframework.http.MediaType;
import org.springframework.test.web.client.MockRestServiceServer;
import org.springframework.web.client.RestClient;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import tools.jackson.databind.ObjectMapper;

class HttpOAuthIdentityProviderTest {

    private static final String AUTHORIZE_URL = "https://provider.test/authorize";
    private static final String TOKEN_URL = "https://provider.test/token";
    private static final String INFO_URL = "https://provider.test/profile";

    private MockRestServiceServer server;
    private RestClient client;
    private OAuthClientProperties.Registration registration;

    @BeforeEach
    void setUp() {
        RestClient.Builder builder = RestClient.builder();
        server = MockRestServiceServer.bindTo(builder).build();
        client = builder.build();
        registration = new OAuthClientProperties.Registration();
        registration.setClientId("client");
        registration.setClientSecret("example-secret");
        registration.setRedirectUri("https://app.test/callback");
    }

    @Test
    void googleExchangesTheCodeWithItsVerifier() {
        server.expect(requestTo(TOKEN_URL))
                .andExpect(method(HttpMethod.POST))
                .andExpect(content().string(org.hamcrest.Matchers.containsString("code_verifier=verifier")))
                .andRespond(withSuccess("{\"access_token\":\"provider-token\"}", MediaType.APPLICATION_JSON));
        server.expect(requestTo(INFO_URL))
                .andExpect(header(HttpHeaders.AUTHORIZATION, "Bearer provider-token"))
                .andRespond(withSuccess(
                        "{\"sub\":\"google-id\",\"email\":\"person@example.com\",\"email_verified\":true}",
                        MediaType.APPLICATION_JSON));

        assertThat(provider(false).exchange("code", "verifier"))
                .isEqualTo(new OAuthIdentity("google-id", "person@example.com", true));
        server.verify();
    }

    @ParameterizedTest
    @ValueSource(booleans = {true, false})
    void yandexUsesItsVerifiedAddressInformation(boolean verified) {
        server.expect(requestTo(TOKEN_URL))
                .andRespond(withSuccess("{\"access_token\":\"provider-token\"}", MediaType.APPLICATION_JSON));
        String listed = verified ? "person@example.com" : "other@example.com";
        server.expect(requestTo(INFO_URL))
                .andExpect(header(HttpHeaders.AUTHORIZATION, "OAuth provider-token"))
                .andRespond(withSuccess("""
                        {"id":"yandex-id","default_email":"person@example.com","emails":["%s"]}
                        """.formatted(listed), MediaType.APPLICATION_JSON));

        assertThat(provider(true).exchange("code"))
                .isEqualTo(new OAuthIdentity("yandex-id", "person@example.com", verified));
        server.verify();
    }

    @ParameterizedTest
    @ValueSource(strings = {"", "{}", "{invalid"})
    void missingOrInvalidTokenBodyIsAProviderError(String body) {
        server.expect(requestTo(TOKEN_URL)).andRespond(withSuccess(body, MediaType.APPLICATION_JSON));

        assertProviderError(provider(false));
        server.verify();
    }

    @Test
    void providerHttpErrorKeepsTheCauseWithoutReturningTheBody() {
        server.expect(requestTo(TOKEN_URL)).andRespond(withBadRequest().body("private-provider-response"));

        assertThatThrownBy(() -> provider(false).exchange("code", "verifier"))
                .isInstanceOfSatisfying(ApiException.class, error -> {
                    assertThat(error.getCode()).isEqualTo(ErrorCode.OAUTH_PROVIDER_ERROR);
                    assertThat(error.getDetail()).doesNotContain("private-provider-response");
                    assertThat(error.getCause()).isNotNull();
                });
        server.verify();
    }

    @Test
    void clientConfigurationAndAuthorizationUrlDoNotExposeTheSecret() {
        var provider = provider(true);
        assertThat(provider.name()).isEqualTo("yandex");
        assertThat(provider.isConfigured()).isTrue();
        assertThat(provider.authorizationUrl("state"))
                .startsWith(AUTHORIZE_URL)
                .contains("state=state", "code_challenge_method=S256")
                .doesNotContain("example-secret");
        registration.setClientSecret("");
        assertThat(provider.isConfigured()).isFalse();
    }

    private static void assertProviderError(HttpOAuthIdentityProvider provider) {
        assertThatThrownBy(() -> provider.exchange("code", "verifier"))
                .isInstanceOfSatisfying(ApiException.class, error -> {
                    assertThat(error.getStatus()).isEqualTo(502);
                    assertThat(error.getCode()).isEqualTo(ErrorCode.OAUTH_PROVIDER_ERROR);
                });
    }

    private HttpOAuthIdentityProvider provider(boolean yandex) {
        return new HttpOAuthIdentityProvider(
                yandex ? "yandex" : "google",
                AUTHORIZE_URL,
                TOKEN_URL,
                INFO_URL,
                yandex ? "" : "openid email",
                yandex,
                registration,
                client,
                new ObjectMapper());
    }
}
