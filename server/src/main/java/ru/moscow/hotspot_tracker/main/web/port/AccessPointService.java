package ru.moscow.hotspot_tracker.main.web.port;

import java.util.List;
import java.util.Optional;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;

/**
 * Access point catalog (FR-CAT). Interface owner: team lead; implementation: data module.
 * Web controllers call this service directly and do not duplicate filters or calculations.
 */
public interface AccessPointService {

    /** Page of points filtered by criteria (FR-CAT-01, FR-CAT-02). */
    Page<AccessPointView> search(CatalogFilter filter, Pageable pageable);

    /** Point card, or empty if the point does not exist. */
    Optional<AccessPointView> findById(long id);

    /** Nearest stops per transport type (FR-CAT-04). */
    List<NearestStop> nearestStops(long id);

    /** Hourly estimated load for a day type (FR-LOAD-01). */
    List<HourlyLoad> loadProfile(long id, DayType dayType);

    /** Points for the map within the filter, at most limit (FR-WEB-03). */
    List<MapPoint> mapPoints(CatalogFilter filter, int limit);

    record AccessPointView(
            long id,
            String name,
            String address,
            String okrug,
            String district,
            TransportType nearestTransport,
            int distanceToStopM,
            double estimatedLoad,
            LoadLevel loadLevel,
            double latitude,
            double longitude) {}

    /** Catalog filters (FR-CAT-02). Empty fields are ignored. */
    record CatalogFilter(
            String okrug,
            String district,
            String query,
            TransportType transportType,
            Integer distanceFrom,
            Integer distanceTo,
            Double loadFrom,
            Double loadTo,
            String status) {}

    record NearestStop(TransportType transportType, String name, int distanceM, int rank) {}

    record HourlyLoad(int hour, double estimatedLoad) {}

    record MapPoint(long id, String name, double latitude, double longitude,
                    double estimatedLoad, LoadLevel loadLevel) {}
}
