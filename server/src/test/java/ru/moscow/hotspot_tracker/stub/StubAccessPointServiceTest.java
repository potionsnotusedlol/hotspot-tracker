package ru.moscow.hotspot_tracker.stub;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.catalog.dto.AccessPointSummary;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogFilter;
import ru.moscow.hotspot_tracker.catalog.dto.CatalogPageRequest;
import ru.moscow.hotspot_tracker.catalog.dto.GeoPoint;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.user.Role;

class StubAccessPointServiceTest {

    private final StubAccessPointService service = new StubAccessPointService();

    @Test
    void listHidesInactivePointsAndExtendedInfoFromGuest() {
        var page = service.search(Role.GUEST, CatalogFilter.none(), List.of(), CatalogPageRequest.first());

        assertThat(page.content()).extracting(AccessPointSummary::id).containsExactly(1L, 2L, 3L);
        assertThat(page.content())
                .allSatisfy(point -> assertThat(point.extended()).isNull());
        assertThat(page.totalElements()).isEqualTo(3);
        assertThat(page.totalPages()).isEqualTo(1);
    }

    @Test
    void listFiltersAndPages() {
        var filter = new CatalogFilter("твер", 1, 1, null, TransportType.METRO, 200, 50.0, 80.0);

        var page = service.search(Role.USER, filter, List.of(), new CatalogPageRequest(0, 1, null));
        var inactive = service.search(
                Role.USER,
                new CatalogFilter(null, null, null, AccessPointStatus.INACTIVE, null, null, null, null),
                List.of(),
                CatalogPageRequest.first());

        assertThat(page.content()).extracting(AccessPointSummary::id).containsExactly(1L);
        assertThat(inactive.content()).extracting(AccessPointSummary::id).containsExactly(4L);
    }

    @Test
    void guestMayNotFilterByExtendedInfo() {
        var filter = new CatalogFilter(null, null, null, null, null, 200, null, null);

        assertThatThrownBy(() -> service.mapPoints(Role.GUEST, filter, 10))
                .isInstanceOfSatisfying(
                        ApiException.class, e -> assertThat(e.getStatus()).isEqualTo(401));
    }

    @Test
    void cardAndMapFollowTheRole() {
        assertThat(service.get(Role.GUEST, 1).loadCalculatedAt()).isNull();
        assertThat(service.get(Role.USER, 1).loadCalculatedAt()).isNotNull();
        assertThat(service.get(Role.USER, 4).loadCalculatedAt()).isNull();
        assertThat(service.mapPoints(Role.GUEST, CatalogFilter.none(), 10))
                .allSatisfy(point -> assertThat(point.peakLoad()).isNull());
        assertThat(service.mapPoints(Role.USER, CatalogFilter.none(), 2)).hasSize(2);
        assertThatThrownBy(() -> service.get(Role.USER, 99))
                .isInstanceOfSatisfying(
                        ApiException.class, e -> assertThat(e.getStatus()).isEqualTo(404));
    }

    @Test
    void userFindsPointsAndStopsAround() {
        var center = new GeoPoint(55.7652, 37.6037);

        assertThat(service.nearby(Role.USER, center, 500, 10))
                .extracting(found -> found.accessPoint().id())
                .containsExactly(1L);
        assertThat(service.nearestStops(Role.USER, 1, Set.of(), 500, 3)).hasSize(1);
        assertThat(service.nearestStops(Role.USER, 1, Set.of(TransportType.BUS), 500, 3))
                .isEmpty();
        assertThat(service.findStops(Role.USER, "арбат", 5)).hasSize(1);
        assertThat(service.areas()).hasSize(2);
        assertThatThrownBy(() -> service.findStops(Role.GUEST, "арбат", 5)).isInstanceOf(ApiException.class);
    }
}
