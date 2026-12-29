package ru.moscow.hotspot_tracker.main.importing;

import java.time.Instant;
import java.util.List;
import java.util.Optional;
import java.util.UUID;

/**
 * FR-IMP-12 (#101). Persistence boundary for import_job and import_rejection under review in PR #97.
 * Callers enforce ADMIN access, resolve actor IDs for the API and keep raw rows out of diagnostics.
 * Operations propagate Spring DataAccessException on storage failure. Reject null arguments except the optional
 * actor, invalid bounds with IllegalArgumentException and invalid transitions or unknown mutation
 * targets with IllegalStateException. Mutations are atomic and participate in the caller's transaction.
 */
public interface ImportJobJournal {
    enum Status {
        PENDING,
        RUNNING,
        DONE,
        FAILED
    }

    enum Stage {
        READING,
        MERGING,
        RECALCULATING
    }

    /** Nonnegative absolute counts excluding headers. Locations outside Moscow are not rejections. */
    record Progress(long rowsRead, long rejected, long skippedOutsideMoscow) {}

    /** Nonnegative counts. Every pre-existing key counts as updated, including unchanged rows. */
    record MergeCounts(long inserted, long updated) {}

    /**
     * Read-only journal snapshot. Actor is null for CLI and scheduled imports. Start and finish
     * times are null until reached. Stage is null for PENDING and DONE. Merge counts are null until
     * data is committed. Only FAILED has a failure reason and retains the stage of failure.
     */
    record Summary(
            UUID id,
            long generation,
            String dataset,
            String fileName,
            UUID actorId,
            Instant createdAt,
            Instant startedAt,
            Instant finishedAt,
            Status status,
            Stage stage,
            Progress progress,
            MergeCounts counts,
            String failureReason) {}

    /** One-based physical start line including headers, optional source column and safe message. */
    record Rejection(long line, String field, String message) {}

    /** Immutable first 100 rejections in file order. The total is in the summary. */
    record Details(Summary summary, List<Rejection> errors) {}

    /** Immutable page in descending creation time, then descending ID order. */
    record Page(List<Summary> content, long totalElements) {}

    /**
     * Registers an accepted OpenAPI dataset and path-free file name of 1 to 255 characters.
     * @return new PENDING job ID, or empty on an unfinished job for the same dataset (HTTP 409)
     */
    Optional<UUID> enqueue(String dataset, String fileName, UUID actorId, Input input);

    record Input(
            String reference,
            String version,
            String encoding,
            String delimiter,
            List<String> headers,
            String mapping) {}

    /** Atomically starts the oldest pending job in READING. Empty if busy or no job is pending. */
    Optional<Summary> claimNext();

    /** Sets monotonic READING counters. During replay retain the last published counts until
     * the worker reproduces them. Replaying the same snapshot has no additional effect. */
    void recordProgress(UUID id, long generation, Progress progress);

    /** Moves RUNNING from READING to MERGING after the last input record. */
    void beginMerge(UUID id, long generation);

    /** Records counts and enters RECALCULATING in the same transaction as the FR-IMP-04 upsert. */
    void recordMerge(UUID id, long generation, MergeCounts counts);

    /**
     * After successful recalculation, mark DONE and clear the stage only when rowsRead equals
     * inserted + updated + rejected + skippedOutsideMoscow. Otherwise refuse the transition.
     */
    void complete(UUID id, long generation);

    /** Mark a running job FAILED after rollback. Keep the failed stage and any committed counts. */
    void fail(UUID id, long generation, String safeReason);

    /** Returns details or empty if the job is unknown. Safe diagnostics and counts survive
     * the 30-day expiry of downloadable source rows. */
    Optional<Details> find(UUID id);

    /** Lists permanent journal entries matching both optional filters, newest first. An absent filter
     * matches all values. Page is 0 to 10000 and size is 1 to 100 (default 20 at the API boundary).
     * Return an empty page beyond the last match and the total matching count. */
    Page list(Optional<String> dataset, Optional<Status> status, int page, int size);
}
