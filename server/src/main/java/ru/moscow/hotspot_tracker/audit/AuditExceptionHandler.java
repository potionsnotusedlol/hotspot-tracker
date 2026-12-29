package ru.moscow.hotspot_tracker.audit;

import jakarta.servlet.http.HttpServletRequest;
import java.net.URI;
import java.util.List;
import org.springframework.http.CacheControl;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;
import ru.moscow.hotspot_tracker.audit.AuditQueryParser.FieldViolation;

/** Renders audit query failures in the problem shape published for this operation. */
@RestControllerAdvice
public class AuditExceptionHandler {

    private static final MediaType PROBLEM_JSON = MediaType.parseMediaType("application/problem+json");

    @ExceptionHandler(AuditQueryException.class)
    public ResponseEntity<ValidationProblem> handle(AuditQueryException ex, HttpServletRequest request) {
        ValidationProblem body = new ValidationProblem(
                URI.create("/problems/validation-error"),
                "Invalid request parameters.",
                400,
                "One or more parameters did not pass validation.",
                URI.create(request.getRequestURI()),
                ex.errors());
        return ResponseEntity.badRequest()
                .cacheControl(CacheControl.noStore())
                .contentType(PROBLEM_JSON)
                .body(body);
    }

    public record ValidationProblem(
            URI type, String title, int status, String detail, URI instance, List<FieldViolation> errors) {}
}
