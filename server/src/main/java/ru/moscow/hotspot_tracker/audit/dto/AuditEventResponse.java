package ru.moscow.hotspot_tracker.audit.dto;

import ru.moscow.hotspot_tracker.audit.AuditAction;

import java.time.Instant;
import java.util.UUID;

public record AuditEventResponse(
        UUID id,
        UUID actorId,
        AuditAction action,
        String targetType,
        String targetId,
        String detail,
        Instant createdAt
) {
}
