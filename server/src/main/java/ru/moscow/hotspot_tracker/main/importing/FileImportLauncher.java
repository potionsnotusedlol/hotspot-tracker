package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.nio.charset.Charset;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HexFormat;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.Role;

@Service
public class FileImportLauncher implements ImportLauncher {
    static final long LIMIT = 5368709120L;
    static final Set<String> DATASETS = Set.of("ACCESS_POINTS", "HOUSES", "GROUND_STOPS", "MCD_EXITS", "METRO_EXITS");
    private final ImportJobJournal journal;
    private final JdbcTemplate db;
    private final Path directory;
    private final org.springframework.beans.factory.ObjectProvider<ImportPublication.Calculations> calculations;

    public FileImportLauncher(
            ImportJobJournal journal,
            JdbcTemplate db,
            org.springframework.beans.factory.ObjectProvider<ImportPublication.Calculations> calculations,
            @Value("${hotspot.imports.directory:../var/imports}") String directory) {
        this.journal = journal;
        this.db = db;
        this.calculations = calculations;
        this.directory = Path.of(directory).toAbsolutePath().normalize();
    }

    @Override
    public Receipt submitAdmin(AuthenticatedUser actor, Submission s) throws IOException {
        if (actor == null) throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Sign in required");
        if (actor.role() != Role.ADMIN) throw new ApiException(403, ErrorCode.FORBIDDEN, "Administrator required");
        return submit(actor.id(), s);
    }

    @Override
    public Receipt submitCli(Submission s) throws IOException {
        return submit(null, s);
    }

    @Override
    public Receipt submitScheduled(Submission s) throws IOException {
        return submit(null, s);
    }

    static MessageDigest digest() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException missing) {
            throw new IllegalStateException(missing);
        }
    }

    static ApiException conflict() {
        return new ApiException(409, ErrorCode.IMPORT_IN_PROGRESS, "An import is already active");
    }

    private Receipt submit(UUID actor, Submission s) throws IOException {
        if (s == null || s.content() == null) throw invalid();
        Files.createDirectories(directory);
        Path file = Files.createTempFile(directory, "source-", ".csv");
        boolean retain = false;
        try {
            String version = store(file, s);
            String dataset = s.dataset();
            String name = s.fileName();
            if (dataset == null
                    || !DATASETS.contains(dataset)
                    || name == null
                    || name.isBlank()
                    || name.length() > 255
                    || name.contains("/")
                    || name.contains("\\")
                    || ".".equals(name)
                    || "..".equals(name)
                    || name.matches("(?i).*\\.(zip|gz|rar|7z|tar)$")) throw invalid();
            var options = new CsvFormatResolver.Options(
                    Optional.ofNullable(s.encoding()).map(Charset::forName),
                    Optional.ofNullable(s.delimiter()),
                    65536,
                    20);
            if (Boolean.TRUE.equals(db.queryForObject(
                    "SELECT EXISTS(SELECT FROM import_job WHERE dataset=? AND status IN ('PENDING','RUNNING'))",
                    Boolean.class,
                    dataset))) throw conflict();
            var format = new CsvFormatResolver().resolve(file, options);
            var headers = ImportFiles.headers(file, format.charset(), format.delimiter(), dataset);
            if (!"ACCESS_POINTS".equals(dataset)
                    || calculations.getIfAvailable() == null
                    || !Boolean.TRUE.equals(db.queryForObject(
                            "SELECT EXISTS(SELECT FROM adm_area) AND EXISTS(SELECT FROM district)", Boolean.class)))
                throw new ApiException(503, ErrorCode.IMPORT_UNAVAILABLE, "Dataset processing is unavailable");
            var input = new ImportJobJournal.Input(
                    file.toString(),
                    version,
                    format.charset().name(),
                    String.valueOf(format.delimiter()),
                    headers,
                    "{\"version\":1}");
            retain = true;
            var id = journal.enqueue(dataset, name, actor, input);
            if (id.isEmpty()) {
                retain = false;
                throw conflict();
            }
            var job = journal.find(id.get()).orElseThrow().summary();
            return new Receipt(job.id(), dataset, name, job.createdAt());
        } catch (IllegalArgumentException | CsvFormatResolver.FormatResolutionException failure) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED, "Invalid CSV", java.util.Map.of(), failure);
        } finally {
            if (!retain) ImportFiles.remove(file);
        }
    }

    private static ApiException invalid() {
        return new ApiException(400, ErrorCode.VALIDATION_FAILED, "Invalid import parameters or CSV header");
    }

    private static String store(Path file, Submission s) throws IOException {
        var digest = digest();

        try (var output = Files.newOutputStream(file)) {
            long total = 0;
            byte[] buffer = new byte[65536];
            int n = s.content().read(buffer);
            while (n != -1) {
                total += n;
                if (total > LIMIT) throw new ApiException(413, ErrorCode.FILE_TOO_LARGE, "CSV exceeds the size limit");
                digest.update(buffer, 0, n);
                output.write(buffer, 0, n);
                n = s.content().read(buffer);
            }
        }
        return HexFormat.of().formatHex(digest.digest());
    }
}
