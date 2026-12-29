package ru.moscow.hotspot_tracker.audit.dto;

import java.time.Instant;
import java.util.UUID;
import ru.moscow.hotspot_tracker.audit.AuditAction;

public record AuditEventResponse(
        UUID id,
        UUID actorId,
        AuditAction action,
        String targetType,
        String targetId,
        String detail,
        Instant createdAt) {}
