package ru.moscow.hotspot_tracker.main.report;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.UUID;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.boot.context.event.ApplicationReadyEvent;
import org.springframework.context.event.EventListener;
import org.springframework.core.task.TaskRejectedException;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.security.access.AccessDeniedException;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

/**
 * Reports: queueing, status, download (FR-REP-06). The owner sees their own reports,
 * an administrator sees all of them. Someone else's report looks like a missing one, so ids are not revealed.
 */
@Service
public class ReportService {

    private static final Logger LOG = LoggerFactory.getLogger(ReportService.class);

    private final ReportJobRepository jobs;
    private final ReportWorker worker;

    ReportService(ReportJobRepository jobs, ReportWorker worker) {
        this.jobs = jobs;
        this.worker = worker;
    }

    /** Queues the report and immediately returns the job in PENDING status. */
    public ReportJob request(ReportType type, ReportParams params, UUID owner, boolean admin) {
        if (type.adminOnly() && !admin) {
            throw new AccessDeniedException("Этот отчёт доступен только администратору");
        }
        params.validate(type);
        ReportJob job = jobs.save(new ReportJob(UUID.randomUUID(), type, params.toQuery(), owner, Instant.now()));
        enqueue(job);
        return job;
    }

    /**
     * Submits the job to the generation pool. If the queue is full, the job immediately gets FAILED status
     * instead of staying in PENDING, otherwise the page would poll it forever.
     */
    private void enqueue(ReportJob job) {
        try {
            worker.generate(job.getId());
        } catch (TaskRejectedException e) {
            if (LOG.isWarnEnabled()) {
                LOG.warn("Report queue is full, job {} rejected", job.getId());
            }
            job.markFailed("Очередь отчётов заполнена, попробуйте через несколько минут", Instant.now());
            jobs.save(job);
        }
    }

    /**
     * After a restart, jobs in PENDING and RUNNING are queued again.
     * Without this they would stay unfinished forever.
     */
    @EventListener(ApplicationReadyEvent.class)
    void requeueUnfinished() {
        for (ReportJob job : jobs.findByStatusIn(List.of(ReportStatus.PENDING, ReportStatus.RUNNING))) {
            job.markPending();
            jobs.save(job);
            enqueue(job);
        }
    }

    public List<ReportJob> listFor(UUID owner) {
        return jobs.findTop20ByUserIdOrderByCreatedAtDesc(owner);
    }

    public ReportJob find(UUID id, UUID user, boolean admin) {
        ReportJob job = jobs.findById(id).orElseThrow(() -> new NoSuchElementException("Отчёт не найден"));
        if (!admin && !job.getUserId().equals(user)) {
            throw new NoSuchElementException("Отчёт не найден");
        }
        return job;
    }

    /** Path to the finished file. Until the report is ready, there is no file. */
    public Path readyFile(UUID id, UUID user, boolean admin) {
        ReportJob job = find(id, user, admin);
        if (job.getStatus() != ReportStatus.DONE) {
            throw new NoSuchElementException("Отчёт ещё не готов");
        }
        return Path.of(job.getFilePath());
    }

    /** Deletes expired reports together with their files (FR-REP-07). Runs every night. */
    @Scheduled(cron = "0 30 3 * * *")
    @Transactional
    public void removeExpired() {
        for (ReportJob job : jobs.findByExpiresAtBefore(Instant.now())) {
            if (job.getFilePath() != null) {
                try {
                    Files.deleteIfExists(Path.of(job.getFilePath()));
                } catch (IOException e) {
                    if (LOG.isWarnEnabled()) {
                        LOG.warn("Could not delete expired report file {}", job.getFilePath(), e);
                    }
                }
            }
            jobs.delete(job);
        }
    }
}
