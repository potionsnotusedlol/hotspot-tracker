package ru.moscow.hotspot_tracker.stats.dto;

import ru.moscow.hotspot_tracker.catalog.dto.AdmArea;

/** Counts of one administrative area, {@code null} for the points without one. */
public record AdmAreaStats(AdmArea admArea, int locationCount, int accessPointCount) {}
