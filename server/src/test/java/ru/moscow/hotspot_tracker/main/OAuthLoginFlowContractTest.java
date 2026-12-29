package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.Mockito.when;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Base64;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.stream.Stream;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.transaction.support.TransactionSynchronizationManager;
import ru.moscow.hotspot_tracker.auth.OAuthIdentity;
import ru.moscow.hotspot_tracker.auth.OAuthIdentityProvider;
import ru.moscow.hotspot_tracker.auth.OAuthProviderRegistry;
import ru.moscow.hotspot_tracker.auth.OAuthStateCleanup;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Signing in through an OAuth provider (FR-AUTH-03), with the provider replaced by a fake.
 *
 * <p>Contract from the description of PR #78 and {@code OAuthIdentityProvider}: a callback with the {@code state}
 * issued by {@code start} for the same provider exchanges the code for the provider profile and returns the same
 * access and refresh token pair as a password login; the provider subject is stored, so the next sign-in finds the
 * same user; a new email creates a user, an existing email requires explicit linking; a {@code state} is valid
 * for 10 minutes and only once, and only for the provider that issued it (otherwise 400 {@code invalid_oauth_state});
 * a provider failure is 502 {@code oauth_provider_error} without tokens; a disabled user is 403; an email the
 * provider did not confirm is 403 and neither creates nor links an account; the authorization uses PKCE: the
 * provider gets the S256 challenge with the state and the matching verifier with the code.
 *
 * <p>The {@code state} is bound to the browser that started the flow: {@code start} stores it in the HttpOnly
 * {@code oauth_state} cookie, and the callback accepts it only together with the same cookie. A rejected callback
 * from another browser does not spend the {@code state}.
 *
 * <p>The expiry is simulated by moving {@code oauth_state.expires_at} into the past.
 */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class OAuthLoginFlowContractTest extends AbstractIntegrationTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @Autowired
    StringRedisTemplate redis;

    @AfterEach
    void clearOAuthLimits() {
        var keys = redis.keys("auth:oauth:ip:*");
        if (keys != null && !keys.isEmpty()) {
            redis.delete(keys);
        }
    }

    @Autowired
    OAuthStateCleanup cleanup;

    @MockitoBean
    OAuthProviderRegistry registry;

    private final FakeProvider google = new FakeProvider("google");
    private final FakeProvider yandex = new FakeProvider("yandex");

    @BeforeEach
    void setUp() {
        clearOAuthLimits();
        when(registry.require(anyString())).thenAnswer(invocation -> switch ((String) invocation.getArgument(0)) {
            case "google" -> google;
            case "yandex" -> yandex;
            default -> throw new ApiException(404, ErrorCode.NOT_FOUND, "OAuth provider is not supported.");
        });
    }

    @Test
    void newIdentityCreatesAUserAndReturnsATokenPair() throws Exception {
        String email = newEmail();
        String code = google.willReturn(new OAuthIdentity(subject(), email, true));

        Response response = callback("google", code, start("google"));

        assertThat(response.status()).isEqualTo(200);
        assertThat(response.<String>read("$.email")).isEqualTo(email);
        assertThat(response.<String>read("$.accessToken")).isNotBlank();
        assertThat(response.<String>read("$.refreshToken")).isNotBlank();
        assertThat(usersWithEmail(email)).isEqualTo(1);
        UUID userId = UUID.fromString(response.read("$.id"));
        assertThat(jdbc.queryForObject("SELECT email_verified FROM app_user WHERE id = ?", Boolean.class, userId))
                .isTrue();
        assertThat(jdbc.queryForList(
                        "SELECT target_type, target_id, details::text AS details FROM audit_log"
                                + " WHERE action = 'LOGIN' AND actor_id = ?",
                        userId))
                .singleElement()
                .satisfies(event -> {
                    assertThat(event.get("target_type")).isNull();
                    assertThat(event.get("target_id")).isNull();
                    assertThat(event.get("details")).isEqualTo("{}");
                });
        assertThat(get("/api/v1/auth/me", response.read("$.accessToken")).status())
                .isEqualTo(200);
    }

    @Test
    void sameSubjectSignsInAsTheSameUser() throws Exception {
        String subject = subject();
        String email = newEmail();
        String first = callback("google", google.willReturn(new OAuthIdentity(subject, email, true)), start("google"))
                .read("$.id");

        String second = callback("google", google.willReturn(new OAuthIdentity(subject, email, true)), start("google"))
                .read("$.id");

        assertThat(second).isEqualTo(first);
        assertThat(usersWithEmail(email)).isEqualTo(1);
    }

    @Test
    void passwordLockoutDoesNotBlockOAuthAndStaysInEffect() throws Exception {
        String email = newEmail();
        OAuthIdentity identity = new OAuthIdentity(subject(), email, true);
        Response first = callback("google", google.willReturn(identity), start("google"));
        assertThat(first.status()).isEqualTo(200);
        jdbc.update("""
                INSERT INTO login_throttle (email_normalized, locked_until)
                VALUES (?, now() + interval '15 minutes')
                """, email);

        Response response = callback("google", google.willReturn(identity), start("google"));

        assertThat(response.status()).isEqualTo(200);
        assertThat(response.<String>read("$.id")).isEqualTo(first.<String>read("$.id"));
        assertThat(jdbc.queryForObject(
                        "SELECT locked_until > now() FROM login_throttle WHERE email_normalized = ?",
                        Boolean.class,
                        email))
                .isTrue();
    }

    @Test
    void aMatchingLocalEmailDoesNotLinkOrCreateAnAccount() throws Exception {
        String email = newEmail();
        Response registered = post("/api/v1/auth/register", credentials(email));
        assertThat(registered.status()).isEqualTo(201);
        String identity = subject();

        Response response =
                callback("google", google.willReturn(new OAuthIdentity(identity, email, true)), start("google"));

        assertProblem(response, 409, ErrorCode.OAUTH_ACCOUNT_LINK_REQUIRED);
        assertThat(response.body()).doesNotContain("accessToken").doesNotContain("refreshToken");
        assertThat(usersWithEmail(email)).isEqualTo(1);
        assertThat(jdbc.queryForObject("SELECT count(*) FROM oauth_account WHERE subject = ?", Integer.class, identity))
                .isZero();
        Response passwordLogin = post("/api/v1/auth/login", credentials(email));
        assertThat(passwordLogin.status()).isEqualTo(200);
        assertThat(passwordLogin.<String>read("$.id")).isEqualTo(registered.<String>read("$.id"));
    }

    @Test
    void stateWorksOnlyOnce() throws Exception {
        String state = start("google");
        callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state);

        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void stateOfAnotherProviderIsRejected() throws Exception {
        String state = start("yandex");

        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void expiredStateIsRejected() throws Exception {
        String state = start("google");
        jdbc.update("UPDATE oauth_state SET expires_at = now() - interval '1 second' WHERE state = ?", state);

        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void cleanupKeepsTheUnexpiredState() throws Exception {
        String expired = start("google");
        String active = start("google");
        jdbc.update("UPDATE oauth_state SET expires_at = now() - interval '1 minute' WHERE state = ?", expired);

        cleanup.deleteExpired();

        assertThat(jdbc.queryForList(
                        "SELECT state FROM oauth_state WHERE state IN (?, ?)", String.class, expired, active))
                .containsExactly(active);
    }

    @Test
    void stateIsValidForTenMinutes() throws Exception {
        String state = start("google");

        Integer minutes = jdbc.queryForObject(
                "SELECT round(extract(epoch FROM expires_at - now()) / 60)::int FROM oauth_state WHERE state = ?",
                Integer.class,
                state);

        assertThat(minutes).isEqualTo(10);
    }

    @Test
    void providerFailureIsABadGatewayWithoutTokensAndStillConsumesTheState() throws Exception {
        String state = start("google");
        Response response = callback("google", google.willFail(), state);

        assertProblem(response, 502, ErrorCode.OAUTH_PROVIDER_ERROR);
        assertThat(response.body()).doesNotContain("accessToken").doesNotContain("refreshToken");
        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void onlyOneConcurrentCallbackConsumesAState() throws Exception {
        String state = start("google");
        String firstCode = google.willReturn(new OAuthIdentity(subject(), newEmail(), true));
        String secondCode = google.willReturn(new OAuthIdentity(subject(), newEmail(), true));
        CountDownLatch start = new CountDownLatch(1);
        try (var executor = Executors.newVirtualThreadPerTaskExecutor()) {
            var first = executor.submit(() -> {
                start.await();
                return callback("google", firstCode, state).status();
            });
            var second = executor.submit(() -> {
                start.await();
                return callback("google", secondCode, state).status();
            });
            start.countDown();
            assertThat(new Integer[] {first.get(20, TimeUnit.SECONDS), second.get(20, TimeUnit.SECONDS)})
                    .containsExactlyInAnyOrder(200, 400);
            assertThat(Stream.of(firstCode, secondCode)
                            .filter(google.verifiers::containsKey)
                            .toList())
                    .hasSize(1);
        }
    }

    @Test
    void profileWithoutSubjectOrEmailIsAProviderError() throws Exception {
        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity("", newEmail(), true)), start("google")),
                502,
                ErrorCode.OAUTH_PROVIDER_ERROR);
        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), "", true)), start("google")),
                502,
                ErrorCode.OAUTH_PROVIDER_ERROR);
    }

    @Test
    void unconfirmedEmailNeitherCreatesNorLinksAnAccount() throws Exception {
        String fresh = newEmail();
        String registered = newEmail();
        post("/api/v1/auth/register", credentials(registered));

        Response forNew =
                callback("google", google.willReturn(new OAuthIdentity(subject(), fresh, false)), start("google"));
        Response forExisting =
                callback("google", google.willReturn(new OAuthIdentity(subject(), registered, false)), start("google"));

        assertProblem(forNew, 403, ErrorCode.EMAIL_NOT_VERIFIED);
        assertProblem(forExisting, 403, ErrorCode.EMAIL_NOT_VERIFIED);
        assertThat(forNew.body()).doesNotContain("accessToken");
        assertThat(forExisting.body()).doesNotContain("accessToken");
        assertThat(usersWithEmail(fresh)).isZero();
        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM oauth_account a JOIN app_user u ON u.id = a.user_id"
                                + " WHERE u.email_normalized = lower(?)",
                        Integer.class,
                        registered))
                .isZero();
    }

    @Test
    void providerGetsTheVerifierThatMatchesTheChallenge() throws Exception {
        String state = start("google");
        String code = google.willReturn(new OAuthIdentity(subject(), newEmail(), true));

        assertThat(callback("google", code, state).status()).isEqualTo(200);

        String challenge = google.challenges.get(state);
        String verifier = google.verifiers.get(code);
        assertThat(challenge).as("challenge sent with the state").isNotBlank();
        assertThat(verifier).as("verifier sent with the code").isNotBlank();
        byte[] digest = MessageDigest.getInstance("SHA-256").digest(verifier.getBytes(StandardCharsets.US_ASCII));
        assertThat(Base64.getUrlEncoder().withoutPadding().encodeToString(digest))
                .isEqualTo(challenge);
    }

    @Test
    void everyAuthorizationGetsItsOwnChallenge() throws Exception {
        String first = google.challenges.get(start("google"));
        String second = google.challenges.get(start("google"));

        assertThat(first).isNotBlank().isNotEqualTo(second);
    }

    @Test
    void disabledUserIsForbidden() throws Exception {
        String email = newEmail();
        String subject = subject();
        OAuthIdentity identity = new OAuthIdentity(subject, email, true);
        assertThat(callback("google", google.willReturn(identity), start("google"))
                        .status())
                .isEqualTo(200);
        jdbc.update("UPDATE app_user SET enabled = false WHERE email = ?", email);

        Response response = callback("google", google.willReturn(identity), start("google"));

        assertProblem(response, 403, ErrorCode.USER_DISABLED);
        assertThat(response.body()).doesNotContain("accessToken");
    }

    @Test
    void startBindsTheStateToTheBrowserWithACookie() throws Exception {
        HttpResponse<String> response = HTTP.send(
                HttpRequest.newBuilder(URI.create("http://localhost:" + port + "/api/v1/auth/oauth/google/start"))
                        .GET()
                        .build(),
                HttpResponse.BodyHandlers.ofString());
        String state = JsonPath.read(response.body(), "$.state");

        assertThat(response.headers().firstValue("Set-Cookie").orElse(""))
                .startsWith("oauth_state=" + state + ";")
                .contains("HttpOnly", "Secure", "SameSite=Lax", "Path=/api/v1/auth/oauth", "Max-Age=600");
        assertThat(response.headers().firstValue("Cache-Control")).contains("no-store");
    }

    @Test
    void callbackWithoutTheStateCookieIsRejected() throws Exception {
        String email = newEmail();
        String state = start("google");
        String code = google.willReturn(new OAuthIdentity(subject(), email, true));

        assertProblem(callback("google", code, state, null), 400, ErrorCode.INVALID_OAUTH_STATE);
        assertThat(usersWithEmail(email)).isZero();
    }

    @Test
    void callbackInAnotherBrowserIsRejectedAndKeepsTheState() throws Exception {
        String email = newEmail();
        String state = start("google");
        String otherBrowser = start("google");
        String code = google.willReturn(new OAuthIdentity(subject(), email, true));

        assertProblem(callback("google", code, state, otherBrowser), 400, ErrorCode.INVALID_OAUTH_STATE);
        assertThat(usersWithEmail(email)).isZero();
        assertThat(callback("google", code, state).status()).isEqualTo(200);
    }

    @Test
    void providerRefusalSpendsTheState() throws Exception {
        String state = start("google");

        Response refused = callbackQuery("google", "error=access_denied&state=" + state, state);

        assertProblem(refused, 400, ErrorCode.OAUTH_DENIED);
        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void missingCodeIsAValidationErrorAndSpendsTheState() throws Exception {
        String state = start("google");

        Response missing = callbackQuery("google", "state=" + state, state);

        assertProblem(missing, 400, ErrorCode.VALIDATION_ERROR);
        assertThat(missing.<String>read("$.type")).isEqualTo("/problems/validation-error");
        assertProblem(
                callback("google", google.willReturn(new OAuthIdentity(subject(), newEmail(), true)), state),
                400,
                ErrorCode.INVALID_OAUTH_STATE);
    }

    @Test
    void overlongCallbackParametersAreRejectedBeforeTheStateIsSpent() throws Exception {
        String state = start("google");

        Response tooLong = get("/api/v1/auth/oauth/google/callback?state=" + "x".repeat(513), state);

        assertProblem(tooLong, 400, ErrorCode.VALIDATION_ERROR);
        assertThat(callback("google", "code", state).status()).isEqualTo(502);
    }

    @Test
    void startLimitIsThirtyRequestsInFifteenMinutes() throws Exception {
        for (int attempt = 0; attempt < 30; attempt++) {
            assertThat(get("/api/v1/auth/oauth/google/start", null).status()).isEqualTo(200);
        }

        Response limited = get("/api/v1/auth/oauth/google/start", null);

        assertProblem(limited, 429, ErrorCode.RATE_LIMIT);
        assertThat(limited.retryAfter()).matches("[1-9][0-9]*");
    }

    private String start(String provider) throws IOException, InterruptedException {
        Response response = get("/api/v1/auth/oauth/" + provider + "/start", null);
        assertThat(response.status()).isEqualTo(200);
        return response.read("$.state");
    }

    private Response callback(String provider, String code, String state) throws IOException, InterruptedException {
        return callback(provider, code, state, state);
    }

    private Response callback(String provider, String code, String state, String cookieState)
            throws IOException, InterruptedException {
        HttpRequest.Builder request = HttpRequest.newBuilder(URI.create("http://localhost:" + port
                        + "/api/v1/auth/oauth/%s/callback?code=%s&state=%s".formatted(provider, code, state)))
                .GET();
        if (cookieState != null) {
            request.header("Cookie", "oauth_state=" + cookieState);
        }
        return send(request.build());
    }

    private Response callbackQuery(String provider, String query, String cookieState)
            throws IOException, InterruptedException {
        HttpRequest.Builder request = HttpRequest.newBuilder(URI.create(
                        "http://localhost:" + port + "/api/v1/auth/oauth/" + provider + "/callback?" + query))
                .GET();
        if (cookieState != null) {
            request.header("Cookie", "oauth_state=" + cookieState);
        }
        return send(request.build());
    }

    private int usersWithEmail(String email) {
        Integer count = jdbc.queryForObject(
                "SELECT count(*) FROM app_user WHERE email_normalized = lower(?)", Integer.class, email);
        return count == null ? 0 : count;
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    private static String newEmail() {
        return "oauth%06d@example.com".formatted(COUNTER.incrementAndGet());
    }

    private static String subject() {
        return UUID.randomUUID().toString();
    }

    private static String credentials(String email) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, PASSWORD);
    }

    private Response post(String path, String body) throws IOException, InterruptedException {
        return send(HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build());
    }

    private Response get(String path, String accessToken) throws IOException, InterruptedException {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .GET();
        if (accessToken != null) {
            builder.header("Authorization", "Bearer " + accessToken);
        }
        return send(builder.build());
    }

    private static Response send(HttpRequest request) throws IOException, InterruptedException {
        HttpResponse<String> response = HTTP.send(request, HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.headers().firstValue("Retry-After").orElse(""),
                response.body());
    }

    private record Response(int status, String contentType, String retryAfter, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }

    /** Answers each authorization code with the identity registered for it; an unknown code is a provider failure. */
    private static final class FakeProvider implements OAuthIdentityProvider {
        private final String name;
        private final Map<String, OAuthIdentity> identities = new ConcurrentHashMap<>();
        private final Map<String, String> challenges = new ConcurrentHashMap<>();
        private final Map<String, String> verifiers = new ConcurrentHashMap<>();

        FakeProvider(String name) {
            this.name = name;
        }

        String willReturn(OAuthIdentity identity) {
            String code = "code-" + UUID.randomUUID();
            identities.put(code, identity);
            return code;
        }

        String willFail() {
            return "failing-" + UUID.randomUUID();
        }

        @Override
        public String name() {
            return name;
        }

        @Override
        public boolean isConfigured() {
            return true;
        }

        @Override
        public String authorizationUrl(String state) {
            return "https://provider.example/authorize?state=" + state;
        }

        @Override
        public String authorizationUrl(String state, String codeChallenge) {
            challenges.put(state, codeChallenge);
            return authorizationUrl(state);
        }

        @Override
        public OAuthIdentity exchange(String code, String codeVerifier) {
            assertThat(TransactionSynchronizationManager.isActualTransactionActive())
                    .as("provider exchange is outside a database transaction")
                    .isFalse();
            if (codeVerifier != null) {
                verifiers.put(code, codeVerifier);
            }
            return exchange(code);
        }

        @Override
        public OAuthIdentity exchange(String code) {
            OAuthIdentity identity = identities.remove(code);
            if (identity == null) {
                throw new ApiException(
                        502, ErrorCode.OAUTH_PROVIDER_ERROR, "The identity provider rejected the request.");
            }
            return identity;
        }
    }
}
