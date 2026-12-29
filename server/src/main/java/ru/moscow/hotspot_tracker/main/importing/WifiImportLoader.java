package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.sql.SQLException;
import java.util.UUID;

/**
 * FR-IMP-04 (#98). Loads prepared ACCESS_POINTS records under the proposed FR-DB-02 schema (PR #97).
 * The caller resolves the header, validates, normalizes and enriches rows before delivery.
 * This boundary does not parse CSV, choose duplicate winners, schedule jobs or recalculate statistics.
 */
@FunctionalInterface
public interface WifiImportLoader {
    /**
     * Counts for this merge only. An existing external ID counts as updated even if values were unchanged.
     * @param inserted number of new locations, nonnegative
     * @param updated number of existing locations, nonnegative
     */
    record MergeResult(long inserted, long updated) {}

    /** Single-pass input owned and closed by the caller. */
    @FunctionalInterface
    interface Source {
        /**
         * Read one prepared row.
         *
         * @return the next prepared row in file order with original number and sourceLine, or null at EOF
         * @throws IOException if the input cannot be read
         */
        CsvColumnMapper.MappedRecord next() throws IOException;
    }

    /**
     * Streams rows with bounded buffers through pgjdbc CopyManager (COPY FROM STDIN).
     * The fixed wifi_access_point_stage column order is job_id, record_number, source_line,
     * external_id, name, address, longitude, latitude, status, access_point_count, coverage_radius_m,
     * network_name, access_type, source_updated_at, ao_id, district_id. The first three values come
     * from the arguments and metadata. Read the rest by key, independent of map iteration order.
     * Missing optional keys (the final three) mean SQL NULL. Preserve empty strings as quoted empty
     * CSV fields, use unquoted empty fields for NULL and escape quotes, commas and newlines in UTF-8.
     *
     * <p>Merge only this job's rows in one INSERT ... SELECT ... ON CONFLICT (external_id) DO UPDATE.
     * Use WGS84 longitude then latitude. Preserve internal IDs. The caller handles missing keys
     * only for a verified full snapshot, in the merge transaction, outside the input counters.
     * Partial uploads leave all absent locations unchanged. Clean only this job's
     * staging rows. COPY, merge, cleanup and recording merge counts share the caller's transaction.
     * The caller must roll back on failure and publish counts only after commit.
     *
     * @param jobId active import job
     * @param records validated rows with at most one row per external ID
     * @return counts before commit, both zero for empty input
     * @throws NullPointerException if either argument is null
     * @throws IllegalArgumentException if a required mapped key is missing
     * @throws IOException if reading the source fails
     * @throws SQLException if COPY, conversion, merge or cleanup fails
     */
    MergeResult load(UUID jobId, Source records) throws IOException, SQLException;
}
