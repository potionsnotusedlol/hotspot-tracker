package ru.moscow.hotspot_tracker.catalog.dto;

import java.util.List;
import ru.moscow.hotspot_tracker.domain.TransportType;

/**
 * A ground transport stop or a rail station around an access point.
 *
 * @param distanceM meters, to the nearest exit that is not closed for rail
 * @param line rail line or {@code null}
 * @param exitName the nearest exit of a rail station or {@code null}
 */
public record NearestStop(
        long id,
        String name,
        List<TransportType> types,
        int distanceM,
        GeoPoint location,
        List<String> routes,
        String line,
        String exitName) {}
