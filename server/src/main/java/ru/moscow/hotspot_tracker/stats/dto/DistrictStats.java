package ru.moscow.hotspot_tracker.stats.dto;

import ru.moscow.hotspot_tracker.catalog.dto.AdmArea;
import ru.moscow.hotspot_tracker.catalog.dto.District;

/**
 * Counts of one district.
 *
 * @param avgPeakLoad {@code null} for a guest (absent from the response) and when nothing is calculated
 */
public record DistrictStats(
        District district, AdmArea admArea, int locationCount, int accessPointCount, Double avgPeakLoad) {}
