package ru.moscow.hotspot_tracker.load.dto;

import java.time.Instant;

/**
 * The current parameters and what the loads shown now were calculated with (FR-LOAD-06).
 *
 * @param updatedAt {@code null} while the values come from the server configuration, as {@code updatedBy}
 * @param calculatedVersion {@code null} before the first calculation, as {@code calculatedAt}
 */
public record ModelParams(
        ModelParamValues values,
        String version,
        Instant updatedAt,
        String updatedBy,
        String calculatedVersion,
        Instant calculatedAt) {}
