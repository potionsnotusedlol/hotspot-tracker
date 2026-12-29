package ru.moscow.hotspot_tracker.catalog.dto;

import java.time.Instant;
import java.time.LocalDate;

/**
 * Card of an access point (FR-CAT-04).
 *
 * @param loadCalculatedAt {@code null} for a guest and when the load is not calculated
 */
public record AccessPoint(
        AccessPointSummary summary,
        String externalId,
        String networkName,
        String accessType,
        LocalDate sourceUpdatedAt,
        Instant loadCalculatedAt) {}
