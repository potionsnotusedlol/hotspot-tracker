package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import com.jayway.jsonpath.JsonPath;
import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.context.annotation.Import;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/**
 * Email format at registration (FR-AUTH-01), and the security chain of the API (FR-AUTH-04, #63).
 *
 * <p>Contract from {@code AuthServiceImpl} and the description of PR #68: the address is ASCII; the local part has
 * 1 to 64 characters of letters, digits and {@code .!#$%&'*+/=?^_`{|}~-}; the domain has at least two labels of 1 to
 * 63 letters, digits and inner hyphens; the whole address is at most 254 characters. The checker must not depend on
 * recursion, so an address made of many short labels is handled like any other. The API chain is stateless and does
 * not ask for a CSRF token.
 *
 * <p>Complements {@code AuthApiContractTest}, which covers missing parts, spaces and the overall length.
 */
@Import(TestcontainersConfiguration.class)
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class AuthEmailFormatContractTest {

    private static final String PASSWORD = "correct-horse-battery";
    private static final AtomicInteger COUNTER = new AtomicInteger();
    private static final HttpClient HTTP =
            HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1).build();

    @LocalServerPort
    int port;

    @ParameterizedTest
    @ValueSource(
            strings = {
                "first.last+tag@example.com",
                "o'neil!#$%&*/=?^_`{|}~-@example.com",
                "user@my-host.example.com",
                "user@123.example",
                "USER@EXAMPLE.COM",
                "u@a.co"
            })
    void addressOfTheAllowedShapeIsAccepted(String address) throws Exception {
        assertThat(register(unique(address)).status()).isEqualTo(201);
    }

    @Test
    void localPartOfSixtyFourCharactersIsAccepted() throws Exception {
        String local = "l%05d".formatted(COUNTER.incrementAndGet());
        local = local + "a".repeat(64 - local.length());

        assertThat(register(local + "@example.com").status()).isEqualTo(201);
    }

    @Test
    void localPartOfSixtyFiveCharactersIsRejected() throws Exception {
        assertInvalid(register("a".repeat(65) + "@example.com"));
    }

    @Test
    void domainLabelOfSixtyThreeCharactersIsAccepted() throws Exception {
        assertThat(register(unique("user@" + "a".repeat(63) + ".com")).status()).isEqualTo(201);
    }

    @Test
    void domainLabelOfSixtyFourCharactersIsRejected() throws Exception {
        assertInvalid(register("user@" + "a".repeat(64) + ".com"));
    }

    @ParameterizedTest
    @ValueSource(
            strings = {
                "user@localhost",
                "user@-example.com",
                "user@example-.com",
                "user@example..com",
                "user@.example.com",
                "user@example.com.",
                "user@my_host.com",
                "a@b@example.com",
                "\"quoted\"@example.com",
                "user(comment)@example.com",
                "пользователь@example.com",
                "user@пример.рф"
            })
    void addressOutsideTheAllowedShapeIsRejected(String address) throws Exception {
        assertInvalid(register(address));
    }

    /** Many one-letter labels: a recursive checker would go deepest here (java:S5998). */
    @Test
    void addressOfManyShortLabelsIsAccepted() throws Exception {
        String local = "m%05d".formatted(COUNTER.incrementAndGet());
        StringBuilder domain = new StringBuilder();
        while (local.length() + 1 + domain.length() + "a.co".length() <= 254) {
            domain.append("a.");
        }
        String address = local + "@" + domain + "co";

        assertThat(address.length()).isBetween(250, 254);
        assertThat(register(address).status()).isEqualTo(201);
    }

    @Test
    void apiRequestsNeedNoCsrfTokenAndCreateNoSession() throws Exception {
        Response response = register(unique("csrf@example.com"));

        assertThat(response.status()).isEqualTo(201);
        assertThat(response.setCookies()).noneMatch(cookie -> cookie.startsWith("JSESSIONID"));
    }

    private static void assertInvalid(Response response) {
        assertThat(response.status()).isEqualTo(400);
        assertThat(response.contentType()).startsWith("application/problem+json");
        assertThat(response.<String>read("$.code")).isEqualToIgnoringCase(ErrorCode.VALIDATION_FAILED.name());
        assertThat(response.<String>read("$.errors.email")).isNotBlank();
    }

    /** Makes the local part unique, so repeated runs against the shared database do not collide. */
    private static String unique(String address) {
        int at = address.lastIndexOf('@');
        return address.substring(0, at) + "." + COUNTER.incrementAndGet() + address.substring(at);
    }

    private Response register(String email) throws IOException, InterruptedException {
        String body = "{\"email\":\"%s\",\"password\":\"%s\"}"
                .formatted(email.replace("\\", "\\\\").replace("\"", "\\\""), PASSWORD);
        HttpRequest request = HttpRequest.newBuilder(URI.create("http://localhost:" + port + "/api/v1/auth/register"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build();
        HttpResponse<String> response = HTTP.send(request, HttpResponse.BodyHandlers.ofString());
        return new Response(
                response.statusCode(),
                response.headers().firstValue("Content-Type").orElse(""),
                response.headers().allValues("Set-Cookie"),
                response.body());
    }

    private record Response(int status, String contentType, List<String> setCookies, String body) {

        <T> T read(String path) {
            return JsonPath.read(body, path);
        }
    }
}
