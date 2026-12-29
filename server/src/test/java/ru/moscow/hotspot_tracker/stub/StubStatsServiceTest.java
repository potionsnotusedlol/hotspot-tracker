package ru.moscow.hotspot_tracker.stub;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.stats.dto.DistrictStats;
import ru.moscow.hotspot_tracker.user.Role;

class StubStatsServiceTest {

    private final StubStatsService service = new StubStatsService();

    @Test
    void districtsAddUpToTheirAreaAndGuestSeesNoLoad() {
        var central = service.byDistrict(Role.GUEST, StubData.CENTRAL.id());

        assertThat(central).extracting(DistrictStats::avgPeakLoad).containsOnlyNulls();
        assertThat(central.stream().mapToInt(DistrictStats::accessPointCount).sum())
                .isEqualTo(service.byAdmArea().get(1).accessPointCount());
        assertThat(service.byDistrict(Role.USER, null)).hasSize(3);
    }

    @Test
    void stopDistanceIsForUsers() {
        var stats = service.byStopDistance(Role.USER);

        assertThat(stats.anyType()).hasSize(5);
        assertThat(stats.byTransportType())
                .allSatisfy(series -> assertThat(series.buckets()).hasSize(5));
        assertThatThrownBy(() -> service.byStopDistance(Role.GUEST)).isInstanceOf(ApiException.class);
    }
}
