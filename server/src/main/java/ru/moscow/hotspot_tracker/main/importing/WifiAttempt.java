package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.Reader;
import java.io.StringWriter;
import java.nio.charset.Charset;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.transaction.support.TransactionTemplate;

final class WifiAttempt {
    private final JdbcTemplate db;
    private final TransactionTemplate tx;
    private final ImportJobJournal journal;
    private final ImportJobJournal.Summary job;
    private final PreparedRows rows;
    private final PostgresRowValidator validator;
    private final PostgresAreaResolver areas;
    private final DefaultCsvValueNormalizer normalizer = new DefaultCsvValueNormalizer();
    private final CsvColumnMapper mapper = new CsvColumnMapper();
    private CsvColumnMapper.ResolvedMapping mapping;
    private boolean corrected;
    private final List<CsvRecordReader.Record> batch = new java.util.ArrayList<>();
    private int characters;
    private long read;
    private long rejected;
    private long skipped;
    private char separator;

    WifiAttempt(
            JdbcTemplate db,
            TransactionTemplate tx,
            ImportJobJournal journal,
            ImportJobJournal.Summary job,
            PreparedRows rows) {
        this.db = db;
        this.tx = tx;
        this.journal = journal;
        this.job = job;
        this.rows = rows;
        validator = new PostgresRowValidator(db, job.dataset(), job.generation());
        areas = new PostgresAreaResolver(db);
    }

    void read(Path file, Charset charset, char delimiter) throws IOException {
        separator = delimiter;
        new CsvRecordReader().read(file, charset, delimiter, 1000000, 4000000, this::accept, this::malformed);
        flush();
        if (read < job.progress().rowsRead()) throw new IllegalStateException("Input shorter than checkpoint");
        checkpoint(null);
    }

    private void accept(CsvRecordReader.Record record) throws IOException {
        batch.add(record);
        characters += record.fields().stream().mapToInt(String::length).sum();
        if (batch.size() >= 100 || characters >= 1000000) flush();
    }

    private void flush() throws IOException {
        if (batch.isEmpty()) return;
        try {
            tx.executeWithoutResult(status -> {
                for (var record : batch) {
                    try {
                        process(record);
                    } catch (IOException failed) {
                        throw new java.io.UncheckedIOException(failed);
                    }
                }
                checkpoint(null);
            });
        } catch (java.io.UncheckedIOException failed) {
            throw new IOException("Unable to spool prepared rows", failed);
        }
        batch.clear();
        characters = 0;
    }

    private void process(CsvRecordReader.Record record) throws IOException {
        if (record.number() == 1) {
            var header = ImportFiles.original(record.fields());
            corrected = header.size() != record.fields().size();
            var columns = ImportFiles.WIFI.entrySet().stream()
                    .map(e -> new CsvColumnMapper.ColumnMapping(e.getKey(), e.getValue()))
                    .toList();
            mapping = mapper.resolve(
                    new CsvColumnMapper.Options(
                            "ACCESS_POINTS", columns, 2, header.getLast().isEmpty()),
                    new CsvRecordReader.Record(1, record.sourceLine(), header));
            return;
        }
        if (record.number() == 2) return;
        read++;
        List<String> fields = record.fields();
        if (corrected && fields.size() >= 2)
            fields = fields.subList(2, fields.size()).stream()
                    .map(WifiAttempt::unescape)
                    .toList();
        try {
            var mapped = mapper.map(mapping, new CsvRecordReader.Record(record.number(), record.sourceLine(), fields));
            var decision = validator.validate(job.id(), mapped);
            if (decision.outcome() == CsvRowValidator.Outcome.SKIP_OUTSIDE_MOSCOW) {
                skipped++;
            } else if (decision.outcome() == CsvRowValidator.Outcome.REJECT) {
                reject(record.sourceLine(), fields, decision.field(), decision.message());
                return;
            } else {
                var result = normalizer.normalize(job.dataset(), mapped);
                if (result.record() == null) {
                    reject(record.sourceLine(), fields, result.field(), result.message());
                    return;
                }
                enrich(result.record());
            }
        } catch (CsvColumnMapper.RecordMappingException failure) {
            reject(record.sourceLine(), fields, null, failure.reason().name());
            return;
        }
        if (read == job.progress().rowsRead()) checkpoint(null);
    }

    private void enrich(CsvColumnMapper.MappedRecord row) throws IOException {
        var v = new LinkedHashMap<>(row.values());
        v.computeIfPresent("longitude", (key, value) -> value.replace(',', '.'));
        v.computeIfPresent("latitude", (key, value) -> value.replace(',', '.'));
        var point = new AdministrativeAreaResolver.Point(
                row.sourceLine(), Double.parseDouble(v.get("longitude")), Double.parseDouble(v.get("latitude")));
        var area = areas.resolve(List.of(point)).getFirst();
        if (area.admAreaId() != null) v.put("adm_area_id", area.admAreaId().toString());
        if (area.districtId() != null) v.put("district_id", area.districtId().toString());
        rows.add(new CsvColumnMapper.MappedRecord(row.number(), row.sourceLine(), v));
    }

    private void malformed(CsvRecordReader.RejectedRecord bad, Reader source) throws IOException {
        flush();
        if (bad.number() <= 2) throw new IOException("Malformed header");
        read++;
        var text = new StringWriter();
        source.transferTo(text);
        reject(bad.sourceLine(), List.of(text.toString()), null, bad.reason().name());
    }

    private static boolean unsafe(String s) {
        return !s.isEmpty() && "=+-@\t\r'".indexOf(s.charAt(0)) >= 0 && !s.matches("[+-]?[0-9]+([.,][0-9]+)?");
    }

    private static String unescape(String s) {
        return s.startsWith("'") && unsafe(s.substring(1)) ? s.substring(1) : s;
    }

    private void reject(long line, List<String> fields, String field, String message) {
        rejected++;
        String source = ImportFiles.csv(
                fields.stream().map(s -> unsafe(s) ? "'" + s : s).toList(), separator);
        String original = ImportFiles.WIFI.entrySet().stream()
                .filter(e -> e.getValue().equals(field))
                .map(java.util.Map.Entry::getKey)
                .findFirst()
                .orElse(null);
        checkpoint(() -> {
            if (read <= job.progress().rowsRead()) {
                if (!Boolean.TRUE.equals(
                        db.queryForObject("""
                    SELECT EXISTS(SELECT FROM import_rejection WHERE job_id=? AND source_line=?
                        AND field IS NOT DISTINCT FROM ? AND message=? AND source_row=?)
                    """, Boolean.class, job.id(), line, original, message, source)))
                    throw new IllegalStateException("Rejection differs from checkpoint");
            } else {
                db.update(
                        "INSERT INTO import_rejection(job_id,source_line,field,message,source_row) VALUES(?,?,?,?,?)",
                        job.id(),
                        line,
                        original,
                        message,
                        source);
            }
        });
    }

    private void checkpoint(Runnable rejection) {
        var progress = new ImportJobJournal.Progress(read, rejected, skipped);
        if (read == job.progress().rowsRead() && !progress.equals(job.progress()))
            throw new IllegalStateException("Progress differs from checkpoint");
        tx.executeWithoutResult(status -> {
            if (db.update("""
                UPDATE import_job SET lease_until=clock_timestamp()+interval '5 minutes'
                WHERE id=? AND worker_generation=? AND lease_until>clock_timestamp() AND stage='READING'
                """, job.id(), job.generation()) != 1) throw new IllegalStateException("Lost ownership");
            if (rejection != null) rejection.run();
            if (read >= job.progress().rowsRead()) journal.recordProgress(job.id(), job.generation(), progress);
        });
    }
}
