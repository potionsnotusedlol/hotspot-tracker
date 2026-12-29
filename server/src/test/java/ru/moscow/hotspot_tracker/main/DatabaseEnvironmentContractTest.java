package ru.moscow.hotspot_tracker.main;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.UUID;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;

/**
 * PostgreSQL and PostGIS environment over a real database (FR-DB-01).
 *
 * <p>Contract from docs/contracts/FR-DB-01.md: PostgreSQL 16 or newer with the {@code postgis} and {@code pg_trgm}
 * extensions; the migration role owns the public schema and may run DDL; the application role has no superuser
 * rights, no CREATE on public, and works with the tables that the migration role creates; a point is stored with
 * SRID 4326, where X is longitude and Y is latitude.
 *
 * <p>The roles and extensions come from the shared container, which runs ops/compose/initdb/20-roles.sh.
 */
@Tag("integration")
class DatabaseEnvironmentContractTest {

    private static final int MIN_SERVER_VERSION_NUM = 160000;

    private String table;

    @BeforeEach
    void newTableName() {
        table = "frdb01_probe_" + UUID.randomUUID().toString().replace("-", "");
    }

    @AfterEach
    void dropProbeTable() throws SQLException {
        try (Connection migrator = migrator();
                Statement statement = migrator.createStatement()) {
            statement.execute("DROP TABLE IF EXISTS public." + table);
        }
    }

    @Test
    void serverIsPostgreSqlSixteenOrNewer() throws SQLException {
        assertThat(scalarInt(app(), "SHOW server_version_num")).isGreaterThanOrEqualTo(MIN_SERVER_VERSION_NUM);
    }

    @Test
    void postgisAndPgTrgmAreInstalled() throws SQLException {
        try (Connection connection = migrator();
                ResultSet rows = connection
                        .createStatement()
                        .executeQuery("SELECT extname FROM pg_extension WHERE extname IN ('postgis', 'pg_trgm')")) {
            var names = new java.util.ArrayList<String>();
            while (rows.next()) {
                names.add(rows.getString(1));
            }
            assertThat(names).containsExactlyInAnyOrder("postgis", "pg_trgm");
        }
    }

    @Test
    void neitherRoleIsSuperuser() throws SQLException {
        assertThat(scalarBoolean(app(), "SELECT rolsuper FROM pg_roles WHERE rolname = current_user"))
                .isFalse();
        assertThat(scalarBoolean(migrator(), "SELECT rolsuper FROM pg_roles WHERE rolname = current_user"))
                .isFalse();
    }

    @Test
    void migrationRoleCanCreateInPublicAndApplicationRoleCannot() throws SQLException {
        assertThat(scalarBoolean(migrator(), "SELECT has_schema_privilege(current_user, 'public', 'CREATE')"))
                .isTrue();
        assertThat(scalarBoolean(app(), "SELECT has_schema_privilege(current_user, 'public', 'CREATE')"))
                .isFalse();
    }

    @Test
    void applicationRoleCannotCreateTables() throws SQLException {
        try (Connection application = app();
                Statement statement = application.createStatement()) {
            assertThatThrownBy(() -> statement.execute("CREATE TABLE public." + table + " (id bigint)"))
                    .isInstanceOf(SQLException.class)
                    .hasMessageContaining("permission denied");
        }
    }

    @Test
    void applicationRoleWorksWithTablesCreatedByTheMigrationRole() throws SQLException {
        try (Connection migrator = migrator();
                Statement statement = migrator.createStatement()) {
            statement.execute("CREATE TABLE public." + table + " (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,"
                    + " name text NOT NULL)");
        }
        try (Connection application = app();
                Statement statement = application.createStatement()) {
            statement.execute("INSERT INTO public." + table + " (name) VALUES ('probe')");
            try (ResultSet rows = statement.executeQuery("SELECT count(*) FROM public." + table)) {
                rows.next();
                assertThat(rows.getInt(1)).isEqualTo(1);
            }
        }
    }

    @Test
    void pointIsStoredWithSrid4326AndLongitudeFirst() throws SQLException {
        try (Connection migrator = migrator();
                Statement statement = migrator.createStatement()) {
            statement.execute("CREATE TABLE public." + table + " (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,"
                    + " geom geometry(Point, 4326))");
        }
        try (Connection application = app();
                Statement statement = application.createStatement()) {
            try (ResultSet row = statement.executeQuery(
                    "INSERT INTO public." + table + " (geom) "
                            + "VALUES (ST_SetSRID(ST_Point(37.59, 55.75), 4326)) "
                            + "RETURNING id, ST_X(geom), ST_Y(geom), ST_SRID(geom)")) {
                assertThat(row.next()).isTrue();
                assertThat(row.getLong(1)).isPositive();
                assertThat(row.getDouble(2)).isEqualTo(37.59);
                assertThat(row.getDouble(3)).isEqualTo(55.75);
                assertThat(row.getInt(4)).isEqualTo(4326);
            }
        }
    }

    private static Connection app() throws SQLException {
        return DriverManager.getConnection(
                TestcontainersConfiguration.jdbcUrl(), "hotspot_app", "app-test-secret");
    }

    private static Connection migrator() throws SQLException {
        return DriverManager.getConnection(
                TestcontainersConfiguration.jdbcUrl(),
                TestcontainersConfiguration.migrationUser(),
                TestcontainersConfiguration.migrationPassword());
    }

    private static int scalarInt(Connection connection, String sql) throws SQLException {
        try (connection; Statement statement = connection.createStatement();
                ResultSet rows = statement.executeQuery(sql)) {
            rows.next();
            return rows.getInt(1);
        }
    }

    private static boolean scalarBoolean(Connection connection, String sql) throws SQLException {
        try (connection; Statement statement = connection.createStatement();
                ResultSet rows = statement.executeQuery(sql)) {
            rows.next();
            return rows.getBoolean(1);
        }
    }
}
