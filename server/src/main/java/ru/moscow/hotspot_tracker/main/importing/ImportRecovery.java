package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.sql.SQLException;
import java.util.UUID;

/**
 * FR-IMP-09 (#108). Worker contract for automatic recovery after a process interruption.
 * Coordinate with the schema (#97), loader (#102), duplicate checks (#103) and journal (#105).
 * No new HTTP endpoint. The worker discovers interrupted jobs at startup and retries transient
 * infrastructure failures without converting them into rejected rows.
 *
 * <p>A new submission after completion is a separate job. Match by dataset-specific external key
 * (global_id for Wi-Fi), preserve internal IDs and absent records, and count existing keys as
 * updates even when unchanged. Never reuse duplicate state across new jobs. Concurrent submission
 * of the same unfinished dataset is refused by the journal. Recovery uses the existing job ID.
 */
@FunctionalInterface
public interface ImportRecovery {
    /** First stage actually resumed, or the reason this call did no work. */
    enum Outcome {
        REPLAYED_INPUT,
        RESUMED_RECALCULATION,
        BUSY,
        NOT_INTERRUPTED,
        UNKNOWN_JOB
    }

    /**
     * Atomically acquire exclusive processing rights for an interrupted RUNNING job. Respect the
     * journal's single-worker limit. Return BUSY when another worker owns the job or processing
     * slot. Prevent a stale worker from committing after ownership changes. PENDING stays queued,
     * DONE and FAILED stay terminal (NOT_INTERRUPTED). An unknown ID returns UNKNOWN_JOB.
     *
     * <p>Recover from the last committed stage. If READING or MERGING was interrupted before
     * the merge commit, reopen the immutable original input with the same dataset, format and
     * mapping. Replay from the start with bounded memory. Replace this attempt's staging,
     * duplicate tracking, rejection entries and progress without double counting. Preserve
     * source lines, job identity and other jobs. Keep published progress unchanged until replay
     * reaches the saved input position and reproduces its counters. Never add replayed counts twice.
     *
     * <p>The target upsert, inserted and updated counts and transition to RECALCULATING commit
     * together. Resolve an uncertain commit from durable state before retrying. After that commit
     * only retry downstream recalculation and publication, without repeating COPY or changing
     * counts. Mark DONE only after successful recalculation and reconciled counters. Repeated
     * interruptions follow the same rules. Never infer a successful merge from a file name.
     *
     * <p>Use the immutable source reference and settings persisted for this job. Fence all writes
     * with the current worker generation, including publication after recalculation.
     * Missing or changed input before merge must fail safely without
     * modifying target rows. On a permanent failure record FAILED at the affected stage with a
     * safe reason. A failure during recalculation preserves the committed rows and previous
     * published calculations. Release ownership on exit or allow safe reclaim after a crash.
     *
     * @param jobId original journal identifier
     * @return REPLAYED_INPUT or RESUMED_RECALCULATION after successful completion, otherwise
     *         a no-work outcome as described above
     * @throws NullPointerException if jobId is null
     * @throws IOException if the original input cannot be reopened, verified or read
     * @throws SQLException if storage or transactional recovery fails
     * @throws IllegalStateException for inconsistent checkpoints or lost ownership
     */
    Outcome resume(UUID jobId) throws IOException, SQLException;
}
