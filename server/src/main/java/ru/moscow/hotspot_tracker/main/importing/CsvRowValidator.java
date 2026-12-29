package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.util.UUID;

/**
 * FR-IMP-05 (#99). Validates mapped data rows in source order using the job's dataset rules.
 * The proposed field constraints and rejection storage follow FR-DB-02 (PR #97).
 * The caller retains the original row and its sourceLine for FR-IMP-08.
 */
@FunctionalInterface
public interface CsvRowValidator {
    /** Exactly one outcome contributes to the final accounting for each data row. */
    enum Outcome {
        ACCEPT,
        REJECT,
        SKIP_OUTSIDE_MOSCOW
    }

    /**
     * Result of validating one input row.
     *
     * @param outcome disposition of this row
     * @param field original CSV column for a field error, null for a whole-row error or no error
     * @param message safe diagnostic without raw data for REJECT, otherwise null
     */
    record Decision(Outcome outcome, String field, String message) {}

    /**
     * Checks required fields, finite WGS84 longitude [-180,180] and latitude [-90,90],
     * Moscow membership and duplicate external IDs within this job. For Wi-Fi require a nonblank
     * external ID, name and address, at least one device and a nonnegative coverage radius in meters.
     * Empty administrative labels can be resolved from coordinates. Check mandatory text again
     * if normalization can turn it into blank text.
     *
     * <p>Reject later occurrences of a file key. A matching key in the target database is an update,
     * not a duplicate. Scope duplicate state to the current job and replay attempt. Use bounded memory.
     * Valid locations outside Moscow are counted separately and excluded from the rejection file.
     * Include city boundaries. Check the key, duplicates, required text, coordinates and numeric limits in order.
     *
     * @param jobId identifier of the active import, also scopes duplicate detection
     * @param row mapped record with original metadata
     * @return one decision, including for invalid data
     * @throws NullPointerException if either argument is null
     * @throws IllegalStateException if the dataset or boundary rules are unavailable
     * @throws IOException if validation storage cannot be accessed, aborting the job
     */
    Decision validate(UUID jobId, CsvColumnMapper.MappedRecord row) throws IOException;
}
