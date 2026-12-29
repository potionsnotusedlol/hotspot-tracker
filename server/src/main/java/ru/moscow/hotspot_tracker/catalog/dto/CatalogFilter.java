package ru.moscow.hotspot_tracker.catalog.dto;

import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.TransportType;

/**
 * Filters of the catalog (FR-CAT-02), combined with AND. A {@code null} component does not filter.
 *
 * @param query non-exact address search
 * @param status {@code null} keeps {@code ACTIVE} and {@code UNKNOWN} points only
 * @param transportType kind of the nearest stop, USER and above
 * @param distanceTo meters to the nearest stop (of {@code transportType} if given), USER and above
 * @param loadFrom lower bound of the peak load, people per device, USER and above
 * @param loadTo upper bound of the peak load, people per device, USER and above
 */
public record CatalogFilter(
        String query,
        Integer admAreaId,
        Integer districtId,
        AccessPointStatus status,
        TransportType transportType,
        Integer distanceTo,
        Double loadFrom,
        Double loadTo) {

    /** The catalog without filters. */
    public static CatalogFilter none() {
        return new CatalogFilter(null, null, null, null, null, null, null, null);
    }
}
