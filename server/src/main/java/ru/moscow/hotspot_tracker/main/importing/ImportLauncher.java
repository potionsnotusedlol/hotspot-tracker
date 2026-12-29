package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.InputStream;
import java.sql.SQLException;
import java.time.Instant;
import java.util.UUID;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.common.error.ApiException;

/**
 * FR-IMP-10 (#117). Accepts one CSV for asynchronous processing by the import worker.
 * The HTTP adapter implements POST /api/v1/admin/imports. The CLI and scheduler run as trusted
 * local adapters and must never be selectable through a request parameter. Only admission runs
 * synchronously. Parsing data rows, merging, recalculation and recovery belong to the worker.
 *
 * <p>Admission order after authorization, shared by all entry points:
 * <ol>
 *   <li>Reject files over 5,368,709,120 bytes (413 file-too-large). Check the actual stream limit
 *       even if the declared length is absent or inaccurate. Never retain the whole file in memory.
 *   <li>Require file, path-free file name (1 to 255 characters) and an OpenAPI ImportDataset.
 *       Reject unsupported parameters and archives (400). Mapping comes from the server.
 *   <li>Reject a PENDING or RUNNING job for the same dataset (409 import-in-progress).
 *   <li>Reject empty files, incompatible or undetectable formats and missing required columns
 *       (400 with field diagnostics). Resolve missing options independently before reading headers.
 * </ol>
 *
 * <p>Before returning, durably store the immutable input, resolved format, original headers,
 * mapping snapshot and source identity (FR-DB-02, PR #97). Atomically register one PENDING job
 * with the journal (PR #105), rechecking the conflict under concurrency. Only one submission
 * for a dataset may win. Other datasets queue for a single running worker. Use PARTIAL by default.
 * A request must never infer a complete snapshot from the file name, size or date.
 *
 * <p>On rejection do not enqueue. Release unreferenced temporary input after a confirmed failure.
 * Resolve uncertain commits before deleting any durable input or retrying. An interrupted accepted
 * job keeps its UUID for recovery (PR #111). Do not log raw rows, local paths or credentials.
 * The adapters translate admission errors to Problem Details or equivalent local diagnostics.
 */
public interface ImportLauncher {
    /**
     * Input shared by all adapters. The caller keeps the stream open until submission returns
     * and closes it on every outcome. The launcher must not retain or close the stream.
     *
     * @param dataset ACCESS_POINTS, GROUND_STOPS, METRO_EXITS, MCD_EXITS or HOUSES
     * @param fileName base name only, without directory components
     * @param content raw CSV bytes, readable once
     * @param encoding UTF-8 or windows-1251, null for detection
     * @param delimiter semicolon, comma, vertical bar or tab, null for detection
     */
    record Submission(String dataset, String fileName, InputStream content, String encoding, Character delimiter) {}

    /** Accepted journal entry. The adapter supplies the constant initial status PENDING. */
    record Receipt(UUID id, String dataset, String fileName, Instant createdAt) {}

    /**
     * Submit from the admin interface. Authorize before inspecting input and record the actor ID.
     * Return HTTP 202 with ImportJob and Location /api/v1/admin/imports/{id} through the adapter.
     *
     * @param actor authenticated principal, null for an unauthenticated caller
     * @param submission CSV input and optional format overrides
     * @return receipt for the accepted job, independent of its eventual result
     * @throws ApiException for missing authentication (401), insufficient role (403) or admission errors
     * @throws IOException if reading or storing input fails
     * @throws SQLException if journal access fails
     */
    Receipt submitAdmin(AuthenticatedUser actor, Submission submission) throws IOException, SQLException;

    /**
     * Submit a local file from a trusted CLI process. On acceptance print the UUID and exit
     * successfully without waiting for the worker. On failure report a safe diagnostic and exit
     * with a nonzero status. The persisted actor ID is null.
     *
     * @param submission CSV opened by the CLI adapter
     * @return receipt for the queued job
     * @throws ApiException for admission errors
     * @throws IOException if reading or storing input fails
     * @throws SQLException if journal access fails
     */
    Receipt submitCli(Submission submission) throws IOException, SQLException;

    /**
     * Submit one configured scheduler occurrence with a null actor ID. The adapter records
     * the UUID on acceptance. A conflict skips this occurrence without creating a duplicate
     * or interrupting the active job. Schedule configuration belongs to the calling adapter.
     *
     * @param submission CSV opened by the scheduler adapter
     * @return receipt for the queued job
     * @throws ApiException for admission errors, including the conflict handled by the adapter
     * @throws IOException if reading or storing input fails
     * @throws SQLException if journal access fails
     */
    Receipt submitScheduled(Submission submission) throws IOException, SQLException;
}
