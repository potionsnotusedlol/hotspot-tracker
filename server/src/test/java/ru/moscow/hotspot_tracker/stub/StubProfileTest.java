package ru.moscow.hotspot_tracker.stub;

import static org.assertj.core.api.Assertions.assertThat;

import org.junit.jupiter.api.Test;
import org.springframework.context.annotation.AnnotationConfigApplicationContext;
import ru.moscow.hotspot_tracker.catalog.AccessPointService;
import ru.moscow.hotspot_tracker.load.LoadService;
import ru.moscow.hotspot_tracker.stats.StatsService;

class StubProfileTest {

    @Test
    void stubsExistOnlyUnderTheirProfile() {
        for (boolean active : new boolean[] {false, true}) {
            try (var context = new AnnotationConfigApplicationContext()) {
                if (active) {
                    context.getEnvironment().setActiveProfiles(StubData.PROFILE);
                }
                context.scan("ru.moscow.hotspot_tracker.stub");
                context.refresh();

                for (Class<?> service :
                        new Class<?>[] {AccessPointService.class, StatsService.class, LoadService.class}) {
                    assertThat(context.getBeanNamesForType(service)).hasSize(active ? 1 : 0);
                }
            }
        }
    }
}
