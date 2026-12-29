package ru.moscow.hotspot_tracker.main.web.port;

import java.time.Instant;
import java.util.List;

/** Audit log: sign-ins, role changes, imports, reports, parameter changes (FR-AUTH-08, FR-ADM-03). */
// A service port, not a lambda target: it gets more methods together with its implementation
@SuppressWarnings("PMD.ImplicitFunctionalInterface")
public interface AuditLogService {

    /** Latest entries, newest first. */
    List<AuditEntry> recent(int limit);

    record AuditEntry(Instant at, String actor, String action, String target) {}
}
