package ru.moscow.hotspot_tracker.common.error;

import jakarta.servlet.http.HttpServletRequest;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.http.converter.HttpMessageNotReadableException;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;

import java.net.URI;
import java.util.Locale;
import java.util.Map;

/**
 * Turns exceptions into problem+json (FR-AUTH-01).
 *
 * <p>The client only receives a safe description of the error.
 * Details of unexpected failures stay in the logs.
 */
@RestControllerAdvice
public class GlobalExceptionHandlerImpl implements GlobalExceptionHandler {

    private static final Logger log = LoggerFactory.getLogger(GlobalExceptionHandlerImpl.class);
    private static final MediaType PROBLEM_JSON = MediaType.parseMediaType("application/problem+json");

    @Override
    @ExceptionHandler(ApiException.class)
    public ResponseEntity<ProblemDetails> handleApi(ApiException ex, HttpServletRequest request) {
        ProblemDetails body = problem(ex.getStatus(), ex.getCode(), ex.getDetail(), ex.getErrors(), request);
        return ResponseEntity.status(ex.getStatus()).contentType(PROBLEM_JSON).body(body);
    }

    @Override
    @ExceptionHandler(HttpMessageNotReadableException.class)
    public ResponseEntity<ProblemDetails> handleMalformed(HttpMessageNotReadableException ex,
                                                          HttpServletRequest request) {
        ProblemDetails body = problem(400, ErrorCode.MALFORMED_BODY,
                "Request body is missing or is not valid JSON.", Map.of(), request);
        return ResponseEntity.badRequest().contentType(PROBLEM_JSON).body(body);
    }

    @Override
    @ExceptionHandler(Exception.class)
    public ResponseEntity<ProblemDetails> handleUnexpected(Exception ex, HttpServletRequest request) {
        log.error("Unexpected error while handling {}", request.getRequestURI(), ex);
        ProblemDetails body = problem(500, ErrorCode.INTERNAL_ERROR,
                "Internal server error.", Map.of(), request);
        return ResponseEntity.internalServerError().contentType(PROBLEM_JSON).body(body);
    }

    /** Builds an RFC 9457 body with relative type and instance URIs. */
    private static ProblemDetails problem(int status, ErrorCode code, String detail,
                                          Map<String, String> errors, HttpServletRequest request) {
        String slug = code.name().toLowerCase(Locale.ROOT).replace('_', '-');
        return new ProblemDetails(
                URI.create("/problems/" + slug),
                title(code),
                status,
                detail,
                URI.create(request.getRequestURI()),
                code,
                errors
        );
    }

    /** Human-readable title for a known error code. */
    private static String title(ErrorCode code) {
        return switch (code) {
            case VALIDATION_FAILED -> "Validation failed";
            case MALFORMED_BODY -> "Malformed request body";
            case INVALID_CREDENTIALS -> "Invalid credentials";
            case EMAIL_TAKEN -> "Email is already registered";
            case USER_DISABLED -> "User is disabled";
            case UNAUTHORIZED -> "Unauthorized";
            case INTERNAL_ERROR -> "Internal server error";
            default -> "Request failed";
        };
    }
}
