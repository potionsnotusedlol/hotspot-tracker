package ru.moscow.hotspot_tracker.common.error;

import java.net.URI;
import java.util.Map;

/**
 * Error body in the RFC 9457 format (application/problem+json).
 */
public record ProblemDetails(
        URI type,
        String title,
        int status,
        String detail,
        URI instance,
        ErrorCode code,
        Map<String, String> errors
) {
}
