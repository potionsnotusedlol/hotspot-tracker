package ru.moscow.hotspot_tracker.main.web.port;

import java.util.List;
import ru.moscow.hotspot_tracker.main.web.port.AccessPointService.AccessPointView;
import ru.moscow.hotspot_tracker.main.web.port.TransportType;

/**
 * Statistics for access points (FR-STAT). Owner: data module (#2); the web shows the result as is.
 */
public interface StatsService {

    /** Number of points per administrative okrug (FR-STAT-01). */
    List<OkrugCount> byOkrug();

    /** Number of points per district of the selected okrug (FR-STAT-01). */
    List<DistrictCount> byDistrict(String okrug);

    /**
     * Distribution by distance to the nearest stop (FR-STAT-02, FR-STAT-03).
     * transportType = null means all transport types.
     */
    List<DistanceBucket> byStopDistance(TransportType transportType);

    /** Top points by estimated load (FR-STAT-04). */
    List<AccessPointView> topByLoad(int limit);

    /** Top districts by the average estimated load of their points (FR-STAT-04). */
    List<DistrictLoad> topDistrictsByLoad(int limit);

    record OkrugCount(String okrug, long count) {}

    record DistrictCount(String district, long count) {}

    record DistanceBucket(String label, long count) {}

    record DistrictLoad(String okrug, String district, long count, double averageLoad) {}
}
