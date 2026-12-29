package ru.moscow.hotspot_tracker.common.error;

import jakarta.servlet.http.HttpServletRequest;
import java.net.URI;
import java.util.Locale;
import java.util.Map;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.http.HttpHeaders;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.http.converter.HttpMessageNotReadableException;
import org.springframework.security.access.AccessDeniedException;
import org.springframework.security.core.AuthenticationException;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;
import org.springframework.web.method.annotation.MethodArgumentTypeMismatchException;
import org.springframework.web.servlet.resource.NoResourceFoundException;

/**
 * Exception mapping to problem+json (FR-AUTH-01).
 *
 * <p>Only a safe error description is returned to the client.
 * Details of unexpected failures stay in the logs.
 */
@RestControllerAdvice
public class GlobalExceptionHandlerImpl implements GlobalExceptionHandler {

    private static final Logger LOG = LoggerFactory.getLogger(GlobalExceptionHandlerImpl.class);
    private static final MediaType PROBLEM_JSON = MediaType.parseMediaType("application/problem+json");

    @ExceptionHandler(org.springframework.web.multipart.MaxUploadSizeExceededException.class)
    public ResponseEntity<ProblemDetails> uploadTooLarge(HttpServletRequest request) {
        return handleApi(new ApiException(413, ErrorCode.FILE_TOO_LARGE, "Upload exceeds the size limit"), request);
    }

    @Override
    @ExceptionHandler(ApiException.class)
    public ResponseEntity<ProblemDetails> handleApi(ApiException ex, HttpServletRequest request) {
        ProblemDetails body = problem(ex.getStatus(), ex.getCode(), ex.getDetail(), ex.getErrors(), request);
        var response = ResponseEntity.status(ex.getStatus()).contentType(PROBLEM_JSON);
        if (ex instanceof RetryAfterException delayed) {
            response.header(HttpHeaders.RETRY_AFTER, Long.toString(delayed.getRetryAfterSeconds()));
        }
        return response.body(body);
    }

    @Override
    @ExceptionHandler(HttpMessageNotReadableException.class)
    public ResponseEntity<ProblemDetails> handleMalformed(
            HttpMessageNotReadableException ex, HttpServletRequest request) {
        ProblemDetails body = problem(
                400, ErrorCode.MALFORMED_BODY, "Request body is missing or is not valid JSON.", Map.of(), request);
        return ResponseEntity.badRequest().contentType(PROBLEM_JSON).body(body);
    }

    @ExceptionHandler(MethodArgumentTypeMismatchException.class)
    public ResponseEntity<ProblemDetails> handleArgumentTypeMismatch(
            MethodArgumentTypeMismatchException ex, HttpServletRequest request) {
        ProblemDetails body = problem(
                400,
                ErrorCode.VALIDATION_FAILED,
                "A request parameter has an invalid value.",
                Map.of(ex.getName(), "must have the expected format"),
                request);
        return ResponseEntity.badRequest().contentType(PROBLEM_JSON).body(body);
    }

    /**
     * Method security throws AccessDeniedException before it leaves
     * the DispatcherServlet, so it must be handled here instead of
     * being returned by the generic handler as 500.
     */
    @ExceptionHandler(AccessDeniedException.class)
    public ResponseEntity<ProblemDetails> handleAccessDenied(HttpServletRequest request) {
        ProblemDetails body = problem(403, ErrorCode.FORBIDDEN, "Access is denied.", Map.of(), request);
        return ResponseEntity.status(403).contentType(PROBLEM_JSON).body(body);
    }

    /** The same applies to an unauthenticated request. */
    @ExceptionHandler(AuthenticationException.class)
    public ResponseEntity<ProblemDetails> handleAuthentication(HttpServletRequest request) {
        ProblemDetails body = problem(401, ErrorCode.UNAUTHORIZED, "Authentication is required.", Map.of(), request);
        return ResponseEntity.status(401).contentType(PROBLEM_JSON).body(body);
    }

    @ExceptionHandler(NoResourceFoundException.class)
    public ResponseEntity<ProblemDetails> handleNotFound(HttpServletRequest request) {
        return handleApi(new ApiException(404, ErrorCode.NOT_FOUND, "Resource not found."), request);
    }

    @Override
    @ExceptionHandler(Exception.class)
    public ResponseEntity<ProblemDetails> handleUnexpected(Exception ex, HttpServletRequest request) {
        if (LOG.isErrorEnabled()) {
            LOG.error("Unexpected error while handling {}", loggable(request.getRequestURI()), ex);
        }
        ProblemDetails body = problem(500, ErrorCode.INTERNAL_ERROR, "Internal server error.", Map.of(), request);
        return ResponseEntity.internalServerError().contentType(PROBLEM_JSON).body(body);
    }

    /** The request path for the log, without line breaks that could forge extra log lines. */
    private static String loggable(String path) {
        return path == null ? null : path.replace('\r', '_').replace('\n', '_');
    }

    /** Builds an RFC 9457 body with relative type and instance. */
    private static ProblemDetails problem(
            int status, ErrorCode code, String detail, Map<String, String> errors, HttpServletRequest request) {
        String slug = code.name().toLowerCase(Locale.ROOT).replace('_', '-');
        return new ProblemDetails(
                URI.create("/problems/" + slug),
                title(code),
                status,
                detail,
                URI.create(request.getRequestURI()),
                code,
                errors);
    }

    /** Human-readable title for known error codes. */
    private static String title(ErrorCode code) {
        return switch (code) {
            case VALIDATION_FAILED -> "Validation failed";
            case MALFORMED_BODY -> "Malformed request body";
            case INVALID_CREDENTIALS -> "Invalid credentials";
            case EMAIL_TAKEN -> "Email is already registered";
            case USER_DISABLED -> "User is disabled";
            case EMAIL_NOT_VERIFIED -> "Email is not confirmed";
            case INVALID_EMAIL_TOKEN -> "Email token is invalid";
            case UNAUTHORIZED -> "Unauthorized";
            case FORBIDDEN -> "Forbidden";
            case NOT_FOUND -> "Not found";
            case INVALID_TOKEN -> "Access token is invalid";
            case TOKEN_EXPIRED -> "Access token is expired";
            case INVALID_REFRESH_TOKEN -> "Refresh token is invalid";
            case OAUTH_NOT_CONFIGURED -> "OAuth provider is not configured";
            case INVALID_OAUTH_STATE -> "The login has to be started again.";
            case OAUTH_DENIED -> "The provider has refused the login.";
            case OAUTH_ACCOUNT_LINK_REQUIRED -> "Account linking is required";
            case OAUTH_PROVIDER_ERROR -> "Identity provider rejected the request";
            case VALIDATION_ERROR -> "Invalid request parameters.";
            case REFRESH_TOKEN_REUSED -> "Refresh token was already used";
            case INVALID_LINK_CODE -> "Telegram link code is invalid";
            case TELEGRAM_ALREADY_LINKED -> "Telegram account is already linked";
            case LOGIN_LOCKED -> "Too many login attempts";
            case WRONG_PASSWORD -> "Wrong password";
            case RATE_LIMIT -> "Too many requests";
            case IMPORT_IN_PROGRESS -> "Import in progress";
            case FILE_TOO_LARGE -> "File too large";
            case IMPORT_NOT_FINISHED -> "Import not finished";
            case REJECTED_FILE_EXPIRED -> "Rejected file expired";
            case IMPORT_UNAVAILABLE -> "Import unavailable";
            case INTERNAL_ERROR -> "Internal server error";
        };
    }
}
