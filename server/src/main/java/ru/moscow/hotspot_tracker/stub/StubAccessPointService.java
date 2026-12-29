package ru.moscow.hotspot_tracker.stub;

import java.time.LocalDate;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import org.springframework.context.annotation.Primary;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.catalog.AccessPointService;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPoint;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPointPage;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPointSummary;
import ru.moscow.hotspot_tracker.catalog.dto.AdmAreaWithDistricts;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogFilter;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogPageRequest;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogSort;
import ru.moscow.hotspot_tracker.catalog.dto.ExtendedInfo;
import ru.moscow.hotspot_tracker.catalog.dto.GeoPoint;
import ru.moscow.hotspot_tracker.catalog.dto.MapPoint;
import ru.moscow.hotspot_tracker.catalog.dto.NearbyAccessPoint;
import ru.moscow.hotspot_tracker.catalog.dto.NearestStop;
import ru.moscow.hotspot_tracker.catalog.dto.Stop;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Stand-in for the catalog while there is no real one. Filters, page mode and what a guest sees work; sort,
 * cursor, the limits of a guest on page and size and the validation of bounds do not.
 */
@Service
@Primary
@Profile(StubData.PROFILE)
public class StubAccessPointService implements AccessPointService {

    private static final double METERS_PER_DEGREE = 111_320;

    @Override
    public AccessPointPage search(Role viewer, CatalogFilter filter, List<CatalogSort> sort, CatalogPageRequest page) {
        List<AccessPointSummary> found = matching(viewer, filter);
        int number = page.page() == null ? 0 : page.page();
        List<AccessPointSummary> content = found.stream()
                .skip((long) number * page.size())
                .limit(page.size())
                .toList();
        int totalPages = Math.ceilDiv(found.size(), page.size());
        return new AccessPointPage(content, number, page.size(), (long) found.size(), totalPages, null);
    }

    @Override
    public AccessPoint get(Role viewer, long id) {
        AccessPointSummary point = StubData.find(id);
        boolean calculated = viewer != Role.GUEST && point.extended().peakLoad() != null;
        return new AccessPoint(
                StubData.forViewer(point, viewer),
                "stub-" + id,
                "Moscow_WiFi_Free",
                "Открытая сеть",
                LocalDate.of(2026, 11, 1),
                calculated ? StubData.CALCULATED_AT : null);
    }

    @Override
    public List<NearbyAccessPoint> nearby(Role viewer, GeoPoint center, int distanceTo, int limit) {
        StubData.requireUser(viewer);
        return StubData.POINTS.stream()
                .filter(point -> point.status() != AccessPointStatus.INACTIVE)
                .map(point -> new NearbyAccessPoint(distance(center, point.location()), point))
                .filter(nearby -> nearby.distanceM() <= distanceTo)
                .sorted((first, second) -> Integer.compare(first.distanceM(), second.distanceM()))
                .limit(limit)
                .toList();
    }

    @Override
    public List<NearestStop> nearestStops(
            Role viewer, long accessPointId, Set<TransportType> transportTypes, int distanceTo, int limitPerType) {
        StubData.requireUser(viewer);
        NearestStop stop = StubData.find(accessPointId).extended().nearestStop();
        boolean wanted = transportTypes.isEmpty() || stop.types().stream().anyMatch(transportTypes::contains);
        return wanted && stop.distanceM() <= distanceTo ? List.of(stop) : List.of();
    }

    @Override
    public List<AdmAreaWithDistricts> areas() {
        return List.of(
                new AdmAreaWithDistricts(
                        StubData.NORTHERN.id(),
                        StubData.NORTHERN.name(),
                        StubData.NORTHERN.shortName(),
                        List.of(StubData.SAVELOVSKY)),
                new AdmAreaWithDistricts(
                        StubData.CENTRAL.id(),
                        StubData.CENTRAL.name(),
                        StubData.CENTRAL.shortName(),
                        List.of(StubData.ARBAT, StubData.TVERSKOY)));
    }

    @Override
    public List<MapPoint> mapPoints(Role viewer, CatalogFilter filter, int limit) {
        return matching(viewer, filter).stream()
                .limit(limit)
                .map(point -> {
                    ExtendedInfo extended = point.extended();
                    return new MapPoint(
                            point.id(),
                            point.name(),
                            point.location(),
                            point.status(),
                            extended == null ? null : extended.peakLoad(),
                            extended == null ? null : extended.loadLevel());
                })
                .toList();
    }

    @Override
    public List<Stop> findStops(Role viewer, String name, int limit) {
        StubData.requireUser(viewer);
        return StubData.STOPS.stream()
                .filter(stop -> containsIgnoringCase(stop.name(), name))
                .limit(limit)
                .toList();
    }

    private static List<AccessPointSummary> matching(Role viewer, CatalogFilter filter) {
        if (filter.transportType() != null
                || filter.distanceTo() != null
                || filter.loadFrom() != null
                || filter.loadTo() != null) {
            StubData.requireUser(viewer);
        }
        return StubData.POINTS.stream()
                .filter(point -> matchesPlace(point, filter) && matchesExtended(point.extended(), filter))
                .map(point -> StubData.forViewer(point, viewer))
                .toList();
    }

    private static boolean matchesPlace(AccessPointSummary point, CatalogFilter filter) {
        boolean status = filter.status() == null
                ? point.status() != AccessPointStatus.INACTIVE
                : point.status() == filter.status();
        return status
                && (filter.query() == null || containsIgnoringCase(point.address(), filter.query()))
                && (filter.admAreaId() == null || point.admArea().id() == filter.admAreaId())
                && (filter.districtId() == null || point.district().id() == filter.districtId());
    }

    private static boolean matchesExtended(ExtendedInfo extended, CatalogFilter filter) {
        NearestStop stop = extended.nearestStop();
        Double load = extended.peakLoad();
        return (filter.transportType() == null || stop.types().contains(filter.transportType()))
                && (filter.distanceTo() == null || stop.distanceM() <= filter.distanceTo())
                && (filter.loadFrom() == null || (load != null && load >= filter.loadFrom()))
                && (filter.loadTo() == null || (load != null && load <= filter.loadTo()));
    }

    private static boolean containsIgnoringCase(String text, String part) {
        return text.toLowerCase(Locale.ROOT).contains(part.toLowerCase(Locale.ROOT));
    }

    private static int distance(GeoPoint from, GeoPoint to) {
        double north = (to.lat() - from.lat()) * METERS_PER_DEGREE;
        double east = (to.lon() - from.lon()) * METERS_PER_DEGREE * Math.cos(Math.toRadians(from.lat()));
        return (int) Math.round(Math.hypot(north, east));
    }
}
