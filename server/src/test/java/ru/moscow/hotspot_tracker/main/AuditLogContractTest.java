package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.Mockito.doAnswer;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.test.context.bean.override.mockito.MockitoSpyBean;
import ru.moscow.hotspot_tracker.auth.Argon2PasswordHasher;

/**
 * Audit journal over HTTP against a real database (FR-AUTH-08).
 *
 * <p>Contract from the description of PR #75 and {@code AuditService}: a password login records {@code LOGIN} for the
 * user; a role change by an administrator records {@code ROLE_CHANGED} for the target user with the actor and the old
 * and new role; passwords and tokens never reach the journal; {@code GET /api/v1/admin/audit} is for ADMIN only (403
 * for other roles, 401 without a token) and returns a page ({@code content, page, size, totalElements, totalPages},
 * {@code page} from 0 and {@code size} 20 by default, at most 100), newest first.
 */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class AuditLogContractTest extends AbstractIntegrationTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @Autowired
    JdbcTemplate jdbc;

    @MockitoSpyBean
    Argon2PasswordHasher passwordHasher;

    @Test
    void passwordLoginIsRecorded() throws Exception {
        User user = registered("USER");

        Response login = login(user.email());

        assertThat(login.status()).isEqualTo(200);
        assertThat(eventsFor(user.id(), "LOGIN"))
                .isNotEmpty()
                .allSatisfy(event ->
                        assertThat(event.get("actorId")).isEqualTo(user.id().toString()));
    }

    @Test
    void failedLoginIsNotRecordedAsALogin() throws Exception {
        User user = registered("USER");
        int before = eventsFor(user.id(), "LOGIN").size();

        post("/api/v1/auth/login", credentials(user.email(), "wrong-horse-battery"), null);

        assertThat(eventsFor(user.id(), "LOGIN")).hasSize(before);
    }

    @Test
    void lockAcquiredDuringPasswordCheckDoesNotRecordASuccessfulLogin() throws Exception {
        User user = registered("USER");
        String hash = jdbc.queryForObject("SELECT password_hash FROM app_user WHERE id = ?", String.class, user.id());
        doAnswer(invocation -> {
                    Object verified = invocation.callRealMethod();
                    // The initial lock check has already passed; simulate a concurrent failure taking the lock.
                    jdbc.update("""
                            INSERT INTO login_throttle (email_normalized, locked_until)
                            VALUES (?, now() + interval '15 minutes')
                            """, user.email());
                    return verified;
                })
                .when(passwordHasher)
                .matches(PASSWORD, hash);

        Response response = login(user.email());

        assertThat(response.status()).isEqualTo(429);
        assertThat(response.<String>read("$.type")).isEqualTo("/problems/login-locked");
        assertThat(eventsFor(user.id(), "LOGIN")).isEmpty();
    }

    @Test
    void roleChangeIsRecordedWithTheActorAndBothRoles() throws Exception {
        User admin = registered("ADMIN");
        User target = registered("USER");

        Response change =
                send("PATCH", "/api/v1/admin/users/" + target.id() + "/role", "{\"role\":\"ANALYST\"}", token(admin));

        assertThat(change.status()).isEqualTo(200);
        assertThat(eventsFor(target.id(), "ROLE_CHANGED")).singleElement().satisfies(event -> {
            assertThat(event.get("actorId")).isEqualTo(admin.id().toString());
            assertThat(String.valueOf(event.get("detail"))).contains("USER").contains("ANALYST");
        });
    }

    @Test
    void rejectedRoleChangeIsNotRecorded() throws Exception {
        User admin = registered("ADMIN");
        User target = registered("USER");

        send("PATCH", "/api/v1/admin/users/" + target.id() + "/role", "{\"role\":\"ROOT\"}", token(admin));

        assertThat(eventsFor(target.id(), "ROLE_CHANGED")).isEmpty();
    }

    @Test
    void journalHoldsNoPasswordsOrTokens() throws Exception {
        User user = registered("USER");
        Response login = login(user.email());
        String access = login.read("$.accessToken");
        String refresh = login.read("$.refreshToken");

        List<String> details = jdbc.queryForList("SELECT coalesce(detail, '') FROM audit_log", String.class);

        assertThat(details)
                .noneMatch(detail -> detail.contains(PASSWORD) || detail.contains(access) || detail.contains(refresh));
    }

    @Test
    void onlyAnAdministratorReadsTheJournal() throws Exception {
        assertThat(send("GET", "/api/v1/admin/audit", null, null).status()).isEqualTo(401);
        assertThat(send("GET", "/api/v1/admin/audit", null, token(registered("USER")))
                        .status())
                .isEqualTo(403);
        assertThat(send("GET", "/api/v1/admin/audit", null, token(registered("ANALYST")))
                        .status())
                .isEqualTo(403);
        assertThat(send("GET", "/api/v1/admin/audit", null, token(registered("ADMIN")))
                        .status())
                .isEqualTo(200);
    }

    @ParameterizedTest
    @ValueSource(strings = {"page", "size"})
    void nonNumericPagingParameterReturnsAValidationProblem(String parameter) throws Exception {
        String admin = token(registered("ADMIN"));

        Response response = send("GET", "/api/v1/admin/audit?" + parameter + "=abc", null, admin);

        assertThat(response.status()).isEqualTo(400);
        assertThat(response.<String>read("$.type")).isEqualTo("/problems/validation-failed");
        assertThat(response.<Map<String, String>>read("$.errors")).containsKey(parameter);
    }

    @Test
    void journalIsAPageOfTwentyByDefault() throws Exception {
        Response journal = send("GET", "/api/v1/admin/audit", null, token(registered("ADMIN")));

        assertThat(journal.status()).isEqualTo(200);
        assertThat(journal.<Integer>read("$.page")).isZero();
        assertThat(journal.<Integer>read("$.size")).isEqualTo(20);
        assertThat(journal.<List<Object>>read("$.content")).hasSizeLessThanOrEqualTo(20);
        long total = journal.<Number>read("$.totalElements").longValue();
        assertThat(total).isPositive();
        assertThat(journal.<Integer>read("$.totalPages")).isEqualTo((int) ((total + 19) / 20));
    }

    @Test
    void journalShowsTheNewestEventsFirst() throws Exception {
        User user = registered("USER");
        login(user.email());

        Response journal = send("GET", "/api/v1/admin/audit?size=100", null, token(registered("ADMIN")));
        List<String> raw = journal.read("$.content[*].createdAt");
        List<Instant> times = raw.stream().map(Instant::parse).toList();

        assertThat(times).isNotEmpty().isSortedAccordingTo((a, b) -> b.compareTo(a));
        assertThat(journal.<String>read("$.content[0].action")).isEqualTo("LOGIN");
    }

    @Test
    void pagesDoNotOverlap() throws Exception {
        String admin = token(registered("ADMIN"));
        registered("USER");
        login(registered("USER").email());
        login(registered("USER").email());

        List<String> first =
                send("GET", "/api/v1/admin/audit?page=0&size=2", null, admin).read("$.content[*].id");
        List<String> second =
                send("GET", "/api/v1/admin/audit?page=1&size=2", null, admin).read("$.content[*].id");

        assertThat(first).hasSize(2);
        assertThat(second).hasSize(2).doesNotContainAnyElementsOf(first);
    }

    @Test
    void eventsWithTheSameTimestampAreOrderedByIdAcrossPages() throws Exception {
        String admin = token(registered("ADMIN"));
        UUID lower = UUID.randomUUID();
        UUID higher = UUID.randomUUID();
        List<String> sorted =
                List.of(lower.toString(), higher.toString()).stream().sorted().toList();
        jdbc.update("""
                INSERT INTO audit_log (id, action, created_at) VALUES
                (?, 'LOGIN', now() + interval '1 day'),
                (?, 'LOGIN', now() + interval '1 day')
                """, lower, higher);
        try {
            Response first = send("GET", "/api/v1/admin/audit?page=0&size=1", null, admin);
            Response second = send("GET", "/api/v1/admin/audit?page=1&size=1", null, admin);
            assertThat(first.<String>read("$.content[0].id")).isEqualTo(sorted.getLast());
            assertThat(second.<String>read("$.content[0].id")).isEqualTo(sorted.getFirst());
        } finally {
            jdbc.update("DELETE FROM audit_log WHERE id IN (?, ?)", lower, higher);
        }
    }

    @ParameterizedTest
    @CsvSource({"page, -1", "size, 0", "size, 101"})
    void outOfRangePagingParameterReturnsAValidationProblem(String parameter, int value) throws Exception {
        String admin = token(registered("ADMIN"));
        Response response = send("GET", "/api/v1/admin/audit?" + parameter + "=" + value, null, admin);

        assertThat(response.status()).isEqualTo(400);
        assertThat(response.<String>read("$.type")).isEqualTo("/problems/validation-failed");
        assertThat(response.<Map<String, String>>read("$.errors")).containsKey(parameter);
    }

    /** Events of one target user among the latest 100, read through the journal endpoint as an administrator. */
    private List<Map<String, Object>> eventsFor(UUID target, String action) throws IOException, InterruptedException {
        Response journal = send("GET", "/api/v1/admin/audit?size=100", null, token(registered("ADMIN")));
        assertThat(journal.status()).isEqualTo(200);
        String filter = "$.content[?(@.targetId == '%s' && @.action == '%s')]".formatted(target, action);
        return JsonPath.read(journal.body(), filter);
    }

    private User registered(String role) throws IOException, InterruptedException {
        String email = "audit%06d@example.com".formatted(COUNTER.incrementAndGet());
        Response register = post("/api/v1/auth/register", credentials(email, PASSWORD), null);
        assertThat(register.status()).isEqualTo(201);
        if (!"USER".equals(role)) {
            jdbc.update("UPDATE app_user SET role = ? WHERE email = ?", role, email);
        }
        return new User(UUID.fromString(register.read("$.id")), email);
    }

    private String token(User user) throws IOException, InterruptedException {
        return login(user.email()).read("$.accessToken");
    }

    private Response login(String email) throws IOException, InterruptedException {
        return post("/api/v1/auth/login", credentials(email, PASSWORD), null);
    }

    private static String credentials(String email, String password) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, password);
    }

    private Response post(String path, String body, String accessToken) throws IOException, InterruptedException {
        return send("POST", path, body, accessToken);
    }

    private Response send(String method, String path, String body, String accessToken)
            throws IOException, InterruptedException {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .header("Content-Type", "application/json")
                .method(
                        method,
                        body == null ? HttpRequest.BodyPublishers.noBody() : HttpRequest.BodyPublishers.ofString(body));
        if (accessToken != null) {
            builder.header("Authorization", "Bearer " + accessToken);
        }
        HttpResponse<String> response = HTTP.send(builder.build(), HttpResponse.BodyHandlers.ofString());
        return new Response(response.statusCode(), response.body());
    }

    private record User(UUID id, String email) {}

    private record Response(int status, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
