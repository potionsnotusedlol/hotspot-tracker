package ru.moscow.hotspot_tracker.main.report;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.UUID;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.scheduling.annotation.Async;
import org.springframework.stereotype.Component;

/**
 * Background report generation. It currently runs in the same application, in the reportExecutor pool.
 * According to the spec this belongs to the worker profile; moving it there does not change the code.
 */
@Component
class ReportWorker {

    private static final Logger LOG = LoggerFactory.getLogger(ReportWorker.class);

    private final ReportJobRepository jobs;
    private final ExcelReportWriter writer;
    private final Path storageDir;

    ReportWorker(
            ReportJobRepository jobs,
            ExcelReportWriter writer,
            @Value("${hotspot.reports.storage-dir}") String storageDir) {
        this.jobs = jobs;
        this.writer = writer;
        this.storageDir = Path.of(storageDir).toAbsolutePath();
    }

    // Any failure must end the job as FAILED: a job left in RUNNING would be polled by the page forever
    @SuppressWarnings("PMD.AvoidCatchingGenericException")
    @Async("reportExecutor")
    void generate(UUID jobId) {
        ReportJob job = jobs.findById(jobId).orElseThrow();
        job.markRunning();
        jobs.save(job);

        Path target = storageDir.resolve(jobId + ".xlsx");
        try {
            writer.write(job.getReportType(), ReportParams.fromQuery(job.getParameters()), target);
            job.markDone(target.toString(), Instant.now());
        } catch (IllegalArgumentException e) {
            // This error text is written for the user and can be shown
            deleteQuietly(target);
            job.markFailed(e.getMessage(), Instant.now());
        } catch (IOException | RuntimeException e) {
            LOG.error("Could not generate report {}", jobId, e);
            deleteQuietly(target);
            job.markFailed("Не удалось сформировать отчёт, попробуйте позже", Instant.now());
        }
        jobs.save(job);
    }

    private static void deleteQuietly(Path file) {
        try {
            Files.deleteIfExists(file);
        } catch (IOException e) {
            LOG.warn("Could not delete report file {}", file, e);
        }
    }
}
