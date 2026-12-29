package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.mockito.Mockito;
import org.mockito.invocation.Invocation;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.beans.factory.annotation.Qualifier;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.core.task.TaskExecutor;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.mail.MailSendException;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import ru.moscow.hotspot_tracker.auth.EmailSender;
import ru.moscow.hotspot_tracker.auth.TelegramLinkService;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Email confirmation and password reset over HTTP against a real database (FR-AUTH-07).
 *
 * <p>Contract from the description of PR #77 and {@code EmailSender}: registration stores the address as not confirmed
 * and mails a one-time confirmation token valid for 24 hours; only the SHA-256 of a token is stored;
 * {@code POST /api/v1/auth/email/verify} confirms the address (204), a used, empty, unknown or expired token is 400
 * {@code invalid_email_token}; {@code POST /api/v1/auth/password/forgot} answers 204 for any supplied address,
 * but sends a one-hour token only for an existing enabled account, at most three times per hour. A new token
 * cancels older unused ones. {@code POST /api/v1/auth/password/reset} sets a new password of 12 to 128
 * characters (204), confirms the address and stops old access tokens. Tokens are not logged. Login does not
 * require a confirmed address unless {@code app.auth.email.require-verification} is on (off by default).
 *
 * <p>Ending the old sessions after a reset (refresh tokens too) follows NFR-SEC-01 (OWASP ASVS level 2, V3.3.3).
 *
 * <p>Mail is captured by replacing {@link EmailSender}; the token is the text of the message.
 */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
@ExtendWith(OutputCaptureExtension.class)
class AccountRecoveryContractTest extends AbstractIntegrationTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final String NEW_PASSWORD = "brand-new-horse-battery";
    private static final String WRONG_PASSWORD = "incorrect-horse-battery";
    private static final String CONFIRM = "confirm-email";
    private static final String RESET = "reset-password";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @Autowired
    @Qualifier("authMailExecutor")
    TaskExecutor mailWorker;

    @Autowired
    StringRedisTemplate redis;

    @Autowired
    TelegramLinkService telegram;

    @MockitoBean
    EmailSender mail;

    @BeforeEach
    @AfterEach
    void clearRecoveryLimitsInTheTestContainer() {
        var keys = redis.keys("auth:recovery:ip:*");
        if (keys != null && !keys.isEmpty()) {
            redis.delete(keys);
        }
    }

    @Test
    void registrationStoresTheAddressAsNotConfirmedAndMailsAToken() throws Exception {
        String email = registered();

        assertThat(emailVerified(email)).isFalse();
        String token = lastMail(email, CONFIRM);
        assertThat(token).isNotBlank();
        assertThat(jdbc.queryForList(
                        "SELECT t.token_hash FROM email_token t JOIN app_user u ON u.id = t.user_id WHERE u.email = ?",
                        String.class,
                        email))
                .hasSize(1)
                .allSatisfy(hash -> assertThat(hash).hasSize(64).doesNotContain(token));
    }

    @Test
    void confirmationTokenConfirmsTheAddressOnce() throws Exception {
        String email = registered();
        String token = lastMail(email, CONFIRM);

        assertThat(post("/api/v1/auth/email/verify", tokenBody(token)).status()).isEqualTo(204);
        assertThat(emailVerified(email)).isTrue();
        assertProblem(post("/api/v1/auth/email/verify", tokenBody(token)), 400, ErrorCode.INVALID_EMAIL_TOKEN);
    }

    @Test
    void unknownOrEmptyConfirmationTokenIsRejected() throws Exception {
        assertProblem(
                post("/api/v1/auth/email/verify", tokenBody("no-such-token")), 400, ErrorCode.INVALID_EMAIL_TOKEN);
        assertProblem(post("/api/v1/auth/email/verify", tokenBody("")), 400, ErrorCode.INVALID_EMAIL_TOKEN);
    }

    @Test
    void missingOrOversizedRecoveryFieldsAreRejected() throws Exception {
        assertProblem(post("/api/v1/auth/email/verify", "{}"), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(post("/api/v1/auth/email/verify", tokenBody("t".repeat(129))), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(post("/api/v1/auth/password/forgot", "{}"), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(
                post("/api/v1/auth/password/forgot", emailBody("a".repeat(255))), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(
                post("/api/v1/auth/password/reset", resetBody("t".repeat(129), NEW_PASSWORD)),
                400,
                ErrorCode.VALIDATION_FAILED);
    }

    @Test
    void expiredConfirmationTokenIsRejected() throws Exception {
        String email = registered();
        String token = lastMail(email, CONFIRM);
        expireTokensOf(email);

        assertProblem(post("/api/v1/auth/email/verify", tokenBody(token)), 400, ErrorCode.INVALID_EMAIL_TOKEN);
        assertThat(emailVerified(email)).isFalse();
    }

    @Test
    void loginDoesNotRequireConfirmationByDefault() throws Exception {
        String email = registered();

        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
    }

    @Test
    void forgotPasswordAnswersTheSameForKnownUnknownAndEmptyAddresses() throws Exception {
        String known = registered();
        String unknown = newEmail();

        assertThat(post("/api/v1/auth/password/forgot", emailBody(known)).status())
                .isEqualTo(204);
        assertThat(post("/api/v1/auth/password/forgot", emailBody(unknown)).status())
                .isEqualTo(204);
        assertThat(post("/api/v1/auth/password/forgot", emailBody("")).status()).isEqualTo(204);

        assertThat(lastMail(known, RESET)).isNotBlank();
        assertThat(mailsTo(unknown)).isEmpty();
    }

    @Test
    void disabledAccountGetsNoResetMail() throws Exception {
        String email = registered();
        jdbc.update("UPDATE app_user SET enabled = false WHERE email = ?", email);

        assertThat(post("/api/v1/auth/password/forgot", emailBody(email)).status())
                .isEqualTo(204);
        assertThat(mailsTo(email)).noneMatch(invocation -> RESET.equals(invocation.getArgument(1)));
    }

    @Test
    void resetSetsTheNewPasswordOnce() throws Exception {
        String email = registered();
        expireTokensOf(email);
        assertThat(emailVerified(email)).isFalse();
        String token = resetToken(email);

        assertThat(post("/api/v1/auth/password/reset", resetBody(token, NEW_PASSWORD))
                        .status())
                .isEqualTo(204);

        assertThat(emailVerified(email)).isTrue();
        assertThat(login(email, PASSWORD).status()).isEqualTo(401);
        assertThat(login(email, NEW_PASSWORD).status()).isEqualTo(200);
        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(token, "yet-another-horse-battery")),
                400,
                ErrorCode.INVALID_EMAIL_TOKEN);
    }

    @Test
    void resetRejectsAPasswordOutsideTheLengthRules() throws Exception {
        String email = registered();
        String token = resetToken(email);

        assertProblem(post("/api/v1/auth/password/reset", resetBody(token, "short")), 400, ErrorCode.VALIDATION_FAILED);
        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(token, "p".repeat(129))),
                400,
                ErrorCode.VALIDATION_FAILED);
        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
        assertThat(post("/api/v1/auth/password/reset", resetBody(token, NEW_PASSWORD))
                        .status())
                .isEqualTo(204);
    }

    @Test
    void expiredResetTokenIsRejected() throws Exception {
        String email = registered();
        String token = resetToken(email);
        expireTokensOf(email);

        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(token, NEW_PASSWORD)),
                400,
                ErrorCode.INVALID_EMAIL_TOKEN);
        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
    }

    @Test
    void confirmationTokenCannotResetThePassword() throws Exception {
        String email = registered();
        String confirmation = lastMail(email, CONFIRM);

        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(confirmation, NEW_PASSWORD)),
                400,
                ErrorCode.INVALID_EMAIL_TOKEN);
        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
    }

    @Test
    void previouslyIssuedTokensCannotChangeADisabledAccount() throws Exception {
        String email = registered();
        String reset = resetToken(email);
        String confirmation = lastMail(email, CONFIRM);
        jdbc.update("UPDATE app_user SET enabled = false WHERE email = ?", email);

        assertProblem(post("/api/v1/auth/email/verify", tokenBody(confirmation)), 400, ErrorCode.INVALID_EMAIL_TOKEN);
        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(reset, NEW_PASSWORD)),
                400,
                ErrorCode.INVALID_EMAIL_TOKEN);
        assertThat(emailVerified(email)).isFalse();
    }

    @Test
    void resetStopsOldAccessTokens() throws Exception {
        String email = registered();
        String access = login(email, PASSWORD).read("$.accessToken");

        post("/api/v1/auth/password/reset", resetBody(resetToken(email), NEW_PASSWORD));

        assertThat(get("/api/v1/auth/me", access).status()).isEqualTo(401);
    }

    @Test
    void resetEndsOldSessions() throws Exception {
        String email = registered();
        String refresh = login(email, PASSWORD).read("$.refreshToken");

        post("/api/v1/auth/password/reset", resetBody(resetToken(email), NEW_PASSWORD));

        assertThat(post("/api/v1/auth/refresh", "{\"refreshToken\":\"%s\"}".formatted(refresh))
                        .status())
                .as("refresh token issued before the reset")
                .isEqualTo(401);
    }

    @Test
    void resetClearsLockoutAndTelegramAndWritesASafeAuditEntry() throws Exception {
        String email = registered();
        Response login = login(email, PASSWORD);
        assertThat(login.status()).isEqualTo(200);
        UUID userId = UUID.fromString(login.read("$.id"));
        telegram.confirm(telegram.issue(userId, PASSWORD).code(), 42_070_077L);
        String pending = telegram.issue(userId, PASSWORD).code();
        String reset = resetToken(email);
        for (int attempt = 1; attempt < 5; attempt++) {
            assertThat(login(email, WRONG_PASSWORD).status()).isEqualTo(401);
        }
        assertProblem(login(email, WRONG_PASSWORD), 429, ErrorCode.LOGIN_LOCKED);

        assertThat(post("/api/v1/auth/password/reset", resetBody(reset, NEW_PASSWORD))
                        .status())
                .isEqualTo(204);

        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM login_throttle WHERE email_normalized = ?", Integer.class, email))
                .isZero();
        assertThat(jdbc.queryForObject(
                        "SELECT count(*) FROM telegram_account WHERE user_id = ?", Integer.class, userId))
                .isZero();
        assertThatThrownBy(() -> telegram.confirm(pending, 42_070_078L))
                .isInstanceOfSatisfying(
                        ApiException.class,
                        error -> assertThat(error.getCode()).isEqualTo(ErrorCode.INVALID_LINK_CODE));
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
        assertThat(jdbc.queryForList(
                        "SELECT target_type, target_id, details::text AS details FROM audit_log"
                                + " WHERE action = 'PASSWORD_RESET' AND actor_id = ?",
                        userId))
                .singleElement()
                .satisfies(event -> {
                    assertThat(event.get("target_type")).isEqualTo("USER");
                    assertThat(event.get("target_id")).isEqualTo(userId.toString());
                    assertThat(event.get("details")).isEqualTo("{}");
                });
        assertThat(login(email, NEW_PASSWORD).status()).isEqualTo(200);
    }

    @ParameterizedTest
    @CsvSource({
        "/api/v1/auth/email/verify, 30, 900",
        "/api/v1/auth/password/forgot, 10, 3600",
        "/api/v1/auth/password/reset, 30, 900"
    })
    void recoveryLimitCountsInvalidBodiesAndReturnsRetryAfter(String path, int limit, long seconds) throws Exception {
        for (int attempt = 0; attempt < limit; attempt++) {
            assertThat(post(path, "{}").status()).isEqualTo(400);
        }

        Response limited = post(path, "{}");
        assertProblem(limited, 429, ErrorCode.RATE_LIMIT);
        assertThat(Long.parseLong(limited.retryAfter())).isBetween(1L, seconds);
    }

    @Test
    void expiredRequestsLeaveTheSlidingWindowBeforeTheKeyExpires() throws Exception {
        String path = "/api/v1/auth/password/forgot";
        assertThat(post(path, "{}").status()).isEqualTo(400);
        var keys = redis.keys("auth:recovery:ip:forgot:*");
        assertThat(keys).hasSize(1);
        String key = keys.iterator().next();
        for (int index = 0; index < 10; index++) {
            redis.opsForZSet().add(key, "old-" + index, index);
        }

        assertThat(post(path, "{}").status()).isEqualTo(400);
        assertThat(redis.opsForZSet().zCard(key)).isEqualTo(2);
    }

    @Test
    void newResetTokenCancelsTheOlderOne() throws Exception {
        String email = registered();
        String older = resetToken(email);
        String newer = resetToken(email);

        assertProblem(
                post("/api/v1/auth/password/reset", resetBody(older, NEW_PASSWORD)),
                400,
                ErrorCode.INVALID_EMAIL_TOKEN);
        assertThat(post("/api/v1/auth/password/reset", resetBody(newer, NEW_PASSWORD))
                        .status())
                .isEqualTo(204);
    }

    @Test
    void atMostThreeResetMailsPerHour() throws Exception {
        String email = registered();

        for (int i = 1; i <= 4; i++) {
            assertThat(post("/api/v1/auth/password/forgot", emailBody(email)).status())
                    .as("request %d", i)
                    .isEqualTo(204);
        }

        assertThat(mailsTo(email))
                .filteredOn(invocation -> RESET.equals(invocation.getArgument(1)))
                .hasSize(3);
    }

    @Test
    void resetLimitDoesNotBlockTheLastToken() throws Exception {
        String email = registered();
        for (int i = 1; i <= 3; i++) {
            post("/api/v1/auth/password/forgot", emailBody(email));
        }
        String last = lastMail(email, RESET);

        post("/api/v1/auth/password/forgot", emailBody(email));

        assertThat(post("/api/v1/auth/password/reset", resetBody(last, NEW_PASSWORD))
                        .status())
                .isEqualTo(204);
    }

    @Test
    void tokensAreNotLogged(CapturedOutput output) throws Exception {
        String email = registered();
        String confirmation = lastMail(email, CONFIRM);
        String reset = resetToken(email);

        assertThat(output.getAll()).doesNotContain(confirmation).doesNotContain(reset);
    }

    @Test
    void smtpFailureDoesNotChangeHttpResponsesOrLogTheException(CapturedOutput output) throws Exception {
        String email = newEmail();
        Mockito.doThrow(new MailSendException("private-smtp-detail"))
                .when(mail)
                .send(Mockito.eq(email), Mockito.anyString(), Mockito.anyString());

        assertThat(post("/api/v1/auth/register", credentials(email, PASSWORD)).status())
                .isEqualTo(201);
        assertThat(post("/api/v1/auth/password/forgot", emailBody(email)).status())
                .isEqualTo(204);
        assertThat(post("/api/v1/auth/password/forgot", emailBody(newEmail())).status())
                .isEqualTo(204);
        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
        assertThat(output.getAll()).contains("account recovery mail job failed").doesNotContain("private-smtp-detail");
    }

    private String resetToken(String email) throws IOException, InterruptedException {
        assertThat(post("/api/v1/auth/password/forgot", emailBody(email)).status())
                .isEqualTo(204);
        return lastMail(email, RESET);
    }

    private void expireTokensOf(String email) {
        jdbc.update(
                "UPDATE email_token SET expires_at = now() - interval '1 second'"
                        + " WHERE user_id = (SELECT id FROM app_user WHERE email = ?)",
                email);
    }

    private boolean emailVerified(String email) {
        return Boolean.TRUE.equals(
                jdbc.queryForObject("SELECT email_verified FROM app_user WHERE email = ?", Boolean.class, email));
    }

    private List<Invocation> mailsTo(String email) {
        return Mockito.mockingDetails(mail).getInvocations().stream()
                .filter(invocation -> invocation.getMethod().getName().equals("send"))
                .filter(invocation -> email.equals(invocation.getArgument(0)))
                .toList();
    }

    private String lastMail(String email, String subject) {
        List<Invocation> mails = mailsTo(email).stream()
                .filter(invocation -> subject.equals(invocation.getArgument(1)))
                .toList();
        assertThat(mails).as("%s mail to %s", subject, email).isNotEmpty();
        return mails.getLast().getArgument(2);
    }

    private static void assertProblem(Response response, int status, ErrorCode code) {
        assertThat(response.status()).isEqualTo(status);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(code.name());
    }

    private String registered() throws IOException, InterruptedException {
        String email = newEmail();
        assertThat(post("/api/v1/auth/register", credentials(email, PASSWORD)).status())
                .isEqualTo(201);
        return email;
    }

    private Response login(String email, String password) throws IOException, InterruptedException {
        return post("/api/v1/auth/login", credentials(email, password));
    }

    private static String newEmail() {
        return "recovery%06d@example.com".formatted(COUNTER.incrementAndGet());
    }

    private static String credentials(String email, String password) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, password);
    }

    private static String tokenBody(String token) {
        return "{\"token\":\"%s\"}".formatted(token);
    }

    private static String emailBody(String email) {
        return "{\"email\":\"%s\"}".formatted(email);
    }

    private static String resetBody(String token, String password) {
        return "{\"token\":\"%s\",\"password\":\"%s\"}".formatted(token, password);
    }

    private Response post(String path, String body) throws IOException, InterruptedException {
        Response response = send(HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build());
        if ("/api/v1/auth/register".equals(path) || "/api/v1/auth/password/forgot".equals(path)) {
            // The first marker follows request processing; the second follows its after-commit delivery job.
            CompletableFuture.runAsync(() -> {}, mailWorker)
                    .orTimeout(10, TimeUnit.SECONDS)
                    .join();
            CompletableFuture.runAsync(() -> {}, mailWorker)
                    .orTimeout(10, TimeUnit.SECONDS)
                    .join();
        }
        return response;
    }

    private Response get(String path, String accessToken) throws IOException, InterruptedException {
        return send(HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Authorization", "Bearer " + accessToken)
                .GET()
                .build());
    }

    private static Response send(HttpRequest request) throws IOException, InterruptedException {
        HttpResponse<String> response = HTTP.send(request, HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.body(),
                response.headers().firstValue("Retry-After").orElse(""));
    }

    private record Response(int status, String contentType, String body, String retryAfter) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
