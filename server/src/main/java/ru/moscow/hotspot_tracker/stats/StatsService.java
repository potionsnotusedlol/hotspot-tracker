package ru.moscow.hotspot_tracker.stats;

import java.util.List;
import ru.moscow.hotspot_tracker.stats.dto.AdmAreaStats;
import ru.moscow.hotspot_tracker.stats.dto.DistrictStats;
import ru.moscow.hotspot_tracker.stats.dto.StopDistanceStats;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Statistics (FR-STAT-01..04), the rules of the {@code stats} operations of {@code docs/openapi.yaml}. Only
 * {@code ACTIVE} and {@code UNKNOWN} points are counted.
 *
 * <p>The top of access points by load (FR-STAT-04) is {@code AccessPointService.search} sorted by
 * {@code PEAK_LOAD}; the top of districts is sorted by the caller from {@link #byDistrict}.
 */
public interface StatsService {

    /** Every administrative area sorted by name, also with zero counts. The same for every role. */
    List<AdmAreaStats> byAdmArea();

    /**
     * Every district sorted by name, also with zero counts.
     *
     * @param admAreaId only the districts of this area, {@code null} for all; an unknown id gives an empty list
     */
    List<DistrictStats> byDistrict(Role viewer, Integer admAreaId);

    /** Distribution by the distance to the nearest stop. USER and above, 401 for a guest. */
    StopDistanceStats byStopDistance(Role viewer);
}
