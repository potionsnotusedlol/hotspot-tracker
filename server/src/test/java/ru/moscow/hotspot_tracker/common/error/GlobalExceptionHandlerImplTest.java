package ru.moscow.hotspot_tracker.common.error;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.catchThrowable;

import java.net.URI;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.springframework.http.ResponseEntity;
import org.springframework.mock.web.MockHttpServletRequest;

/**
 * Error responses in RFC 9457 format (FR-AUTH-01).
 *
 * <p>Contract from {@link GlobalExceptionHandlerImpl}: only a safe description reaches the client and the details
 * of unexpected failures stay in the log; a denied or unauthenticated request is 403 or 401, not 500.
 */
@ExtendWith(OutputCaptureExtension.class)
class GlobalExceptionHandlerImplTest {

    private final GlobalExceptionHandlerImpl handler = new GlobalExceptionHandlerImpl();

    @Test
    void unexpectedErrorIsAnInternalErrorWithoutDetails(CapturedOutput output) {
        ResponseEntity<ProblemDetails> response =
                handler.handleUnexpected(new IllegalStateException("db password is hunter2"), request("/api/v1/x"));

        assertThat(response.getStatusCode().value()).isEqualTo(500);
        assertThat(response.getBody().code()).isEqualTo(ErrorCode.INTERNAL_ERROR);
        assertThat(response.getBody().detail()).doesNotContain("hunter2");
        assertThat(response.getBody().instance()).isEqualTo(URI.create("/api/v1/x"));
        assertThat(output.getOut()).contains("hunter2").contains("/api/v1/x");
    }

    /**
     * A path with line breaks must not start a new line in the log (log injection). Servlet containers normally reject
     * such a path before it gets here, so the test only checks what is logged; building the response body for it may
     * fail afterwards.
     */
    @Test
    void lineBreaksInThePathDoNotReachTheLog(CapturedOutput output) {
        MockHttpServletRequest forged = request("/api/v1/x");
        forged.setRequestURI("/api/v1/x\r\nINFO forged entry");

        Throwable thrown = catchThrowable(() -> handler.handleUnexpected(new IllegalStateException("boom"), forged));

        assertThat(thrown)
                .satisfiesAnyOf(
                        failure -> assertThat(failure).isNull(),
                        failure -> assertThat(failure).isInstanceOf(IllegalArgumentException.class));

        assertThat(output.getOut()).contains("/api/v1/x__INFO forged entry").doesNotContain("\nINFO forged entry");
    }

    @Test
    void deniedRequestIsForbidden() {
        ResponseEntity<ProblemDetails> response = handler.handleAccessDenied(request("/api/v1/admin/users"));

        assertThat(response.getStatusCode().value()).isEqualTo(403);
        assertThat(response.getBody().code()).isEqualTo(ErrorCode.FORBIDDEN);
    }

    @Test
    void unauthenticatedRequestIsUnauthorized() {
        ResponseEntity<ProblemDetails> response = handler.handleAuthentication(request("/api/v1/auth/me"));

        assertThat(response.getStatusCode().value()).isEqualTo(401);
        assertThat(response.getBody().code()).isEqualTo(ErrorCode.UNAUTHORIZED);
    }

    private static MockHttpServletRequest request(String path) {
        MockHttpServletRequest request = new MockHttpServletRequest("GET", path);
        request.setRequestURI(path);
        return request;
    }
}
