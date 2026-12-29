package ru.moscow.hotspot_tracker.main.web.port;

import java.util.List;
import ru.moscow.hotspot_tracker.main.web.port.AccessPointService.AccessPointView;

/**
 * Statistics for access points (FR-STAT). Owner: data module (#2); the web shows the result as is.
 */
public interface StatsService {

    /** Number of points per administrative area (FR-STAT-01). */
    List<AdmAreaCount> byAdmArea();

    /** Number of points per district of the selected administrative area (FR-STAT-01). */
    List<DistrictCount> byDistrict(String admArea);

    /**
     * Distribution by distance to the nearest stop (FR-STAT-02, FR-STAT-03).
     * transportType = null means all transport types.
     */
    List<DistanceBucket> byStopDistance(TransportType transportType);

    /** Top points by estimated load (FR-STAT-04). */
    List<AccessPointView> topByLoad(int limit);

    /** Top districts by the average estimated load of their points (FR-STAT-04). */
    List<DistrictLoad> topDistrictsByLoad(int limit);

    record AdmAreaCount(String admArea, long count) {}

    record DistrictCount(String district, long count) {}

    record DistanceBucket(String label, long count) {}

    record DistrictLoad(String admArea, String district, long count, double averageLoad) {}
}
