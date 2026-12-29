package ru.moscow.hotspot_tracker.audit;

import java.io.Serializable;
import java.time.Instant;
import java.time.format.DateTimeParseException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;

/** Parses the published audit query without silently changing an out-of-range value. */
public final class AuditQueryParser {

    static final int PAGE_MAX = 10_000;
    static final int SIZE_MAX = 100;

    private AuditQueryParser() {}

    public static AuditQuery parse(String action, String actorId, String from, String to, String page, String size) {
        List<FieldViolation> errors = new ArrayList<>();
        AuditAction parsedAction = action(action, errors);
        UUID parsedActor = uuid(actorId, errors);
        Instant parsedFrom = instant(from, "from", errors);
        Instant parsedTo = instant(to, "to", errors);
        if (parsedFrom != null && parsedTo != null && parsedFrom.isAfter(parsedTo)) {
            errors.add(new FieldViolation("from", "must not be later than to"));
        }
        int parsedPage = integer(page, "page", 0, PAGE_MAX, errors);
        int parsedSize = integer(size, "size", 1, SIZE_MAX, errors);
        if (!errors.isEmpty()) {
            throw new AuditQueryException(errors);
        }
        return new AuditQuery(parsedAction, parsedActor, parsedFrom, parsedTo, parsedPage, parsedSize);
    }

    private static AuditAction action(String raw, List<FieldViolation> errors) {
        if (raw == null) {
            return null;
        }
        try {
            return AuditAction.valueOf(raw);
        } catch (IllegalArgumentException ex) {
            errors.add(new FieldViolation("action", "must be one of " + Arrays.toString(AuditAction.values())));
            return null;
        }
    }

    private static UUID uuid(String raw, List<FieldViolation> errors) {
        if (raw == null) {
            return null;
        }
        try {
            return UUID.fromString(raw);
        } catch (IllegalArgumentException ex) {
            errors.add(new FieldViolation("actorId", "must be a UUID"));
            return null;
        }
    }

    private static Instant instant(String raw, String field, List<FieldViolation> errors) {
        if (raw == null) {
            return null;
        }
        try {
            return Instant.parse(raw);
        } catch (DateTimeParseException ex) {
            errors.add(new FieldViolation(field, "must be a date-time"));
            return null;
        }
    }

    private static int integer(String raw, String field, int minimum, int maximum, List<FieldViolation> errors) {
        try {
            int value = Integer.parseInt(raw);
            if (value < minimum || value > maximum) {
                errors.add(new FieldViolation(field, "must be between " + minimum + " and " + maximum));
            }
            return value;
        } catch (NumberFormatException ex) {
            errors.add(new FieldViolation(field, "must be a number"));
            return minimum;
        }
    }

    public record FieldViolation(String field, String message) implements Serializable {

        private static final long serialVersionUID = 1L;
    }
}
