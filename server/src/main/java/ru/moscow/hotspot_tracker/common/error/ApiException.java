package ru.moscow.hotspot_tracker.common.error;

import java.util.Map;

/**
 * Domain error with an HTTP status and a code for problem+json.
 *
 * <p>The exception message ends up in the {@code detail} field of the response,
 * so it must not contain passwords, emails or other sensitive data.
 */
public class ApiException extends RuntimeException {

    private static final long serialVersionUID = 1L;

    private final int status;
    private final ErrorCode code;
    private final String detail;
    private final Map<String, String> errors;

    public ApiException(int status, ErrorCode code, String detail) {
        this(status, code, detail, Map.of());
    }

    public ApiException(int status, ErrorCode code, String detail, Map<String, String> errors) {
        this(status, code, detail, errors, null);
    }

    /**
     * Same as {@link #ApiException(int, ErrorCode, String, Map)}, keeping the exception that caused it for debugging.
     * The cause is never shown to the client and may contain personal data (for example, a database error with the
     * duplicated value), so code that logs an {@code ApiException} must not log its cause.
     */
    public ApiException(int status, ErrorCode code, String detail, Map<String, String> errors, Throwable cause) {
        super(detail, cause);
        this.status = status;
        this.code = code;
        this.detail = detail;
        this.errors = errors == null ? Map.of() : Map.copyOf(errors);
    }

    public int getStatus() {
        return status;
    }

    public ErrorCode getCode() {
        return code;
    }

    public String getDetail() {
        return detail;
    }

    public Map<String, String> getErrors() {
        return errors;
    }
}
