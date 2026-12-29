package ru.moscow.hotspot_tracker.stub;

import java.util.List;
import org.springframework.context.annotation.Primary;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.catalog.dto.AdmArea;
import ru.moscow.hotspot_tracker.catalog.dto.District;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.stats.StatsService;
import ru.moscow.hotspot_tracker.stats.dto.AdmAreaStats;
import ru.moscow.hotspot_tracker.stats.dto.DistrictStats;
import ru.moscow.hotspot_tracker.stats.dto.StopDistanceBucket;
import ru.moscow.hotspot_tracker.stats.dto.StopDistanceStats;
import ru.moscow.hotspot_tracker.stats.dto.TransportTypeStopDistances;
import ru.moscow.hotspot_tracker.user.Role;

/** Stand-in for the statistics while there are no real ones, the numbers agree with the stub catalog. */
@Service
@Primary
@Profile(StubData.PROFILE)
public class StubStatsService implements StatsService {

    @Override
    public List<AdmAreaStats> byAdmArea() {
        return List.of(new AdmAreaStats(StubData.NORTHERN, 1, 1), new AdmAreaStats(StubData.CENTRAL, 2, 6));
    }

    @Override
    public List<DistrictStats> byDistrict(Role viewer, Integer admAreaId) {
        return List.of(
                        row(viewer, StubData.ARBAT, StubData.CENTRAL, 2, 8.0),
                        row(viewer, StubData.SAVELOVSKY, StubData.NORTHERN, 1, 45.0),
                        row(viewer, StubData.TVERSKOY, StubData.CENTRAL, 4, 72.0))
                .stream()
                .filter(row -> admAreaId == null || row.admArea().id() == admAreaId)
                .toList();
    }

    @Override
    public StopDistanceStats byStopDistance(Role viewer) {
        StubData.requireUser(viewer);
        // Points 1, 2 and 3 are 120, 80 and 400 meters from their stops and have 4, 2 and 1 devices
        return new StopDistanceStats(
                buckets(List.of(1, 1, 1, 0, 0), List.of(2, 4, 1, 0, 0)),
                List.of(
                        series(TransportType.BUS, List.of(1, 0, 0, 0, 2), List.of(2, 0, 0, 0, 5)),
                        series(TransportType.MCD, List.of(0, 0, 1, 0, 2), List.of(0, 0, 1, 0, 6)),
                        series(TransportType.METRO, List.of(0, 1, 0, 0, 2), List.of(0, 4, 0, 0, 3))));
    }

    private static DistrictStats row(Role viewer, District district, AdmArea admArea, int devices, double load) {
        return new DistrictStats(district, admArea, 1, devices, viewer == Role.GUEST ? null : load);
    }

    private static TransportTypeStopDistances series(
            TransportType type, List<Integer> locations, List<Integer> devices) {
        return new TransportTypeStopDistances(type, buckets(locations, devices));
    }

    private static List<StopDistanceBucket> buckets(List<Integer> locations, List<Integer> devices) {
        return List.of(
                new StopDistanceBucket(0, 100, locations.get(0), devices.get(0)),
                new StopDistanceBucket(100, 250, locations.get(1), devices.get(1)),
                new StopDistanceBucket(250, 500, locations.get(2), devices.get(2)),
                new StopDistanceBucket(500, 1000, locations.get(3), devices.get(3)),
                new StopDistanceBucket(1000, null, locations.get(4), devices.get(4)));
    }
}
