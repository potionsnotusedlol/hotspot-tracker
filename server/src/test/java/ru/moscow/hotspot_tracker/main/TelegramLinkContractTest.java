package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.catchThrowableOfType;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.http.HttpHeaders;
import org.springframework.jdbc.core.JdbcTemplate;
import ru.moscow.hotspot_tracker.auth.TelegramLinkCodeCleanup;
import ru.moscow.hotspot_tracker.auth.TelegramLinkService;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Linking a Telegram account with a one-time code over HTTP against a real database (FR-AUTH-05).
 *
 * <p>Issuing and unlinking are exercised over HTTP. The in-process bot confirmation is exercised through the
 * service interface against the same database, because there is no public confirmation endpoint.
 *
 * <p>The expiry is simulated by moving {@code telegram_link_code.expires_at} into the past.
 */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class TelegramLinkContractTest extends AbstractIntegrationTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final String LINK_CODE = "/api/v1/auth/telegram/link-code";
    private static final String UNLINK = "/api/v1/auth/telegram/unlink";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final AtomicLong TELEGRAM_IDS = new AtomicLong(System.nanoTime() % 1_000_000_000L * 1000);
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @Autowired
    TelegramLinkService links;

    @Autowired
    TelegramLinkCodeCleanup cleanup;

    @Test
    void signedInUserGetsAnEightCharacterCodeForTenMinutes() throws Exception {
        Response response = post(LINK_CODE, password(PASSWORD), signedIn().token());

        assertThat(response.status()).isEqualTo(200);
        assertThat(response.<String>read("$.code")).matches("[A-HJ-NP-Z2-9]{8}");
        assertThat(response.<Integer>read("$.expiresIn")).isEqualTo(600);
        assertThat(response.header(HttpHeaders.CACHE_CONTROL)).isEqualTo("no-store");
    }

    @Test
    void codeIsStoredOnlyAsAHash() throws Exception {
        User user = signedIn();
        String code = issueCode(user);

        String stored = jdbc.queryForObject(
                "SELECT code_hash FROM telegram_link_code WHERE user_id = ?", String.class, user.id());

        assertThat(stored).hasSize(64).doesNotContain(code).isNotEqualToIgnoringCase(code);
    }

    @Test
    void codeWithoutAccessTokenIsUnauthorized() throws Exception {
        Response response = post(LINK_CODE, "", null);

        assertThat(response.status()).isEqualTo(401);
    }

    @Test
    void codeLinksTheTelegramAccountToTheUser() throws Exception {
        User user = signedIn();
        long telegramId = TELEGRAM_IDS.incrementAndGet();

        links.confirm(issueCode(user), telegramId);

        assertThat(jdbc.queryForObject(
                        "SELECT user_id FROM telegram_account WHERE telegram_id = ?", UUID.class, telegramId))
                .isEqualTo(user.id());
    }

    @Test
    void codeWorksOnlyOnce() throws Exception {
        String code = issueCode(signedIn());
        links.confirm(code, TELEGRAM_IDS.incrementAndGet());

        assertRejectedCode(code, TELEGRAM_IDS.incrementAndGet());
    }

    @Test
    void expiredCodeIsRejected() throws Exception {
        User user = signedIn();
        String code = issueCode(user);
        jdbc.update(
                "UPDATE telegram_link_code SET expires_at = now() - interval '1 second' WHERE user_id = ?", user.id());

        assertRejectedCode(code, TELEGRAM_IDS.incrementAndGet());
    }

    @Test
    void unknownOrEmptyCodeIsRejected() {
        assertRejectedCode("not-a-code", TELEGRAM_IDS.incrementAndGet());
        assertRejectedCode("", TELEGRAM_IDS.incrementAndGet());
        assertRejectedCode(null, TELEGRAM_IDS.incrementAndGet());
    }

    @Test
    void codeWithoutTelegramIdIsRejectedAndStaysUnused() throws Exception {
        User user = signedIn();
        String code = issueCode(user);

        assertRejectedCode(code, null);
        links.confirm(code, TELEGRAM_IDS.incrementAndGet());
    }

    @Test
    void telegramAccountOfAnotherUserCannotBeLinkedAgain() throws Exception {
        long telegramId = TELEGRAM_IDS.incrementAndGet();
        links.confirm(issueCode(signedIn()), telegramId);

        String otherCode = issueCode(signedIn());
        ApiException conflict = catchThrowableOfType(ApiException.class, () -> links.confirm(otherCode, telegramId));
        assertThat(conflict.getStatus()).isEqualTo(409);
        assertThat(conflict.getCode()).isEqualTo(ErrorCode.TELEGRAM_ALREADY_LINKED);
    }

    @Test
    void conflictDoesNotSpendTheCode() throws Exception {
        long taken = TELEGRAM_IDS.incrementAndGet();
        links.confirm(issueCode(signedIn()), taken);
        String code = issueCode(signedIn());

        assertThat(catchThrowableOfType(ApiException.class, () -> links.confirm(code, taken))
                        .getCode())
                .isEqualTo(ErrorCode.TELEGRAM_ALREADY_LINKED);

        links.confirm(code, TELEGRAM_IDS.incrementAndGet());
    }

    @Test
    void noHttpEndpointCanConfirmTheCode() throws Exception {
        User user = signedIn();
        String code = issueCode(user);
        long telegramId = TELEGRAM_IDS.incrementAndGet();
        String body = "{\"code\":\"%s\",\"telegramId\":%d}".formatted(code, telegramId);

        assertThat(post("/api/v1/auth/telegram/link", body, null).status()).isEqualTo(404);
        assertThat(post("/api/v1/auth/telegram/link", body, user.token()).status())
                .isEqualTo(404);

        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM telegram_account WHERE telegram_id = ?", Integer.class, telegramId))
                .isZero();
        links.confirm(code, telegramId);
    }

    @Test
    void passwordIsRequiredAndWrongAttemptsShareTheLoginLock() throws Exception {
        User user = signedIn();

        assertProblem(post(LINK_CODE, "{}", user.token()), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(post(LINK_CODE, password("x".repeat(129)), user.token()), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(
                post("/api/v1/auth/login", credentials(user.email(), "wrong"), null), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(
                post("/api/v1/auth/login", credentials(user.email(), "wrong-horse-battery"), null),
                401,
                ErrorCode.INVALID_CREDENTIALS);
        for (int i = 0; i < 3; i++) {
            assertProblem(post(LINK_CODE, password("wrong"), user.token()), 403, ErrorCode.WRONG_PASSWORD);
        }
        Response locked = post(LINK_CODE, password("wrong"), user.token());
        assertProblem(locked, 429, ErrorCode.LOGIN_LOCKED);
        assertThat(locked.header(HttpHeaders.RETRY_AFTER)).matches("[1-9][0-9]*");
        assertProblem(post(UNLINK, password(PASSWORD), user.token()), 429, ErrorCode.LOGIN_LOCKED);
    }

    @Test
    void newCodeCancelsThePreviousOneAndCanReplaceTheAccount() throws Exception {
        User user = signedIn();
        long previous = TELEGRAM_IDS.incrementAndGet();
        links.confirm(issueCode(user), previous);
        String cancelled = issueCode(user);
        String current = issueCode(user);
        long replacement = TELEGRAM_IDS.incrementAndGet();

        assertRejectedCode(cancelled, replacement);
        links.confirm(current, replacement);
        assertThat(jdbc.queryForObject(
                        "SELECT telegram_id FROM telegram_account WHERE user_id = ?", Long.class, user.id()))
                .isEqualTo(replacement);
    }

    @Test
    void sixthCodeInAnHourIsRateLimitedWithoutCancellingTheFifth() throws Exception {
        User user = signedIn();
        for (int i = 0; i < 4; i++) {
            issueCode(user);
        }
        String fifth = issueCode(user);
        Response limited = post(LINK_CODE, password(PASSWORD), user.token());
        assertProblem(limited, 429, ErrorCode.RATE_LIMIT);
        assertThat(Long.parseLong(limited.header(HttpHeaders.RETRY_AFTER))).isBetween(1L, 3600L);
        links.confirm(fifth, TELEGRAM_IDS.incrementAndGet());

        jdbc.update("""
                UPDATE telegram_link_code SET created_at = now() - interval '61 minutes',
                    expires_at = now() - interval '51 minutes' WHERE user_id = ?
                """, user.id());
        cleanup.deleteOldCodes();
        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM telegram_link_code WHERE user_id = ?", Integer.class, user.id()))
                .isZero();
        issueCode(user);
    }

    @Test
    void unlinkCancelsTheCodeAndDoesNotEndTheSession() throws Exception {
        User user = signedIn();
        long telegramId = TELEGRAM_IDS.incrementAndGet();
        links.confirm(issueCode(user), telegramId);
        String pending = issueCode(user);

        assertProblem(post(UNLINK, password("wrong"), user.token()), 403, ErrorCode.WRONG_PASSWORD);
        assertThat(post(UNLINK, password(PASSWORD), user.token()).status()).isEqualTo(204);
        assertThat(post(UNLINK, password(PASSWORD), user.token()).status()).isEqualTo(204);
        assertRejectedCode(pending, telegramId);
        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM telegram_account WHERE user_id = ?", Integer.class, user.id()))
                .isZero();
        issueCode(user);
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    private void assertRejectedCode(String code, Long telegramId) {
        ApiException error = catchThrowableOfType(ApiException.class, () -> links.confirm(code, telegramId));
        assertThat(error.getStatus()).isEqualTo(401);
        assertThat(error.getCode()).isEqualTo(ErrorCode.INVALID_LINK_CODE);
    }

    private String issueCode(User user) throws IOException, InterruptedException {
        Response response = post(LINK_CODE, password(PASSWORD), user.token());
        assertThat(response.status()).as("code for %s", user.id()).isEqualTo(200);
        return response.read("$.code");
    }

    private User signedIn() throws IOException, InterruptedException {
        String email = "telegram%06d@example.com".formatted(COUNTER.incrementAndGet());
        String credentials = credentials(email, PASSWORD);
        assertThat(post("/api/v1/auth/register", credentials, null).status()).isEqualTo(201);
        Response login = post("/api/v1/auth/login", credentials, null);
        assertThat(login.status()).isEqualTo(200);
        return new User(UUID.fromString(login.read("$.id")), email, login.read("$.accessToken"));
    }

    private static String credentials(String email, String value) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, value);
    }

    private static String password(String value) {
        return "{\"password\":\"%s\"}".formatted(value);
    }

    private Response post(String path, String body, String accessToken) throws IOException, InterruptedException {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body));
        if (accessToken != null) {
            builder.header("Authorization", "Bearer " + accessToken);
        }
        return send(builder.build());
    }

    private static Response send(HttpRequest request) throws IOException, InterruptedException {
        HttpResponse<String> response = HTTP.send(request, HttpResponse.BodyHandlers.ofString());
        return new Response(response.statusCode(), response.headers(), response.body());
    }

    private record User(UUID id, String email, String token) {}

    private record Response(int status, java.net.http.HttpHeaders headers, String body) {

        String header(String name) {
            return headers.firstValue(name).orElse("");
        }

        String contentType() {
            return header(HttpHeaders.CONTENT_TYPE);
        }

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
