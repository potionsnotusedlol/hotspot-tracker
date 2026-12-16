package ru.moscow.hotspot_tracker.audit.dto;

import java.util.List;

/**
 * Page of the audit journal, newest first (FR-AUTH-08).
 */
public record AuditPageResponse(
        List<AuditEventResponse> content,
        int page,
        int size,
        long totalElements,
        int totalPages
) {
}
