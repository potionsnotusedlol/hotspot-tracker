package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.OutputStream;
import java.sql.SQLException;
import java.util.List;
import java.util.Optional;
import java.util.UUID;

/**
 * FR-IMP-08 (#107). Read-only reporting over the import journal (PR #105) and rejected rows
 * (PR #97). The caller authorizes ADMIN and validates the UUID before lookup. For downloads
 * use an attachment, text/csv and Cache-Control: no-store. Range requests are unsupported.
 * Never expose server paths, raw records in diagnostics or internal exception text.
 */
public interface ImportReportService {
    /** One-based physical start line including headers, optional original field and safe reason. */
    record ErrorEntry(long line, String field, String message) {}

    /**
     * One consistent snapshot. Counts exclude headers. Inserted and updated are both null until
     * the merge commits. Updated includes unchanged existing keys. Accepted equals inserted plus
     * updated once known. For DONE, rowsRead equals accepted plus rejected plus skippedOutsideMoscow.
     * Errors contain the first at most 100 rejected rows in source order. The total is uncapped.
     */
    record Report(
            long rowsRead,
            Long inserted,
            Long updated,
            long rejected,
            long skippedOutsideMoscow,
            List<ErrorEntry> errors) {}

    /**
     * Read counters and the first page of errors from one journal snapshot.
     *
     * @param jobId journal identifier
     * @return immutable snapshot even after export expiry, empty for an unknown job
     * @throws NullPointerException if jobId is null
     * @throws SQLException if the journal cannot be read
     */
    Optional<Report> report(UUID jobId) throws SQLException;

    /** Download eligibility, checked before writing response headers or bytes. */
    enum Availability {
        READY,
        UNKNOWN_JOB,
        NOT_FINISHED,
        EXPIRED
    }

    /**
     * Eligibility and content for one rejected-row export.
     *
     * @param availability READY for an eligible terminal job, otherwise the reason for refusal
     * @param fileName only for READY, e.g. rejected-access-points-2026-12-26.csv using the
     *        import date in Europe/Moscow and the lowercase hyphenated dataset identifier
     * @param content only for READY, bound to the same job and export snapshot
     */
    record Download(Availability availability, String fileName, CsvContent content) {}

    /** Streams all rejections in file order with bounded buffers. No open resource before writeTo. */
    @FunctionalInterface
    interface CsvContent {
        /**
         * Write UTF-8 with BOM and the original delimiter. Preserve source header rows and fields,
         * prepending import_line and import_error exactly once. For an unsplittable row put the
         * complete rejected region in the first source field. Quote delimiters, quotes and line
         * breaks. Exclude outside-Moscow skips. With no rejections emit headers only.
         *
         * <p>Prefix nonnumeric cells starting with equals, plus, minus, at sign, tab or carriage
         * return with an apostrophe. On corrected re-upload the input pipeline must ignore the two
         * export columns and undo only export-added escaping. A subsequent export replaces them.
         *
         * @param output caller-owned stream, never closed by the exporter
         * @throws NullPointerException if output is null
         * @throws IOException if reading or writing fails, possibly after partial output
         * @throws SQLException if rejection storage fails during streaming
         */
        void writeTo(OutputStream output) throws IOException, SQLException;
    }

    /**
     * Check unknown job (404), PENDING or RUNNING (409), then expiry (410) in that order.
     * DONE and FAILED are eligible up to and including 30 days after completion. Export requires
     * durable source headers, delimiter and rejected input captured during reading. After expiry,
     * discard the raw payload while keeping journal counts and safe diagnostics available.
     *
     * @param jobId journal identifier
     * @return eligibility and, for READY, a streaming download
     * @throws NullPointerException if jobId is null
     * @throws SQLException if lookup fails
     * @throws IllegalStateException if required source metadata is missing before expiry
     */
    Download rejected(UUID jobId) throws SQLException;
}
