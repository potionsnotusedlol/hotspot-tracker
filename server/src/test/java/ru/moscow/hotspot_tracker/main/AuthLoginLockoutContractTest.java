package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.OffsetDateTime;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.http.HttpHeaders;
import org.springframework.jdbc.core.JdbcTemplate;
import ru.moscow.hotspot_tracker.auth.LoginThrottleCleanup;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Temporary login lock over HTTP against a real database (FR-AUTH-06).
 *
 * <p>Contract from the description of PR #74 and {@code LoginThrottleService}: failures are counted per normalized
 * email, registered or not; the attempt that reaches {@code app.auth.lockout.max-attempts} (5) and every attempt while
 * the address is locked, even with the right password, get 429 {@code login_locked} in Problem Details; the lock lasts
 * {@code lock-duration} (15 minutes); a successful login resets the counter, and after the lock expires counting starts
 * again. The lock is checked before the account, so the answer does not reveal whether the address is registered.
 * Concurrent failures for an address seen for the first time are all counted and never end in a server error. Failures
 * of many addresses at once are all answered: counting must not exhaust the database connections.
 *
 * <p>The expiry is simulated by moving {@code login_throttle.locked_until} into the past instead of waiting.
 */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class AuthLoginLockoutContractTest extends AbstractIntegrationTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final String WRONG = "wrong-horse-battery";
    private static final int MAX_ATTEMPTS = 5;
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @Autowired
    LoginThrottleCleanup cleanup;

    @Test
    void cleanupKeepsActiveLocksAndRecentFailures() {
        String expired = newEmail();
        String idle = newEmail();
        String locked = newEmail();
        String recent = newEmail();
        jdbc.update("""
                INSERT INTO login_throttle (email_normalized, updated_at, locked_until) VALUES
                (?, now() - interval '25 hours', now() - interval '1 minute'),
                (?, now() - interval '25 hours', NULL),
                (?, now() - interval '25 hours', now() + interval '1 hour'),
                (?, now() - interval '1 hour', NULL)
                """, expired, idle, locked, recent);

        cleanup.deleteInactiveCounters();

        assertThat(jdbc.queryForList(
                        "SELECT email_normalized FROM login_throttle WHERE email_normalized IN (?, ?, ?, ?)",
                        String.class,
                        expired,
                        idle,
                        locked,
                        recent))
                .containsExactlyInAnyOrder(locked, recent);
    }

    @Test
    void attemptThatReachesTheLimitIsLocked() throws Exception {
        String email = registered();

        for (int i = 1; i < MAX_ATTEMPTS; i++) {
            Response response = login(email, WRONG);
            assertThat(response.status()).as("failure %d", i).isEqualTo(401);
            assertThat(response.retryAfter()).isEmpty();
        }

        Response response = login(email, WRONG);
        assertLocked(response);
        assertThat(Long.parseLong(response.retryAfter())).isBetween(890L, 900L);
    }

    @Test
    void rightPasswordIsRejectedWhileLocked() throws Exception {
        String email = registered();
        lock(email);

        assertLocked(login(email, PASSWORD));
    }

    @Test
    void retryAfterReflectsRemainingLockTime() throws Exception {
        String email = registered();
        lock(email);
        jdbc.update(
                "UPDATE login_throttle SET locked_until = ? WHERE email_normalized = ?",
                OffsetDateTime.now(ZoneOffset.UTC).plusSeconds(30),
                email);

        Response response = login(email, PASSWORD);

        assertLocked(response);
        assertThat(Long.parseLong(response.retryAfter())).isBetween(20L, 30L);
    }

    @Test
    void lockOutlivesTheRequestThatSetIt() throws Exception {
        String email = registered();
        lock(email);

        Integer locked = jdbc.queryForObject(
                "SELECT count(*) FROM login_throttle WHERE email_normalized = ? AND locked_until > now()",
                Integer.class,
                email);
        assertThat(locked).as("stored lock").isEqualTo(1);
    }

    @Test
    void wrongPasswordIsRejectedAsLockedWhileLocked() throws Exception {
        String email = registered();
        lock(email);

        assertLocked(login(email, WRONG));
        assertLocked(login(email, WRONG));
    }

    @Test
    void successfulLoginResetsTheCounter() throws Exception {
        String email = registered();
        for (int i = 1; i < MAX_ATTEMPTS; i++) {
            login(email, WRONG);
        }

        assertThat(login(email, PASSWORD).status()).isEqualTo(200);

        for (int i = 1; i < MAX_ATTEMPTS; i++) {
            assertThat(login(email, WRONG).status())
                    .as("failure %d after reset", i)
                    .isEqualTo(401);
        }
    }

    @Test
    void countingStartsAgainAfterTheLockExpires() throws Exception {
        String email = registered();
        lock(email);

        jdbc.update(
                "UPDATE login_throttle SET locked_until = now() - interval '1 second' WHERE email_normalized = ?",
                email);

        assertThat(login(email, WRONG).status()).isEqualTo(401);
        assertThat(login(email, PASSWORD).status()).isEqualTo(200);
    }

    @Test
    void unknownAddressIsLockedTheSameWayAsARegisteredOne() throws Exception {
        String unknown = newEmail();

        for (int i = 1; i < MAX_ATTEMPTS; i++) {
            Response response = login(unknown, WRONG);
            assertThat(response.status()).as("failure %d", i).isEqualTo(401);
            assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(ErrorCode.INVALID_CREDENTIALS.name());
        }

        assertLocked(login(unknown, WRONG));
    }

    @Test
    void failuresAreCountedForTheNormalizedAddress() throws Exception {
        String email = registered();

        for (int i = 1; i < MAX_ATTEMPTS; i++) {
            login(i % 2 == 0 ? email.toUpperCase(Locale.ROOT) : email, WRONG);
        }

        assertLocked(login(email.toUpperCase(Locale.ROOT), WRONG));
        assertLocked(login(email, PASSWORD));
    }

    @Test
    void concurrentFirstFailuresAreAllCounted() throws Exception {
        String email = registered();
        ExecutorService pool = Executors.newFixedThreadPool(MAX_ATTEMPTS);
        try {
            CountDownLatch start = new CountDownLatch(1);
            List<Future<Integer>> answers = new ArrayList<>();
            for (int i = 0; i < MAX_ATTEMPTS; i++) {
                answers.add(pool.submit(() -> {
                    start.await();
                    return login(email, WRONG).status();
                }));
            }
            start.countDown();
            for (Future<Integer> answer : answers) {
                assertThat(answer.get(30, TimeUnit.SECONDS)).isIn(401, 429);
            }
        } finally {
            pool.shutdownNow();
        }

        assertLocked(login(email, PASSWORD));
    }

    @Test
    void failedLoginsOfManyAddressesAtOnceAreAllAnswered() throws Exception {
        int clients = 30;
        List<String> emails = new ArrayList<>();
        for (int i = 0; i < clients; i++) {
            emails.add(registered());
        }
        ExecutorService pool = Executors.newFixedThreadPool(clients);
        try {
            CountDownLatch start = new CountDownLatch(1);
            List<Future<Integer>> answers = new ArrayList<>();
            for (String email : emails) {
                answers.add(pool.submit(() -> {
                    start.await();
                    return login(email, WRONG).status();
                }));
            }
            start.countDown();
            for (Future<Integer> answer : answers) {
                assertThat(answer.get(20, TimeUnit.SECONDS)).isEqualTo(401);
            }
        } finally {
            pool.shutdownNow();
        }
    }

    @Test
    void lockOfOneAddressDoesNotAffectAnother() throws Exception {
        String locked = registered();
        String other = registered();
        lock(locked);

        assertThat(login(other, PASSWORD).status()).isEqualTo(200);
    }

    private void lock(String email) throws IOException, InterruptedException {
        for (int i = 1; i <= MAX_ATTEMPTS; i++) {
            login(email, WRONG);
        }
    }

    private static void assertLocked(Response response) {
        assertThat(response.status()).isEqualTo(429);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.retryAfter()).matches("[1-9][0-9]*");
        assertThat(response.<Integer>read("$.status")).isEqualTo(429);
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(ErrorCode.LOGIN_LOCKED.name());
        assertThat(response.body()).doesNotContain(PASSWORD).doesNotContain(WRONG);
    }

    private String registered() throws IOException, InterruptedException {
        String email = newEmail();
        assertThat(post("/api/v1/auth/register", credentials(email, PASSWORD)).status())
                .as("registration of %s", email)
                .isEqualTo(201);
        return email;
    }

    private Response login(String email, String password) throws IOException, InterruptedException {
        return post("/api/v1/auth/login", credentials(email, password));
    }

    private Response post(String path, String body) throws IOException, InterruptedException {
        HttpRequest request = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build();
        HttpResponse<String> response = HTTP.send(request, HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.headers().firstValue(HttpHeaders.RETRY_AFTER).orElse(""),
                response.body());
    }

    private static String newEmail() {
        return "lockout%06d@example.com".formatted(COUNTER.incrementAndGet());
    }

    private static String credentials(String email, String password) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, password);
    }

    private record Response(int status, String contentType, String retryAfter, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
