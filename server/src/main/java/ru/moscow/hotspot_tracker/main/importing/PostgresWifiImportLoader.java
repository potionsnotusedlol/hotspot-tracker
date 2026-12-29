package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.sql.Connection;
import java.sql.SQLException;
import java.util.List;
import java.util.Objects;
import java.util.UUID;
import org.postgresql.PGConnection;
import org.postgresql.copy.CopyIn;

/** Streams one validated job on the caller's transaction-bound connection. */
public final class PostgresWifiImportLoader implements WifiImportLoader {
    private static final List<String> REQUIRED = List.of(
            "external_id",
            "name",
            "address",
            "longitude",
            "latitude",
            "status",
            "access_point_count",
            "coverage_radius_m",
            "network_name",
            "access_type");
    private static final List<String> OPTIONAL = List.of("source_updated_at", "adm_area_id", "district_id");
    private static final String COPY = "COPY public.wifi_access_point_stage (job_id, record_number, source_line, "
            + String.join(", ", REQUIRED) + ", " + String.join(", ", OPTIONAL)
            + ") FROM STDIN WITH (FORMAT csv, ENCODING 'UTF8')";
    // The journal permits one running importer. Both reads see the same pre-merge snapshot,
    // so even unchanged conflicts count as updates without relying on PostgreSQL system columns.
    private static final String MERGE = """
            WITH merged AS (
                INSERT INTO public.wifi_access_point (
                    external_id, name, address, geom, status, access_point_count, coverage_radius_m,
                    network_name, access_type, source_updated_at, adm_area_id, district_id)
                SELECT external_id, name, address,
                    ST_SetSRID(ST_MakePoint(longitude::double precision, latitude::double precision), 4326),
                    status, access_point_count::integer, coverage_radius_m::integer,
                    network_name, access_type, source_updated_at::date, adm_area_id::integer, district_id::integer
                FROM public.wifi_access_point_stage WHERE job_id = ?
                ON CONFLICT (external_id) DO UPDATE SET
                    name = excluded.name, address = excluded.address, geom = excluded.geom,
                    status = excluded.status, access_point_count = excluded.access_point_count,
                    coverage_radius_m = excluded.coverage_radius_m, network_name = excluded.network_name,
                    access_type = excluded.access_type, source_updated_at = excluded.source_updated_at,
                    adm_area_id = excluded.adm_area_id, district_id = excluded.district_id
                RETURNING external_id
            )
            SELECT count(*) FILTER (WHERE existing.id IS NULL), count(existing.id)
            FROM merged LEFT JOIN public.wifi_access_point existing USING (external_id)
            """;
    private static final String CLEANUP = "DELETE FROM public.wifi_access_point_stage WHERE job_id = ?";
    private final Connection connection;

    /** The caller owns the connection, commit and rollback. */
    public PostgresWifiImportLoader(Connection connection) {
        this.connection = Objects.requireNonNull(connection);
    }

    @Override
    public MergeResult load(UUID jobId, Source records) throws IOException, SQLException {
        Objects.requireNonNull(jobId);
        Objects.requireNonNull(records);
        if (connection.getAutoCommit()) {
            throw new SQLException("Wi-Fi import requires an explicit transaction");
        }
        copy(jobId, records);
        MergeResult counts = merge(jobId);
        try (var cleanup = connection.prepareStatement(CLEANUP)) {
            cleanup.setObject(1, jobId);
            cleanup.executeUpdate();
        }
        return counts;
    }

    private MergeResult merge(UUID jobId) throws SQLException {
        try (var merge = connection.prepareStatement(MERGE)) {
            merge.setObject(1, jobId);
            try (var counts = merge.executeQuery()) {
                if (!counts.next()) {
                    throw new SQLException("Missing Wi-Fi merge counts");
                }
                return new MergeResult(counts.getLong(1), counts.getLong(2));
            }
        }
    }

    private void copy(UUID jobId, Source records) throws SQLException, IOException {
        CopyIn copy = connection.unwrap(PGConnection.class).getCopyAPI().copyIn(COPY);
        try (var ignored = new CopyGuard(copy)) {
            for (var row = records.next(); row != null; row = records.next()) {
                byte[] bytes = encode(jobId, row);
                copy.writeToCopy(bytes, 0, bytes.length);
            }
            copy.endCopy();
        }
    }

    private record CopyGuard(CopyIn copy) implements AutoCloseable {
        @Override
        public void close() throws SQLException {
            if (copy.isActive()) {
                copy.cancelCopy();
            }
        }
    }

    private static byte[] encode(UUID jobId, CsvColumnMapper.MappedRecord row) {
        var csv = new StringBuilder()
                .append(jobId)
                .append(',')
                .append(row.number())
                .append(',')
                .append(row.sourceLine());
        for (String key : REQUIRED) {
            String value = row.values().get(key);
            if (value == null) {
                throw new IllegalArgumentException("Missing required column " + key);
            }
            appendField(csv, value);
        }
        for (String key : OPTIONAL) {
            appendField(csv, row.values().get(key));
        }
        return csv.append('\n').toString().getBytes(StandardCharsets.UTF_8);
    }

    private static void appendField(StringBuilder csv, String value) {
        csv.append(',');
        if (value != null) {
            csv.append('"').append(value.replace("\"", "\"\"")).append('"');
        }
    }
}
