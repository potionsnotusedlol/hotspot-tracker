package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.nio.charset.Charset;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.DigestInputStream;
import java.util.HexFormat;
import java.util.Objects;
import java.util.UUID;
import org.springframework.beans.factory.ObjectProvider;
import org.springframework.jdbc.core.ConnectionCallback;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Service;
import org.springframework.transaction.support.TransactionTemplate;

@Service
public class ImportWorker implements ImportRecovery {
    private final ImportJobJournal journal;
    private final JdbcTemplate db;
    private final TransactionTemplate tx;
    private final ImportPublication publication;
    private final ObjectProvider<ImportPublication.Calculations> calculations;

    public ImportWorker(
            ImportJobJournal journal,
            JdbcTemplate db,
            TransactionTemplate tx,
            ImportPublication publication,
            ObjectProvider<ImportPublication.Calculations> calculations) {
        this.journal = journal;
        this.db = db;
        this.tx = tx;
        this.publication = publication;
        this.calculations = calculations;
    }

    @Scheduled(fixedDelayString = "${hotspot.imports.poll-ms:10000}")
    public void poll() throws IOException {
        if (calculations.getIfAvailable() == null) return;
        var active =
                db.query("SELECT id FROM import_job WHERE status='RUNNING'", (rs, n) -> rs.getObject(1, UUID.class));
        if (!active.isEmpty()) {
            resume(active.getFirst());
            return;
        }
        var next = journal.claimNext();
        if (next.isPresent()) run(next.get());
    }

    @Override
    public Outcome resume(UUID id) throws IOException {
        var current = journal.find(id);
        if (current.isEmpty()) return Outcome.UNKNOWN_JOB;
        var old = current.get().summary();
        if (old.status() != ImportJobJournal.Status.RUNNING) return Outcome.NOT_INTERRUPTED;
        int claimed = db.update("""
            UPDATE import_job SET worker_generation=worker_generation+1,lease_until=clock_timestamp()+interval '5 minutes',
                stage=CASE WHEN stage='MERGING' THEN 'READING' ELSE stage END
            WHERE id=? AND status='RUNNING' AND lease_until<=clock_timestamp() AND worker_generation=?
            """, id, old.generation());
        if (claimed == 0) return Outcome.BUSY;
        var job = journal.find(id).orElseThrow().summary();
        if (job.generation() != old.generation() + 1) return Outcome.BUSY;
        return run(job);
    }

    private Outcome run(ImportJobJournal.Summary job) throws IOException {
        if (job.stage() == ImportJobJournal.Stage.RECALCULATING) {
            publication.publish(job.id(), job.generation());
            return Outcome.RESUMED_RECALCULATION;
        }
        var input = db.queryForObject(
                """
            SELECT source_ref,source_version,source_encoding,source_delimiter,mapping_snapshot->>'version'
            FROM import_job WHERE id=? AND worker_generation=?
            """,
                (rs, n) -> new Source(
                        Path.of(rs.getString(1)),
                        rs.getString(2),
                        Charset.forName(rs.getString(3)),
                        rs.getString(4).charAt(0),
                        rs.getString(5)),
                job.id(),
                job.generation());
        var source = Objects.requireNonNull(input);
        try (var rows = new PreparedRows()) {
            try {
                if (!"ACCESS_POINTS".equals(job.dataset()) || !"1".equals(source.mapping()))
                    throw new IOException("Unsupported import mapping");
                verify(source);
                new WifiAttempt(db, tx, journal, job, rows).read(source.path(), source.charset(), source.delimiter());
                verify(source);
            } catch (IOException | IllegalArgumentException invalid) {
                journal.fail(job.id(), job.generation(), "Cannot process the stored input");
                discard(job, source);
                throw invalid;
            }
            journal.beginMerge(job.id(), job.generation());
            tx.executeWithoutResult(status -> merge(job, rows));
        }
        discard(job, source);
        publication.publish(job.id(), job.generation());
        return Outcome.REPLAYED_INPUT;
    }

    private void discard(ImportJobJournal.Summary job, Source source) throws IOException {
        db.update("DELETE FROM import_seen WHERE job_id=? AND generation<=?", job.id(), job.generation());
        Files.deleteIfExists(source.path());
    }

    private void merge(ImportJobJournal.Summary job, PreparedRows rows) {
        var counts =
                Objects.requireNonNull(db.execute((ConnectionCallback<WifiImportLoader.MergeResult>) connection -> {
                    try {
                        return new PostgresWifiImportLoader(connection).load(job.id(), rows::next);
                    } catch (IOException failure) {
                        throw new UncheckedIOException(failure);
                    }
                }));
        journal.recordMerge(
                job.id(), job.generation(), new ImportJobJournal.MergeCounts(counts.inserted(), counts.updated()));
    }

    private static void verify(Source source) throws IOException {
        var digest = FileImportLauncher.digest();
        try (var input = new DigestInputStream(Files.newInputStream(source.path()), digest)) {
            input.transferTo(OutputStream.nullOutputStream());
        }
        if (!HexFormat.of().formatHex(digest.digest()).equals(source.version())) throw new IOException("Input changed");
    }

    private record Source(Path path, String version, Charset charset, char delimiter, String mapping) {}
}
