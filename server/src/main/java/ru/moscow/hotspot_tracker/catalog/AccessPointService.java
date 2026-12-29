package ru.moscow.hotspot_tracker.catalog;

import java.util.List;
import java.util.Set;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPoint;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPointPage;
import ru.moscow.hotspot_tracker.catalog.dto.AdmAreaWithDistricts;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogFilter;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogPageRequest;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogSort;
import ru.moscow.hotspot_tracker.catalog.dto.GeoPoint;
import ru.moscow.hotspot_tracker.catalog.dto.MapPoint;
import ru.moscow.hotspot_tracker.catalog.dto.NearbyAccessPoint;
import ru.moscow.hotspot_tracker.catalog.dto.NearestStop;
import ru.moscow.hotspot_tracker.catalog.dto.Stop;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Access point catalog (FR-CAT-01..06), the only way REST, web, Telegram and chat read access points.
 *
 * <p>The rules are those of the {@code access-points} and {@code dictionaries} operations of
 * {@code docs/openapi.yaml}. An implementation checks both the rights of {@code viewer} and the bounds of the
 * arguments itself, callers do not have to. Errors are {@code ApiException}: 401 when a guest asks for what a
 * guest may not (checked before the arguments), 400 for invalid arguments, 404 for an unknown access point.
 */
public interface AccessPointService {

    /**
     * Filtered, sorted and paged list.
     *
     * <p>A guest gets 401 for a page above 4, a size above 20, a cursor, and for the filters and sort fields
     * marked "USER and above". A cursor that does not match the filter and the sort is 400.
     *
     * @param sort keys in the order of priority, empty for the default (district ascending)
     */
    AccessPointPage search(Role viewer, CatalogFilter filter, List<CatalogSort> sort, CatalogPageRequest page);

    /** Card of one access point. An {@code INACTIVE} one is returned too. */
    AccessPoint get(Role viewer, long id);

    /**
     * {@code ACTIVE} and {@code UNKNOWN} points around a coordinate, by distance. USER and above.
     *
     * <p>The coordinate may be where a person is: it must not get into logs.
     *
     * @param distanceTo meters, 10 to 5000
     * @param limit 1 to 50
     */
    List<NearbyAccessPoint> nearby(Role viewer, GeoPoint center, int distanceTo, int limit);

    /**
     * Stops and stations around an access point, by distance. USER and above.
     *
     * @param transportTypes empty for all types
     * @param distanceTo meters, 10 to 5000
     * @param limitPerType nearest entries of each type, 1 to 10
     */
    List<NearestStop> nearestStops(
            Role viewer, long accessPointId, Set<TransportType> transportTypes, int distanceTo, int limitPerType);

    /** The tree of administrative areas and districts, sorted by name. Anyone. */
    List<AdmAreaWithDistricts> areas();

    /**
     * Markers for the web map (FR-WEB-03), there is no REST operation for it. Filters and the guest rules are
     * those of {@link #search}.
     *
     * @param limit 1 or more, the implementation may cap it
     */
    List<MapPoint> mapPoints(Role viewer, CatalogFilter filter, int limit);

    /**
     * Stops and stations by a part of the name, for the chat bot (FR-CHAT-01, "the nearest point to a
     * station"), there is no REST operation for it. USER and above.
     *
     * @param name at least 3 characters
     * @param limit 1 to 50
     */
    List<Stop> findStops(Role viewer, String name, int limit);
}
