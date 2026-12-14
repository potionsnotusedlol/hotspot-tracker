package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HexFormat;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.context.annotation.Import;
import org.springframework.jdbc.core.JdbcTemplate;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Tests the FR-AUTH-02 and FR-AUTH-04 contracts over HTTP against a real database.
 *
 * <p>FR-AUTH-02: login issues an access/refresh pair, refresh rotates it,
 * reuse of an old token revokes the family and logout is idempotent.
 * FR-AUTH-04: the access token opens /auth/me, admin endpoints require ADMIN
 * and changing a role invalidates the user's previous access tokens.
 *
 * <p>Contract: the Javadoc of {@code AuthService}, {@code AuthController}, {@code RefreshTokenService} and
 * {@code JwtService}; {@code JwtAuthenticationFilter} (an invalid access token leaves the request anonymous, so
 * public endpoints keep working); the URL rules of {@code SecurityConfig}; {@code AdminUserController}.
 */
@Import(TestcontainersConfiguration.class)
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class AuthTokenApiContractTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    private record Response(int status, String contentType, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }

        String text(String path) {
            Object value = read(path);
            return value == null ? null : value.toString();
        }
    }

    private static String newEmail() {
        return "token%06d@example.com".formatted(COUNTER.incrementAndGet());
    }

    private Response send(String method, String path, String body, String accessToken)
            throws IOException, InterruptedException {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json");
        if (accessToken != null) {
            builder.header("Authorization", "Bearer " + accessToken);
        }
        if (body == null) {
            builder.method(method, HttpRequest.BodyPublishers.noBody());
        } else {
            builder.method(method, HttpRequest.BodyPublishers.ofString(body));
        }
        HttpResponse<String> response = HTTP.send(builder.build(), HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.body());
    }

    private Response post(String path, String body) throws IOException, InterruptedException {
        return send("POST", path, body, null);
    }

    private Response get(String path, String accessToken) throws IOException, InterruptedException {
        return send("GET", path, null, accessToken);
    }

    private Response register(String email) throws IOException, InterruptedException {
        return post("/api/v1/auth/register", credentials(email));
    }

    private Response login(String email) throws IOException, InterruptedException {
        return post("/api/v1/auth/login", credentials(email));
    }

    private Response refresh(String refreshToken) throws IOException, InterruptedException {
        return post("/api/v1/auth/refresh", "{\"refreshToken\":\"%s\"}".formatted(refreshToken));
    }

    private Response logout(String refreshToken) throws IOException, InterruptedException {
        return post("/api/v1/auth/logout", "{\"refreshToken\":\"%s\"}".formatted(refreshToken));
    }

    private static String credentials(String email) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, PASSWORD);
    }

    private void registerAndLogin(String email) throws IOException, InterruptedException {
        assertThat(register(email).status()).isEqualTo(201);
        assertThat(login(email).status()).isEqualTo(200);
    }

    /** Promotes an existing account directly in the database, as an operator would. */
    private void grantAdmin(String email) {
        grantRole(email, "ADMIN");
    }

    /** Sets the role of an existing account directly in the database and invalidates its access tokens. */
    private void grantRole(String email, String role) {
        jdbc.update("UPDATE app_user SET role = ?, token_version = token_version + 1 WHERE email = ?", role, email);
    }

    /** Registers a user with the given role and returns a fresh access token of that user. */
    private String accessTokenOf(String role) throws IOException, InterruptedException {
        String email = newEmail();
        registerAndLogin(email);
        if (!"USER".equals(role)) {
            grantRole(email, role);
        }
        return login(email).text("$.accessToken");
    }

    /** Lowercase hexadecimal SHA-256 of a text in UTF-8. */
    private static String sha256Hex(String text) throws NoSuchAlgorithmException {
        return HexFormat.of()
                .formatHex(MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8)));
    }

    /** Decoded JSON of one part of a JWT: 0 is the header, 1 the claims. */
    private static String jwtPart(String token, int part) {
        return new String(Base64.getUrlDecoder().decode(token.split("\\.")[part]), StandardCharsets.UTF_8);
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<Integer>read("$.status")).isEqualTo(status);
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    @Nested
    class Login {

        @Test
        void returnsProfileAndTokenPair() throws Exception {
            String email = newEmail();
            assertThat(register(email).status()).isEqualTo(201);

            Response response = login(email);

            assertThat(response.status()).isEqualTo(200);
            assertThat(response.contentType()).startsWith("application/json");
            assertThat(UUID.fromString(response.read("$.id"))).isNotNull();
            assertThat(response.<String>read("$.email")).isEqualTo(email);
            assertThat(response.<String>read("$.role")).isEqualTo("USER");
            assertThat(response.text("$.accessToken")).isNotBlank();
            assertThat(response.text("$.refreshToken")).isNotBlank();
            assertThat(response.<String>read("$.tokenType")).isEqualTo("Bearer");
            assertThat(((Number) response.read("$.expiresIn")).longValue()).isEqualTo(900L);
            assertThat(((Number) response.read("$.refreshExpiresIn")).longValue())
                    .isEqualTo(2_592_000L);
            assertThat(response.text("$.accessToken")).hasSizeGreaterThan(100);
            assertThat(response.text("$.accessToken")).contains(".");
            assertThat(response.body()).doesNotContain(PASSWORD).doesNotContain("$argon2");
        }

        /** Only the SHA-256 hash of a refresh token is stored (V2 migration), never the token itself. */
        @Test
        void storesOnlyTheHashOfTheRefreshToken() throws Exception {
            String email = newEmail();
            assertThat(register(email).status()).isEqualTo(201);
            String rawToken = login(email).text("$.refreshToken");

            List<String> stored = jdbc.queryForList(
                    "SELECT token_hash FROM refresh_token WHERE user_id = (SELECT id FROM app_user WHERE email = ?)",
                    String.class,
                    email);

            assertThat(stored).singleElement().satisfies(hash -> {
                assertThat(hash).isEqualToIgnoringCase(sha256Hex(rawToken));
                assertThat(hash).doesNotContain(rawToken);
            });
        }

        @Test
        void accessTokenIsRs256WithIssuerAudienceAndFifteenMinutesOfLife() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String token = login(email).text("$.accessToken");

            assertThat(token.split("\\.")).hasSize(3);
            assertThat(JsonPath.<String>read(jwtPart(token, 0), "$.alg")).isEqualTo("RS256");
            String claims = jwtPart(token, 1);
            assertThat(JsonPath.<String>read(claims, "$.iss")).isEqualTo("hotspot-tracker");
            assertThat(JsonPath.read(claims, "$.aud").toString()).contains("hotspot-tracker-api");
            long issuedAt = ((Number) JsonPath.read(claims, "$.iat")).longValue();
            long expiresAt = ((Number) JsonPath.read(claims, "$.exp")).longValue();
            assertThat(expiresAt - issuedAt).isEqualTo(900L);
            assertThat(claims).doesNotContain(PASSWORD).doesNotContain("$argon2");
        }

        @Test
        void invalidAccessTokenDoesNotBlockLogin() throws Exception {
            String email = newEmail();
            assertThat(register(email).status()).isEqualTo(201);

            Response response = send("POST", "/api/v1/auth/login", credentials(email), "not-a-jwt");

            assertThat(response.status()).isEqualTo(200);
        }
    }

    @Nested
    class AccessToken {

        @Test
        void opensCurrentProfile() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            Response login = login(email);

            Response me = get("/api/v1/auth/me", login.text("$.accessToken"));

            assertThat(me.status()).isEqualTo(200);
            assertThat(me.<String>read("$.id")).isEqualTo(login.<String>read("$.id"));
            assertThat(me.<String>read("$.email")).isEqualTo(email);
            assertThat(me.<String>read("$.role")).isEqualTo("USER");
        }

        @Test
        void missingTokenIsRejected() throws Exception {
            assertProblem(get("/api/v1/auth/me", null), 401, ErrorCode.UNAUTHORIZED);
        }

        @Test
        void malformedTokenIsRejected() throws Exception {
            assertProblem(get("/api/v1/auth/me", "not-a-jwt"), 401, ErrorCode.UNAUTHORIZED);
        }

        @Test
        void tokenWithAChangedSignatureIsRejected() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String[] parts = login(email).text("$.accessToken").split("\\.");
            String signature = parts[2];
            char changed = signature.charAt(10) == 'A' ? 'B' : 'A';
            String forged = signature.substring(0, 10) + changed + signature.substring(11);

            assertProblem(
                    get("/api/v1/auth/me", parts[0] + "." + parts[1] + "." + forged), 401, ErrorCode.UNAUTHORIZED);
        }

        @Test
        void tokenWithChangedClaimsIsRejected() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String token = login(email).text("$.accessToken");
            String[] parts = token.split("\\.");
            String claims = jwtPart(token, 1).replace("\"USER\"", "\"ADMIN\"");
            String forged = parts[0] + "."
                    + Base64.getUrlEncoder().withoutPadding().encodeToString(claims.getBytes(StandardCharsets.UTF_8))
                    + "." + parts[2];

            assertProblem(get("/api/v1/admin/users", forged), 401, ErrorCode.UNAUTHORIZED);
        }

        @Test
        void refreshTokenIsNotAnAccessToken() throws Exception {
            String email = newEmail();
            registerAndLogin(email);

            assertProblem(get("/api/v1/auth/me", login(email).text("$.refreshToken")), 401, ErrorCode.UNAUTHORIZED);
        }
    }

    @Nested
    class Refresh {

        @Test
        void rotatesThePair() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            Response first = login(email);

            Response rotated = refresh(first.text("$.refreshToken"));

            assertThat(rotated.status()).isEqualTo(200);
            assertThat(rotated.text("$.accessToken")).isNotEqualTo(first.text("$.accessToken"));
            assertThat(rotated.text("$.refreshToken")).isNotEqualTo(first.text("$.refreshToken"));
            assertThat(get("/api/v1/auth/me", rotated.text("$.accessToken")).status())
                    .isEqualTo(200);
        }

        @Test
        void reuseRevokesTheWholeFamily() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String first = login(email).text("$.refreshToken");
            String second = refresh(first).text("$.refreshToken");

            assertProblem(refresh(first), 401, ErrorCode.REFRESH_TOKEN_REUSED);
            assertProblem(refresh(second), 401, ErrorCode.INVALID_REFRESH_TOKEN);
        }

        @Test
        void unknownTokenIsRejected() throws Exception {
            assertProblem(refresh("unknown-token"), 401, ErrorCode.INVALID_REFRESH_TOKEN);
        }

        @ParameterizedTest
        @ValueSource(
                strings = {"{}", "{\"refreshToken\":null}", "{\"refreshToken\":\"\"}", "{\"refreshToken\":\"   \"}"})
        void missingOrBlankTokenIsRejectedLikeAnUnknownOne(String body) throws Exception {
            assertProblem(post("/api/v1/auth/refresh", body), 401, ErrorCode.INVALID_REFRESH_TOKEN);
        }

        @Test
        void responseCarriesTheNewPairAndItsLifetimes() throws Exception {
            String email = newEmail();
            registerAndLogin(email);

            Response rotated = refresh(login(email).text("$.refreshToken"));

            assertThat(rotated.status()).isEqualTo(200);
            assertThat(rotated.<String>read("$.tokenType")).isEqualTo("Bearer");
            assertThat(((Number) rotated.read("$.expiresIn")).longValue()).isEqualTo(900L);
            assertThat(((Number) rotated.read("$.refreshExpiresIn")).longValue())
                    .isEqualTo(2_592_000L);
        }

        @Test
        void expiredTokenIsRejected() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String refreshToken = login(email).text("$.refreshToken");
            jdbc.update(
                    "UPDATE refresh_token SET expires_at = now() - interval '1 minute'"
                            + " WHERE user_id = (SELECT id FROM app_user WHERE email = ?)",
                    email);

            assertProblem(refresh(refreshToken), 401, ErrorCode.INVALID_REFRESH_TOKEN);
        }

        @Test
        void invalidAccessTokenDoesNotBlockRefresh() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String refreshToken = login(email).text("$.refreshToken");

            Response response = send(
                    "POST",
                    "/api/v1/auth/refresh",
                    "{\"refreshToken\":\"%s\"}".formatted(refreshToken),
                    "expired-or-broken");

            assertThat(response.status()).isEqualTo(200);
        }

        /**
         * Two clients present the same token at once. Only one rotation may succeed; the other one is a reuse of a
         * spent token, so the whole family is revoked, including the token the first request has just received.
         */
        @Test
        void concurrentRotationOfOneTokenSucceedsOnceAndRevokesTheFamily() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String refreshToken = login(email).text("$.refreshToken");
            CountDownLatch start = new CountDownLatch(1);
            ExecutorService pool = Executors.newFixedThreadPool(2);
            try {
                List<Future<Response>> results = new ArrayList<>();
                for (int i = 0; i < 2; i++) {
                    results.add(pool.submit(() -> {
                        start.await();
                        return refresh(refreshToken);
                    }));
                }
                start.countDown();
                List<Response> responses = new ArrayList<>();
                for (Future<Response> result : results) {
                    responses.add(result.get(30, TimeUnit.SECONDS));
                }

                assertThat(responses).extracting(Response::status).containsExactlyInAnyOrder(200, 401);
                Response winner = responses.stream()
                        .filter(r -> r.status() == 200)
                        .findFirst()
                        .orElseThrow();
                Response loser = responses.stream()
                        .filter(r -> r.status() == 401)
                        .findFirst()
                        .orElseThrow();
                assertProblem(loser, 401, ErrorCode.REFRESH_TOKEN_REUSED);
                assertProblem(refresh(winner.text("$.refreshToken")), 401, ErrorCode.INVALID_REFRESH_TOKEN);
            } finally {
                pool.shutdownNow();
            }
        }
    }

    @Nested
    class Logout {

        @Test
        void revokesTheFamilyAndIsIdempotent() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String refreshToken = login(email).text("$.refreshToken");

            assertThat(logout(refreshToken).status()).isEqualTo(204);
            assertProblem(refresh(refreshToken), 401, ErrorCode.INVALID_REFRESH_TOKEN);
            assertThat(logout(refreshToken).status()).isEqualTo(204);
            assertThat(logout("unknown-token").status()).isEqualTo(204);
        }

        @Test
        void otherSessionsOfTheUserStayValid() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String firstSession = login(email).text("$.refreshToken");
            String secondSession = login(email).text("$.refreshToken");

            assertThat(logout(firstSession).status()).isEqualTo(204);

            assertThat(refresh(secondSession).status()).isEqualTo(200);
        }

        @Test
        void logoutAfterRotationRevokesTheCurrentToken() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String rotated = refresh(login(email).text("$.refreshToken")).text("$.refreshToken");

            assertThat(logout(rotated).status()).isEqualTo(204);

            assertProblem(refresh(rotated), 401, ErrorCode.INVALID_REFRESH_TOKEN);
        }
    }

    @Nested
    class Roles {

        @Test
        void adminEndpointRequiresAdminRole() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String userToken = login(email).text("$.accessToken");

            assertProblem(get("/api/v1/admin/users", null), 401, ErrorCode.UNAUTHORIZED);
            assertProblem(get("/api/v1/admin/users", userToken), 403, ErrorCode.FORBIDDEN);
        }

        @Test
        void adminSeesUsersWithoutPasswordHashes() throws Exception {
            String adminEmail = newEmail();
            registerAndLogin(adminEmail);
            grantAdmin(adminEmail);
            String adminToken = login(adminEmail).text("$.accessToken");

            Response response = get("/api/v1/admin/users", adminToken);

            assertThat(response.status()).isEqualTo(200);
            assertThat(response.contentType()).startsWith("application/json");
            assertThat(response.body()).contains(adminEmail);
            assertThat(response.body()).doesNotContain("$argon2").doesNotContain("passwordHash");
        }

        @Test
        void analyticsEndpointRequiresAnalystRole() throws Exception {
            String email = newEmail();
            registerAndLogin(email);
            String userToken = login(email).text("$.accessToken");

            assertProblem(get("/api/v1/analytics/summary", userToken), 403, ErrorCode.FORBIDDEN);
            assertProblem(get("/api/v1/analytics/summary", null), 401, ErrorCode.UNAUTHORIZED);
        }

        @Test
        void roleChangeInvalidatesPreviousAccessTokens() throws Exception {
            String adminEmail = newEmail();
            registerAndLogin(adminEmail);
            grantAdmin(adminEmail);
            String adminToken = login(adminEmail).text("$.accessToken");

            String userEmail = newEmail();
            registerAndLogin(userEmail);
            Response userLogin = login(userEmail);
            String userId = userLogin.text("$.id");
            String oldUserToken = userLogin.text("$.accessToken");

            Response changed =
                    send("PATCH", "/api/v1/admin/users/" + userId + "/role", "{\"role\":\"ANALYST\"}", adminToken);

            assertThat(changed.status()).isEqualTo(200);
            assertThat(changed.<String>read("$.role")).isEqualTo("ANALYST");
            assertProblem(get("/api/v1/auth/me", oldUserToken), 401, ErrorCode.UNAUTHORIZED);
            assertThat(login(userEmail).<String>read("$.role")).isEqualTo("ANALYST");
        }

        @Test
        void userCannotChangeRoles() throws Exception {
            String first = newEmail();
            registerAndLogin(first);
            String userToken = login(first).text("$.accessToken");
            String targetEmail = newEmail();
            registerAndLogin(targetEmail);
            String targetId = login(targetEmail).text("$.id");

            Response response =
                    send("PATCH", "/api/v1/admin/users/" + targetId + "/role", "{\"role\":\"ADMIN\"}", userToken);

            assertProblem(response, 403, ErrorCode.FORBIDDEN);
        }

        @Test
        void analystCannotUseAdminEndpoints() throws Exception {
            assertProblem(get("/api/v1/admin/users", accessTokenOf("ANALYST")), 403, ErrorCode.FORBIDDEN);
        }

        @ParameterizedTest
        @ValueSource(strings = {"ANALYST", "ADMIN"})
        void analyticsEndpointsAreOpenForAnalystAndAdmin(String role) throws Exception {
            Response response = get("/api/v1/analytics/summary", accessTokenOf(role));

            assertThat(response.status()).isNotIn(401, 403);
        }

        @Test
        void roleIsAcceptedInAnyCaseAndAppliesAfterRefresh() throws Exception {
            String adminToken = accessTokenOf("ADMIN");
            String userEmail = newEmail();
            registerAndLogin(userEmail);
            Response userLogin = login(userEmail);

            Response changed = send(
                    "PATCH",
                    "/api/v1/admin/users/" + userLogin.text("$.id") + "/role",
                    "{\"role\":\" analyst \"}",
                    adminToken);

            assertThat(changed.status()).isEqualTo(200);
            assertThat(changed.<String>read("$.role")).isEqualTo("ANALYST");
            String newAccessToken = refresh(userLogin.text("$.refreshToken")).text("$.accessToken");
            assertThat(get("/api/v1/auth/me", newAccessToken).<String>read("$.role"))
                    .isEqualTo("ANALYST");
        }

        @ParameterizedTest
        @ValueSource(strings = {"{\"role\":\"ROOT\"}", "{\"role\":\"\"}", "{}"})
        void unknownRoleIsRejected(String body) throws Exception {
            String adminToken = accessTokenOf("ADMIN");
            String userEmail = newEmail();
            registerAndLogin(userEmail);
            String userId = login(userEmail).text("$.id");

            assertProblem(
                    send("PATCH", "/api/v1/admin/users/" + userId + "/role", body, adminToken),
                    400,
                    ErrorCode.VALIDATION_FAILED);
        }

        @Test
        void unknownUserIsNotFound() throws Exception {
            Response response = send(
                    "PATCH",
                    "/api/v1/admin/users/" + UUID.randomUUID() + "/role",
                    "{\"role\":\"ANALYST\"}",
                    accessTokenOf("ADMIN"));

            assertProblem(response, 404, ErrorCode.NOT_FOUND);
        }
    }
}
