package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import com.icegreen.greenmail.util.GreenMail;
import com.icegreen.greenmail.util.GreenMailUtil;
import com.icegreen.greenmail.util.ServerSetup;
import jakarta.mail.internet.MimeMessage;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.Arrays;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.regex.Pattern;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.beans.factory.annotation.Qualifier;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.core.task.TaskExecutor;
import org.springframework.test.context.DynamicPropertyRegistry;
import org.springframework.test.context.DynamicPropertySource;
import org.springframework.transaction.support.TransactionTemplate;
import ru.moscow.hotspot_tracker.auth.AuthService;
import ru.moscow.hotspot_tracker.auth.dto.RegisterRequest;

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class AccountRecoverySmtpTest extends AbstractIntegrationTest {

    private static final String FROM = "recovery@example.test";
    private static final String INITIAL_PASSWORD = "correct-horse-battery";
    private static final String NEW_PASSWORD = "fresh-horse-battery";
    private static final Pattern TOKEN_LINE = Pattern.compile("(?m)^[A-Za-z0-9_-]{43}$");
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();
    private static final GreenMail SMTP = new GreenMail(new ServerSetup(0, "127.0.0.1", ServerSetup.PROTOCOL_SMTP));

    @LocalServerPort
    int port;

    @Autowired
    AuthService auth;

    @Autowired
    TransactionTemplate transactions;

    @Autowired
    @Qualifier("authMailExecutor")
    TaskExecutor mailWorker;

    @DynamicPropertySource
    static void smtpProperties(DynamicPropertyRegistry registry) {
        SMTP.start();
        registry.add("spring.mail.host", () -> "127.0.0.1");
        registry.add("spring.mail.port", () -> SMTP.getSmtp().getPort());
        registry.add("app.auth.email.from", () -> FROM);
        registry.add("SMTP_AUTH", () -> "false");
        registry.add("SMTP_STARTTLS", () -> "false");
    }

    @BeforeEach
    void purgeInbox() throws Exception {
        SMTP.purgeEmailFromAllMailboxes();
    }

    @AfterAll
    static void stopSmtp() {
        SMTP.stop();
    }

    @Test
    void confirmationAndResetAreDeliveredAndTheirTokensWork() throws Exception {
        String email = "smtp-" + UUID.randomUUID() + "@example.test";
        assertThat(post("/api/v1/auth/register", credentials(email, INITIAL_PASSWORD)))
                .isEqualTo(201);
        String verification = deliveredToken(1, email, "Confirm your Hotspot Tracker email");
        assertThat(post("/api/v1/auth/email/verify", "{\"token\":\"%s\"}".formatted(verification)))
                .isEqualTo(204);
        assertThat(post("/api/v1/auth/password/forgot", "{\"email\":\"%s\"}".formatted(email)))
                .isEqualTo(204);
        String reset = deliveredToken(2, email, "Reset your Hotspot Tracker password");
        assertThat(post(
                        "/api/v1/auth/password/reset",
                        "{\"token\":\"%s\",\"password\":\"%s\"}".formatted(reset, NEW_PASSWORD)))
                .isEqualTo(204);
        assertThat(post("/api/v1/auth/login", credentials(email, NEW_PASSWORD))).isEqualTo(200);
        MimeMessage notice = receivedMessage(3, email, "Your Hotspot Tracker password was changed");
        assertThat(GreenMailUtil.getBody(notice)).doesNotContain(reset, NEW_PASSWORD);
    }

    @Test
    void rollingBackRegistrationDoesNotDeliverMail() {
        String email = "rollback-" + UUID.randomUUID() + "@example.test";
        transactions.executeWithoutResult(status -> {
            auth.register(new RegisterRequest(email, INITIAL_PASSWORD));
            status.setRollbackOnly();
        });

        CompletableFuture.runAsync(() -> {}, mailWorker)
                .orTimeout(10, TimeUnit.SECONDS)
                .join();
        assertThat(SMTP.getReceivedMessages()).isEmpty();
    }

    private static String deliveredToken(int total, String recipient, String subject) throws Exception {
        MimeMessage message = receivedMessage(total, recipient, subject);
        var token = TOKEN_LINE.matcher(GreenMailUtil.getBody(message));
        assertThat(token.find()).as("the body contains a recovery token").isTrue();
        return token.group();
    }

    private static MimeMessage receivedMessage(int total, String recipient, String subject) throws Exception {
        assertThat(SMTP.waitForIncomingEmail(10_000, total))
                .as("message delivery over SMTP")
                .isTrue();
        MimeMessage message = SMTP.getReceivedMessages()[total - 1];
        assertThat(message.getSubject()).isEqualTo(subject);
        assertThat(Arrays.toString(message.getFrom())).contains(FROM);
        assertThat(Arrays.toString(message.getAllRecipients())).contains(recipient);
        return message;
    }

    private int post(String path, String body) throws IOException, InterruptedException {
        HttpRequest request = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path))
                .timeout(Duration.ofSeconds(15))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build();
        return HTTP.send(request, HttpResponse.BodyHandlers.discarding()).statusCode();
    }

    private static String credentials(String email, String password) {
        return "{\"email\":\"%s\",\"password\":\"%s\"}".formatted(email, password);
    }
}
