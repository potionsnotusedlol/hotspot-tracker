package ru.moscow.hotspot_tracker.common.error;

import jakarta.servlet.http.HttpServletRequest;
import org.springframework.http.ResponseEntity;
import org.springframework.http.converter.HttpMessageNotReadableException;

/**
 * Contract for turning exceptions into problem+json.
 */
public interface GlobalExceptionHandler {

    /**
     * Turns a domain error into problem+json with the right status and code.
     */
    ResponseEntity<ProblemDetails> handleApi(ApiException ex, HttpServletRequest request);

    /**
     * Returns 400 malformed_body when the request body cannot be read.
     */
    ResponseEntity<ProblemDetails> handleMalformed(HttpMessageNotReadableException ex,
                                                   HttpServletRequest request);

    /**
     * Returns 500 internal_error without exposing internal details.
     */
    ResponseEntity<ProblemDetails> handleUnexpected(Exception ex, HttpServletRequest request);
}
