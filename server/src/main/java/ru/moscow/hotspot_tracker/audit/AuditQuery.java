package ru.moscow.hotspot_tracker.audit;

import java.time.Instant;
import java.util.UUID;

/** Validated filters for one page of the audit journal. */
public record AuditQuery(AuditAction action, UUID actorId, Instant from, Instant to, int page, int size) {}
