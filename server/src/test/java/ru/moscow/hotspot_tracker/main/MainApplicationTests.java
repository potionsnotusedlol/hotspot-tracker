package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import org.flywaydb.core.Flyway;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.health.actuate.endpoint.HealthEndpoint;
import org.springframework.boot.health.contributor.Status;

/** The whole application starts against PostgreSQL and Redis, migrates the database and reports itself healthy. */
class MainApplicationTests extends AbstractIntegrationTest {
    @Autowired
    private Flyway flyway;

    @Autowired
    private HealthEndpoint health;

    @Test
    void contextLoadsWithEveryMigrationApplied() {
        assertThat(flyway.info().applied()).isNotEmpty();
        assertThat(flyway.info().pending()).isEmpty();
    }

    @Test
    void applicationIsHealthy() {
        assertThat(health.health().getStatus()).isEqualTo(Status.UP);
    }
}
