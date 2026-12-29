package ru.moscow.hotspot_tracker.catalog.dto;

import ru.moscow.hotspot_tracker.domain.AccessPointStatus;

/**
 * A point in lists. {@code admArea} and {@code district} are {@code null} for points outside every border.
 *
 * @param accessPointCount physical devices at the location
 * @param extended {@code null} for a guest: the three fields are then absent from the response, not null
 */
public record AccessPointSummary(
        long id,
        String name,
        String address,
        AdmArea admArea,
        District district,
        GeoPoint location,
        AccessPointStatus status,
        int accessPointCount,
        int coverageRadiusM,
        ExtendedInfo extended) {}
