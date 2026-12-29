package ru.moscow.hotspot_tracker.main.importing;

import java.sql.ResultSet;
import java.sql.SQLException;
import java.time.Instant;
import java.time.OffsetDateTime;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.stereotype.Repository;
import org.springframework.transaction.annotation.Isolation;
import org.springframework.transaction.annotation.Transactional;

@Repository
public class PostgresImportJournal implements ImportJobJournal {
    private static final String OWNER =
            " WHERE id=? AND worker_generation=? AND status='RUNNING' AND lease_until>clock_timestamp()";
    private final JdbcTemplate db;

    public PostgresImportJournal(JdbcTemplate db) {
        this.db = db;
    }

    @Override
    public Optional<UUID> enqueue(String dataset, String fileName, UUID actorId, Input input) {
        if (fileName.isBlank() || fileName.length() > 255 || fileName.contains("/") || fileName.contains("\\"))
            throw new IllegalArgumentException("Invalid filename");
        return db
                .query(
                        """
            INSERT INTO import_job(dataset,file_name,started_by,source_ref,source_version,source_encoding,
                source_delimiter,source_headers,mapping_snapshot)
            VALUES(?,?,?,?,?,?,?,?::text[],?::jsonb) ON CONFLICT DO NOTHING RETURNING id
            """,
                        (rs, n) -> rs.getObject(1, UUID.class),
                        dataset,
                        fileName,
                        actorId,
                        input.reference(),
                        input.version(),
                        input.encoding(),
                        input.delimiter(),
                        input.headers().toArray(String[]::new),
                        input.mapping())
                .stream()
                .findFirst();
    }

    @Override
    public Optional<Summary> claimNext() {
        return db.query("""
            UPDATE import_job SET status='RUNNING',stage='READING',started_at=now(),
                worker_generation=worker_generation+1,lease_until=clock_timestamp()+interval '5 minutes'
            WHERE id=(SELECT id FROM import_job WHERE status='PENDING'
                AND NOT EXISTS(SELECT FROM import_job WHERE status='RUNNING')
                ORDER BY created_at,id LIMIT 1 FOR UPDATE)
            AND status='PENDING' RETURNING *
            """, PostgresImportJournal::summary).stream().findFirst();
    }

    private void update(String sql, Object... args) {
        if (db.update(sql, args) != 1) throw new IllegalStateException("Invalid stage or expired import lease");
    }

    @Override
    public void recordProgress(UUID id, long generation, Progress p) {
        update(
                "UPDATE import_job SET rows_read=?,rejected=?,skipped_outside_moscow=?" + OWNER
                        + " AND stage='READING' AND rows_read<=? AND rejected<=? AND skipped_outside_moscow<=?",
                p.rowsRead(),
                p.rejected(),
                p.skippedOutsideMoscow(),
                id,
                generation,
                p.rowsRead(),
                p.rejected(),
                p.skippedOutsideMoscow());
    }

    @Override
    public void beginMerge(UUID id, long generation) {
        update("UPDATE import_job SET stage='MERGING'" + OWNER + " AND stage='READING'", id, generation);
    }

    @Override
    public void recordMerge(UUID id, long generation, MergeCounts counts) {
        update(
                "UPDATE import_job SET inserted=?,updated=?,stage='RECALCULATING',source_ref=NULL,source_version=NULL"
                        + OWNER + " AND stage='MERGING'",
                counts.inserted(),
                counts.updated(),
                id,
                generation);
    }

    @Override
    public void complete(UUID id, long generation) {
        update(
                "UPDATE import_job SET status='DONE',finished_at=clock_timestamp(),lease_until=NULL,stage=NULL" + OWNER
                        + " AND stage='RECALCULATING'",
                id,
                generation);
    }

    @Override
    public void fail(UUID id, long generation, String safeReason) {
        update(
                "UPDATE import_job SET status='FAILED',finished_at=clock_timestamp(),lease_until=NULL,failure_reason=?,source_ref=NULL,source_version=NULL"
                        + OWNER,
                requireReason(safeReason),
                id,
                generation);
    }

    private static String requireReason(String reason) {
        if (reason.isBlank()) throw new IllegalArgumentException("Empty failure reason");
        return reason;
    }

    @Override
    @Transactional(readOnly = true, isolation = Isolation.REPEATABLE_READ)
    public Optional<Details> find(UUID id) {
        return db.query("SELECT * FROM import_job WHERE id=?", PostgresImportJournal::summary, id).stream()
                .findFirst()
                .map(row -> new Details(
                        row,
                        List.copyOf(db.query(
                                """
            SELECT source_line,field,message FROM import_rejection WHERE job_id=? ORDER BY source_line LIMIT 100
            """, (rs, n) -> new Rejection(rs.getLong(1), rs.getString(2), rs.getString(3)), id))));
    }

    @Override
    @Transactional(readOnly = true, isolation = Isolation.REPEATABLE_READ)
    public Page list(Optional<String> dataset, Optional<Status> status, int page, int size) {
        if (page < 0 || page > 10000 || size < 1 || size > 100) throw new IllegalArgumentException("Invalid page");
        String filter = " FROM import_job WHERE dataset=coalesce(?,dataset) AND status=coalesce(?,status)";
        String d = dataset.orElse(null);
        String s = status.map(Status::name).orElse(null);
        List<Summary> rows = db.query(
                "SELECT *" + filter + " ORDER BY created_at DESC,id DESC LIMIT ? OFFSET ?",
                PostgresImportJournal::summary,
                d,
                s,
                size,
                page * size);
        return new Page(
                List.copyOf(rows),
                java.util.Objects.requireNonNull(db.queryForObject("SELECT count(*)" + filter, Long.class, d, s)));
    }

    private static Instant instant(OffsetDateTime value) {
        return value == null ? null : value.toInstant();
    }

    private static Summary summary(ResultSet rs, int ignored) throws SQLException {
        String stage = rs.getString("stage");
        return new Summary(
                rs.getObject("id", UUID.class),
                rs.getLong("worker_generation"),
                rs.getString("dataset"),
                rs.getString("file_name"),
                rs.getObject("started_by", UUID.class),
                instant(rs.getObject("created_at", OffsetDateTime.class)),
                instant(rs.getObject("started_at", OffsetDateTime.class)),
                instant(rs.getObject("finished_at", OffsetDateTime.class)),
                Status.valueOf(rs.getString("status")),
                stage == null ? null : Stage.valueOf(stage),
                new Progress(rs.getLong("rows_read"), rs.getLong("rejected"), rs.getLong("skipped_outside_moscow")),
                rs.getObject("inserted") == null
                        ? null
                        : new MergeCounts(rs.getLong("inserted"), rs.getLong("updated")),
                rs.getString("failure_reason"));
    }
}
