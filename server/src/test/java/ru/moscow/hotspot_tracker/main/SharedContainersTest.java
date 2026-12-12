package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;

import java.sql.Connection;
import java.sql.SQLException;
import javax.sql.DataSource;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.data.redis.connection.RedisConnectionFactory;
import org.springframework.data.redis.connection.lettuce.LettuceConnectionFactory;
import org.springframework.test.context.TestPropertySource;

/**
 * A second Spring context (different properties) must use the same containers as the first one,
 * not start its own.
 */
@TestPropertySource(properties = "hotspot.test.second-context=true")
class SharedContainersTest extends AbstractIntegrationTest {
    @Autowired
    private DataSource dataSource;

    @Autowired
    private RedisConnectionFactory redisConnectionFactory;

    @Test
    void anotherContextConnectsToTheSharedDatabase() throws SQLException {
        try (Connection connection = dataSource.getConnection()) {
            assertThat(connection.getMetaData().getURL()).isEqualTo(TestcontainersConfiguration.jdbcUrl());
        }
    }

    @Test
    void anotherContextConnectsToTheSharedRedis() {
        assertThat(redisConnectionFactory)
                .isInstanceOfSatisfying(
                        LettuceConnectionFactory.class,
                        lettuce -> assertThat(lettuce.getPort()).isEqualTo(TestcontainersConfiguration.redisPort()));
    }
}
