package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.net.URI;
import java.sql.SQLException;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import org.springframework.http.HttpHeaders;
import org.springframework.http.ResponseEntity;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.security.core.annotation.AuthenticationPrincipal;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;
import org.springframework.web.multipart.MultipartFile;
import org.springframework.web.servlet.mvc.method.annotation.StreamingResponseBody;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

@RestController
@RequestMapping("/api/v1/admin/imports")
@PreAuthorize("hasRole('ADMIN')")
public class ImportController {
    private final FileImportLauncher launcher;
    private final ImportJobJournal journal;
    private final ImportReportService report;
    private final JdbcTemplate db;

    public ImportController(
            FileImportLauncher launcher, ImportJobJournal journal, ImportReportService report, JdbcTemplate db) {
        this.launcher = launcher;
        this.journal = journal;
        this.report = report;
        this.db = db;
    }

    @PostMapping(consumes = "multipart/form-data")
    public ResponseEntity<Map<String, Object>> submit(
            @AuthenticationPrincipal AuthenticatedUser actor,
            @RequestParam(required = false) MultipartFile file,
            @RequestParam(required = false) String dataset,
            @RequestParam(required = false) String encoding,
            @RequestParam(required = false) String delimiter)
            throws IOException {
        if (file == null) throw invalid();
        if (file.getSize() > FileImportLauncher.LIMIT)
            throw new ApiException(413, ErrorCode.FILE_TOO_LARGE, "CSV exceeds the size limit");
        if (delimiter != null && delimiter.length() != 1) throw invalid();
        try (var stream = file.getInputStream()) {
            var receipt = launcher.submitAdmin(
                    actor,
                    new ImportLauncher.Submission(
                            dataset,
                            file.getOriginalFilename(),
                            stream,
                            encoding,
                            delimiter == null ? null : delimiter.charAt(0)));
            return ResponseEntity.accepted()
                    .location(URI.create("/api/v1/admin/imports/" + receipt.id()))
                    .body(Map.of(
                            "id",
                            receipt.id(),
                            "dataset",
                            receipt.dataset(),
                            "fileName",
                            receipt.fileName(),
                            "status",
                            "PENDING",
                            "createdAt",
                            receipt.createdAt()));
        }
    }

    private static ApiException invalid() {
        return new ApiException(400, ErrorCode.VALIDATION_FAILED, "Invalid import parameters");
    }

    @GetMapping
    public Map<String, Object> list(
            @RequestParam Optional<String> dataset,
            @RequestParam Optional<ImportJobJournal.Status> status,
            @RequestParam(defaultValue = "0") int page,
            @RequestParam(defaultValue = "20") int size) {
        if (page < 0
                || page > 10000
                || size < 1
                || size > 100
                || dataset.filter(d -> !FileImportLauncher.DATASETS.contains(d)).isPresent()) throw invalid();
        var result = journal.list(dataset, status, page, size);
        return Map.of(
                "content",
                result.content().stream().map(this::summary).toList(),
                "page",
                page,
                "size",
                size,
                "totalElements",
                result.totalElements(),
                "totalPages",
                Math.ceilDiv(result.totalElements(), size));
    }

    private Map<String, Object> summary(ImportJobJournal.Summary job) {
        Map<String, Object> values = new LinkedHashMap<>();
        values.put("id", job.id());
        values.put("fileName", job.fileName());
        values.put("dataset", job.dataset());
        values.put("createdAt", job.createdAt());
        values.put("startedAt", job.startedAt());
        values.put("finishedAt", job.finishedAt());
        values.put(
                "startedBy",
                job.actorId() == null
                        ? null
                        : db.queryForObject("SELECT email FROM app_user WHERE id=?", String.class, job.actorId()));
        values.put("status", job.status());
        values.put("stage", job.stage());
        values.put("failureReason", job.failureReason());
        values.put("rowsRead", job.progress().rowsRead());
        values.put("rejected", job.progress().rejected());
        values.put("skippedOutsideMoscow", job.progress().skippedOutsideMoscow());
        values.put("inserted", job.counts() == null ? null : job.counts().inserted());
        values.put("updated", job.counts() == null ? null : job.counts().updated());
        return values;
    }

    @GetMapping("/{id}")
    public Map<String, Object> details(@PathVariable UUID id) {
        var info = journal.find(id).orElseThrow(ImportController::missing);
        var result = summary(info.summary());
        result.put("errors", info.errors());
        return result;
    }

    private static ApiException missing() {
        return new ApiException(404, ErrorCode.NOT_FOUND, "Unknown import");
    }

    @GetMapping("/{id}/rejected")
    public ResponseEntity<StreamingResponseBody> rejected(@PathVariable UUID id) throws SQLException {
        var download = report.rejected(id);
        return switch (download.availability()) {
            case UNKNOWN_JOB -> throw missing();
            case NOT_FINISHED -> throw new ApiException(409, ErrorCode.IMPORT_NOT_FINISHED, "Import is running");
            case EXPIRED -> throw new ApiException(410, ErrorCode.REJECTED_FILE_EXPIRED, "Export has expired");
            case READY ->
                ResponseEntity.ok()
                        .header(HttpHeaders.CONTENT_DISPOSITION, "attachment; filename=\"" + download.fileName() + "\"")
                        .header(HttpHeaders.CONTENT_TYPE, "text/csv;charset=UTF-8")
                        .body(output -> {
                            try {
                                download.content().writeTo(output);
                            } catch (SQLException failure) {
                                throw new IOException("Export failed", failure);
                            }
                        });
        };
    }
}
