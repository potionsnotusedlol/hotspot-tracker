package ru.moscow.hotspot_tracker.audit;

import ru.moscow.hotspot_tracker.audit.dto.AuditPageResponse;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;

import java.util.UUID;

/**
 * Writes and reads the audit journal (FR-AUTH-08).
 * Import, report generation and model-parameter changes call {@link #record} when those operations exist.
 * Retention of actor identifiers is NFR-SEC-07 and is not decided here.
 */
public interface AuditService {

    void record(UUID actorId, AuditAction action, String targetType, String targetId, String detail);

    /**
     * Newest first. Only an administrator may read the journal.
     */
    AuditPageResponse list(AuthenticatedUser actor, int page, int size);
}
