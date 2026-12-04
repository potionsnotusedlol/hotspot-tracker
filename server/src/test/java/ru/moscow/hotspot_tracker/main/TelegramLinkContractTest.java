package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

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
import org.springframework.context.annotation.Import;
import org.springframework.jdbc.core.JdbcTemplate;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Linking a Telegram account with a one-time code over HTTP against a real database (FR-AUTH-05).
 *
 * <p>Contract from the description of PR #76: {@code POST /api/v1/auth/telegram/code} gives a signed-in user an
 * 8-character code valid for 10 minutes ({@code code}, {@code expiresIn}), and only its SHA-256 is stored;
 * {@code POST /api/v1/auth/telegram/link} with the code and {@code telegramId} answers 204; a used, empty, unknown or
 * expired code is 401 {@code invalid_link_code}; a Telegram ID already linked to another user is 409
 * {@code telegram_already_linked}; issuing a code without an access token is 401. Only the bot may link: it sends
 * the shared secret {@code TELEGRAM_BOT_TOKEN} ({@code app.telegram.bot-token}) in {@code X-Bot-Token}, and a missing or
 * different secret is 401 {@code telegram_bot_unauthorized}.
 *
 * <p>The expiry is simulated by moving {@code telegram_link_code.expires_at} into the past.
 */
@Import(TestcontainersConfiguration.class)
@SpringBootTest(
        webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT,
        properties = "app.telegram.bot-token=" + TelegramLinkContractTest.BOT_TOKEN)
class TelegramLinkContractTest {

    static final String BOT_TOKEN = "test-bot-secret";

    private static final String PASSWORD = "correct-horse-battery";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final AtomicLong TELEGRAM_IDS = new AtomicLong(System.nanoTime() % 1_000_000_000L * 1000);
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @Test
    void signedInUserGetsAnEightCharacterCodeForTenMinutes() throws Exception {
        Response response = post("/api/v1/auth/telegram/code", "", signedIn().token());

        assertThat(response.status()).isEqualTo(200);
        assertThat(response.<String>read("$.code")).matches("[A-Z0-9]{8}");
        assertThat(response.<Integer>read("$.expiresIn")).isEqualTo(600);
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
        Response response = post("/api/v1/auth/telegram/code", "", null);

        assertThat(response.status()).isEqualTo(401);
    }

    @Test
    void codeLinksTheTelegramAccountToTheUser() throws Exception {
        User user = signedIn();
        long telegramId = TELEGRAM_IDS.incrementAndGet();

        Response response = link(issueCode(user), telegramId);

        assertThat(response.status()).isEqualTo(204);
        assertThat(jdbc.queryForObject(
                        "SELECT user_id FROM telegram_account WHERE telegram_id = ?", UUID.class, telegramId))
                .isEqualTo(user.id());
    }

    @Test
    void codeWorksOnlyOnce() throws Exception {
        String code = issueCode(signedIn());
        link(code, TELEGRAM_IDS.incrementAndGet());

        assertProblem(link(code, TELEGRAM_IDS.incrementAndGet()), 401, ErrorCode.INVALID_LINK_CODE);
    }

    @Test
    void expiredCodeIsRejected() throws Exception {
        User user = signedIn();
        String code = issueCode(user);
        jdbc.update(
                "UPDATE telegram_link_code SET expires_at = now() - interval '1 second' WHERE user_id = ?", user.id());

        assertProblem(link(code, TELEGRAM_IDS.incrementAndGet()), 401, ErrorCode.INVALID_LINK_CODE);
    }

    @Test
    void unknownOrEmptyCodeIsRejected() throws Exception {
        assertProblem(link("ZZZZZZZZ", TELEGRAM_IDS.incrementAndGet()), 401, ErrorCode.INVALID_LINK_CODE);
        assertProblem(link("", TELEGRAM_IDS.incrementAndGet()), 401, ErrorCode.INVALID_LINK_CODE);
        assertProblem(
                linkAsBot("{\"telegramId\":" + TELEGRAM_IDS.incrementAndGet() + "}", BOT_TOKEN),
                401,
                ErrorCode.INVALID_LINK_CODE);
    }

    @Test
    void codeWithoutTelegramIdIsRejectedAndStaysUnused() throws Exception {
        User user = signedIn();
        String code = issueCode(user);

        assertProblem(
                linkAsBot("{\"code\":\"" + code + "\"}", BOT_TOKEN),
                401,
                ErrorCode.INVALID_LINK_CODE);
        assertThat(link(code, TELEGRAM_IDS.incrementAndGet()).status()).isEqualTo(204);
    }

    @Test
    void telegramAccountOfAnotherUserCannotBeLinkedAgain() throws Exception {
        long telegramId = TELEGRAM_IDS.incrementAndGet();
        link(issueCode(signedIn()), telegramId);

        assertProblem(link(issueCode(signedIn()), telegramId), 409, ErrorCode.TELEGRAM_ALREADY_LINKED);
    }

    @Test
    void conflictDoesNotSpendTheCode() throws Exception {
        long taken = TELEGRAM_IDS.incrementAndGet();
        link(issueCode(signedIn()), taken);
        String code = issueCode(signedIn());

        link(code, taken);

        assertThat(link(code, TELEGRAM_IDS.incrementAndGet()).status()).isEqualTo(204);
    }

    @Test
    void linkWithoutTheBotSecretIsRejectedAndTheCodeStaysUnused() throws Exception {
        User user = signedIn();
        String code = issueCode(user);
        long telegramId = TELEGRAM_IDS.incrementAndGet();
        String body = "{\"code\":\"%s\",\"telegramId\":%d}".formatted(code, telegramId);

        assertProblem(linkAsBot(body, null), 401, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED);
        assertProblem(linkAsBot(body, "wrong-secret"), 401, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED);
        assertProblem(linkAsBot(body, BOT_TOKEN + "x"), 401, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED);

        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM telegram_account WHERE telegram_id = ?", Integer.class, telegramId))
                .isZero();
        assertThat(link(code, telegramId).status()).isEqualTo(204);
    }

    @Test
    void userAccessTokenDoesNotReplaceTheBotSecret() throws Exception {
        User user = signedIn();
        String body = "{\"code\":\"%s\",\"telegramId\":%d}".formatted(issueCode(user), TELEGRAM_IDS.incrementAndGet());

        assertProblem(post("/api/v1/auth/telegram/link", body, user.token()), 401, ErrorCode.TELEGRAM_BOT_UNAUTHORIZED);
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    private String issueCode(User user) throws IOException, InterruptedException {
        Response response = post("/api/v1/auth/telegram/code", "", user.token());
        assertThat(response.status()).as("code for %s", user.id()).isEqualTo(200);
        return response.read("$.code");
    }

    private Response link(String code, long telegramId) throws IOException, InterruptedException {
        return linkAsBot("{\"code\":\"%s\",\"telegramId\":%d}".formatted(code, telegramId), BOT_TOKEN);
    }

    private Response linkAsBot(String body, String botToken) throws IOException, InterruptedException {
        HttpRequest.Builder builder = HttpRequest.newBuilder(
                        URI.create("http://localhost:" + port + "/api/v1/auth/telegram/link"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body));
        if (botToken != null) {
            builder.header("X-Bot-Token", botToken);
        }
        return send(builder.build());
    }

    private User signedIn() throws IOException, InterruptedException {
        String email = "telegram%06d@example.com".formatted(COUNTER.incrementAndGet());
        String credentials = "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, PASSWORD);
        assertThat(post("/api/v1/auth/register", credentials, null).status()).isEqualTo(201);
        Response login = post("/api/v1/auth/login", credentials, null);
        assertThat(login.status()).isEqualTo(200);
        return new User(UUID.fromString(login.read("$.id")), login.read("$.accessToken"));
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
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.body());
    }

    private record User(UUID id, String token) {}

    private record Response(int status, String contentType, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
