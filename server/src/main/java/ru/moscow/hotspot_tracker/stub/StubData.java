package ru.moscow.hotspot_tracker.stub;

import java.time.Instant;
import java.util.List;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPointSummary;
import ru.moscow.hotspot_tracker.catalog.dto.AdmArea;
import ru.moscow.hotspot_tracker.catalog.dto.District;
import ru.moscow.hotspot_tracker.catalog.dto.ExtendedInfo;
import ru.moscow.hotspot_tracker.catalog.dto.GeoPoint;
import ru.moscow.hotspot_tracker.catalog.dto.NearestStop;
import ru.moscow.hotspot_tracker.catalog.dto.Stop;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.LoadLevel;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.user.Role;

/** Made-up data of the stub services: four access points in three districts and three stops. */
final class StubData {

    /** The Spring profile that turns the stubs on. */
    static final String PROFILE = "stubs";

    static final Instant CALCULATED_AT = Instant.parse("2026-12-01T00:00:00Z");

    static final AdmArea CENTRAL = new AdmArea(1, "Центральный административный округ", "ЦАО");
    static final AdmArea NORTHERN = new AdmArea(2, "Северный административный округ", "САО");

    static final District TVERSKOY = new District(1, "Тверской");
    static final District ARBAT = new District(2, "Арбат");
    static final District SAVELOVSKY = new District(3, "Савёловский");

    static final Stop METRO_STOP = new Stop(
            1, "Тверская", List.of(TransportType.METRO), new GeoPoint(55.7652, 37.6037), "Замоскворецкая линия");
    static final Stop BUS_STOP =
            new Stop(2, "Арбатская площадь", List.of(TransportType.BUS), new GeoPoint(55.7522, 37.6010), null);
    static final Stop RAIL_STOP =
            new Stop(3, "Савёловская", List.of(TransportType.MCD), new GeoPoint(55.7944, 37.5875), "МЦД-1");

    static final List<Stop> STOPS = List.of(METRO_STOP, BUS_STOP, RAIL_STOP);

    static final List<AccessPointSummary> POINTS = List.of(
            point(
                    1,
                    "Тверская улица, 7",
                    new GeoPoint(55.7641, 37.6037),
                    TVERSKOY,
                    AccessPointStatus.ACTIVE,
                    4,
                    new ExtendedInfo(near(METRO_STOP, 120), 72.0, LoadLevel.HIGH)),
            point(
                    2,
                    "Арбат, 12",
                    new GeoPoint(55.7515, 37.6010),
                    ARBAT,
                    AccessPointStatus.ACTIVE,
                    2,
                    new ExtendedInfo(near(BUS_STOP, 80), 8.0, LoadLevel.LOW)),
            point(
                    3,
                    "Бутырская улица, 4",
                    new GeoPoint(55.7908, 37.5875),
                    SAVELOVSKY,
                    AccessPointStatus.UNKNOWN,
                    1,
                    new ExtendedInfo(near(RAIL_STOP, 400), 45.0, LoadLevel.MEDIUM)),
            point(
                    4,
                    "Тверская улица, 22",
                    new GeoPoint(55.7665, 37.6037),
                    TVERSKOY,
                    AccessPointStatus.INACTIVE,
                    1,
                    new ExtendedInfo(near(METRO_STOP, 150), null, null)));

    private StubData() {}

    static AccessPointSummary find(long id) {
        return POINTS.stream()
                .filter(point -> point.id() == id)
                .findFirst()
                .orElseThrow(() -> new ApiException(404, ErrorCode.NOT_FOUND, "Access point not found"));
    }

    /** The point as the viewer sees it: a guest gets no extended information. */
    static AccessPointSummary forViewer(AccessPointSummary point, Role viewer) {
        if (viewer != Role.GUEST) {
            return point;
        }
        return new AccessPointSummary(
                point.id(),
                point.name(),
                point.address(),
                point.admArea(),
                point.district(),
                point.location(),
                point.status(),
                point.accessPointCount(),
                point.coverageRadiusM(),
                null);
    }

    static void requireUser(Role viewer) {
        if (viewer == Role.GUEST) {
            throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Login required");
        }
    }

    static void requireAdmin(Role viewer) {
        requireUser(viewer);
        if (viewer != Role.ADMIN) {
            throw new ApiException(403, ErrorCode.FORBIDDEN, "Access denied");
        }
    }

    private static AccessPointSummary point(
            long id,
            String address,
            GeoPoint location,
            District district,
            AccessPointStatus status,
            int devices,
            ExtendedInfo extended) {
        AdmArea admArea = district.equals(SAVELOVSKY) ? NORTHERN : CENTRAL;
        return new AccessPointSummary(
                id, "Точка " + id, address, admArea, district, location, status, devices, 50, extended);
    }

    private static NearestStop near(Stop stop, int distanceM) {
        String exit = stop.line() == null ? null : "Выход 1";
        return new NearestStop(
                stop.id(), stop.name(), stop.types(), distanceM, stop.location(), List.of(), stop.line(), exit);
    }
}
