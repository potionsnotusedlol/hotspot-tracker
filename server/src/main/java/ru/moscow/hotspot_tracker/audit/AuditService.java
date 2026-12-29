package ru.moscow.hotspot_tracker.audit;

import java.util.Map;
import java.util.UUID;
import ru.moscow.hotspot_tracker.audit.dto.AuditPageResponse;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;

/**
 * Writes and reads the audit journal (FR-AUTH-08).
 * Import, report generation and model-parameter changes call {@link #record} when those operations exist.
 */
public interface AuditService {

    void record(UUID actorId, AuditAction action, String targetType, String targetId, Map<String, ?> details);

    /**
     * Newest first. Only an administrator may read the journal.
     */
    AuditPageResponse list(AuthenticatedUser actor, AuditQuery query);
}
