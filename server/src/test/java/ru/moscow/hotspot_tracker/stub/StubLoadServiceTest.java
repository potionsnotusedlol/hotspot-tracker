package ru.moscow.hotspot_tracker.stub;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.util.UUID;
import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;
import ru.moscow.hotspot_tracker.user.Role;

class StubLoadServiceTest {

    private final StubLoadService service = new StubLoadService();

    @Test
    void profileHasBothDayTypesAndItsPeakMatchesTheCatalog() {
        var profile = service.profile(Role.USER, 1);

        assertThat(profile.weekday()).hasSize(24);
        assertThat(profile.weekend()).hasSize(24);
        assertThat(profile.weekday().stream().mapToDouble(hour -> hour.load()).max())
                .hasValue(StubData.find(1).extended().peakLoad());
        assertThat(service.profile(Role.USER, 4).weekday()).isNull();
        assertThatThrownBy(() -> service.profile(Role.GUEST, 1)).isInstanceOf(ApiException.class);
    }

    @Test
    void onlyAdminReadsAndChangesParameters() {
        var admin = new AuthenticatedUser(UUID.randomUUID(), "admin@example.com", Role.ADMIN, 0);
        var before = service.params(Role.ADMIN);
        var old = before.values();
        var changed = new ModelParamValues(
                300,
                old.stopRadius(),
                old.minDistance(),
                old.residentShare(),
                old.transitShare(),
                old.dailyFlow(),
                old.lowQuantile(),
                old.mediumQuantile());

        assertThat(service.updateParams(admin, before.version(), old)).isEqualTo(before);
        assertThat(service.updateParams(admin, before.version(), changed).version())
                .isEqualTo("2");
        service.recalculate();
        assertThatThrownBy(() -> service.params(Role.ANALYST))
                .isInstanceOfSatisfying(
                        ApiException.class, e -> assertThat(e.getStatus()).isEqualTo(403));
    }
}
