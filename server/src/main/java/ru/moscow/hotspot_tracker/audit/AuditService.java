package ru.moscow.hotspot_tracker.audit;

import java.util.UUID;

/**
 * Writes the audit journal (FR-AUTH-08).
 * Import, report generation and model-parameter changes call the same method when those operations exist.
 */
public interface AuditService {

    void record(UUID actorId, AuditAction action, String targetType, String targetId, String detail);
}
