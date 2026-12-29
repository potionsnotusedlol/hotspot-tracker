package ru.moscow.hotspot_tracker.audit;

import java.time.Duration;
import java.time.Instant;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;
import org.springframework.transaction.annotation.Transactional;

/** Deletes expired journal rows, including their actor identifiers (NFR-SEC-07). */
@Component
public class AuditLogCleanup {

    private final AuditEventRepository events;
    private final Duration retention;

    public AuditLogCleanup(AuditEventRepository events, @Value("${app.audit.retention:P90D}") Duration retention) {
        this.events = events;
        this.retention = retention;
    }

    @Scheduled(cron = "0 20 3 * * *")
    @Transactional
    public void deleteExpired() {
        events.deleteByCreatedAtBefore(Instant.now().minus(retention));
    }
}
