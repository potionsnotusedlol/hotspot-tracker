package ru.moscow.hotspot_tracker.main.web.port;

import java.time.Instant;
import java.util.List;

/** CSV import log (FR-ADM-03, table import_job). Owner: data module (#2). */
// A service port, not a lambda target: it gets more methods together with its implementation
@SuppressWarnings("PMD.ImplicitFunctionalInterface")
public interface ImportJobService {

    /** Latest import runs, newest first. */
    List<ImportJob> recent(int limit);

    record ImportJob(
            long id, String dataset, String status, int accepted, int rejected, String author, Instant startedAt) {}
}
