package ru.moscow.hotspot_tracker.load.dto;

import java.time.Instant;
import java.util.List;

/**
 * Load of one access point by hours (FR-LOAD-01). For an {@code INACTIVE} or not yet calculated point
 * {@code weekday}, {@code weekend}, {@code thresholds} and {@code calculatedAt} are {@code null}.
 *
 * @param modelVersion version of the parameters the values were calculated with
 */
public record LoadProfile(
        List<HourLoad> weekday,
        List<HourLoad> weekend,
        LoadThresholds thresholds,
        String modelVersion,
        Instant calculatedAt) {}
