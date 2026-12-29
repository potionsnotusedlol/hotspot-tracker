package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.OutputStream;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.sql.SQLException;
import java.time.ZoneId;
import java.util.Locale;
import java.util.Optional;
import java.util.UUID;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

@Service
public class PostgresImportReport implements ImportReportService {
    private final ImportJobJournal journal;
    private final JdbcTemplate db;

    public PostgresImportReport(ImportJobJournal journal, JdbcTemplate db) {
        this.journal = journal;
        this.db = db;
    }

    @Override
    public Optional<Report> report(UUID id) {
        return journal.find(id).map(d -> {
            var p = d.summary().progress();
            var counts = d.summary().counts();
            return new Report(
                    p.rowsRead(),
                    counts == null ? null : counts.inserted(),
                    counts == null ? null : counts.updated(),
                    p.rejected(),
                    p.skippedOutsideMoscow(),
                    d.errors().stream()
                            .map(e -> new ErrorEntry(e.line(), e.field(), e.message()))
                            .toList());
        });
    }

    @Override
    public Download rejected(UUID id) {
        return db
                .query(
                        """
            SELECT dataset,created_at,finished_at,clock_timestamp()>finished_at+interval '720 hours'
            FROM import_job WHERE id=?
            """,
                        (rs, n) -> {
                            if (rs.getTimestamp(3) == null) return new Download(Availability.NOT_FINISHED, null, null);
                            if (rs.getBoolean(4)) return new Download(Availability.EXPIRED, null, null);
                            var date = rs.getTimestamp(2)
                                    .toInstant()
                                    .atZone(ZoneId.of("Europe/Moscow"))
                                    .toLocalDate();
                            String file = "rejected-"
                                    + rs.getString(1).toLowerCase(Locale.ROOT).replace('_', '-') + "-" + date + ".csv";
                            return new Download(Availability.READY, file, out -> write(id, out));
                        },
                        id)
                .stream()
                .findFirst()
                .orElse(new Download(Availability.UNKNOWN_JOB, null, null));
    }

    private void write(UUID id, OutputStream output) throws IOException, SQLException {
        var writer = new OutputStreamWriter(output, StandardCharsets.UTF_8);
        try (var connection =
                java.util.Objects.requireNonNull(db.getDataSource()).getConnection()) {
            connection.setAutoCommit(false);
            connection.setTransactionIsolation(java.sql.Connection.TRANSACTION_REPEATABLE_READ);
            try (var headers = connection.prepareStatement("""
                SELECT source_headers,source_delimiter FROM import_job
                WHERE id=? AND clock_timestamp()<=finished_at+interval '720 hours'
                """)) {
                headers.setObject(1, id);
                String delimiter;
                try (var rs = headers.executeQuery()) {
                    if (!rs.next()) throw new IOException("Export is unavailable");
                    delimiter = rs.getString(2);
                    writer.write(0xfeff);
                    for (String header : (String[]) rs.getArray(1).getArray()) {
                        writer.write("import_line" + delimiter + "import_error" + delimiter + header + "\r\n");
                    }
                }
                try (var rows = connection.prepareStatement(
                        "SELECT source_line,message,source_row FROM import_rejection WHERE job_id=? ORDER BY source_line")) {
                    rows.setFetchSize(100);
                    rows.setObject(1, id);
                    try (var rs = rows.executeQuery()) {
                        while (rs.next()) {
                            writer.write(rs.getLong(1) + delimiter + "\""
                                    + rs.getString(2).replace("\"", "\"\"") + "\"" + delimiter + rs.getString(3)
                                    + "\r\n");
                        }
                    }
                }
                writer.flush();
            } finally {
                connection.rollback();
            }
        }
    }

    @Transactional
    @Scheduled(cron = "${hotspot.imports.cleanup-cron:0 10 * * * *}")
    public void expire() {
        db.update("""
            UPDATE import_rejection SET source_row=NULL WHERE source_row IS NOT NULL AND job_id IN
            (SELECT id FROM import_job WHERE finished_at < now()-interval '720 hours')
            """);
        db.update(
                "UPDATE import_job SET source_headers=NULL WHERE source_headers IS NOT NULL AND finished_at < now()-interval '720 hours'");
    }
}
