package ru.moscow.hotspot_tracker.audit;

import java.util.List;
import ru.moscow.hotspot_tracker.audit.AuditQueryParser.FieldViolation;

/** An audit query that does not match the published contract. */
public class AuditQueryException extends RuntimeException {

    private static final long serialVersionUID = 1L;

    private final List<FieldViolation> errors;

    public AuditQueryException(List<FieldViolation> errors) {
        super("Invalid audit query.");
        this.errors = List.copyOf(errors);
    }

    public List<FieldViolation> errors() {
        return errors;
    }
}
