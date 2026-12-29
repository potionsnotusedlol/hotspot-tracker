package ru.moscow.hotspot_tracker.main.importing;

import java.util.Map;
import java.util.UUID;
import org.springframework.jdbc.core.JdbcTemplate;

/** One instance per attempt. Database state replaces an unbounded in-memory set. */
public final class PostgresRowValidator implements CsvRowValidator {
    private final JdbcTemplate db;
    private final String dataset;
    private final long generation;

    public PostgresRowValidator(JdbcTemplate db, String dataset, long generation) {
        this.db = db;
        this.dataset = dataset;
        this.generation = generation;
    }

    @Override
    public Decision validate(UUID jobId, CsvColumnMapper.MappedRecord row) {
        var v = row.values();
        String key = v.get("external_id");
        if (key == null || key.isBlank()) return invalid("external_id");
        if (db.update(
                        "INSERT INTO import_seen(job_id,generation,external_id) VALUES (?,?,?) ON CONFLICT DO NOTHING",
                        jobId,
                        generation,
                        key)
                == 0) return new Decision(Outcome.REJECT, "external_id", "Duplicate identifier");
        boolean wifi = "ACCESS_POINTS".equals(dataset);
        if (wifi && blank(v, "name")) return invalid("name");
        if ((wifi || "HOUSES".equals(dataset)) && blank(v, "address")) return invalid("address");
        double lon = coordinate(v.get("longitude"));
        double lat = coordinate(v.get("latitude"));
        if (!Double.isFinite(lon) || Math.abs(lon) > 180) return invalid("longitude");
        if (!Double.isFinite(lat) || Math.abs(lat) > 90) return invalid("latitude");
        if (wifi && !positive(v.get("access_point_count"), 1)) return invalid("access_point_count");
        if (wifi && !positive(v.get("coverage_radius_m"), 0)) return invalid("coverage_radius_m");
        Boolean inside = db.queryForObject("""
            SELECT CASE WHEN EXISTS (SELECT FROM adm_area)
            THEN EXISTS (SELECT FROM adm_area WHERE ST_Covers(geom, ST_SetSRID(ST_Point(?,?),4326))) END
            """, Boolean.class, lon, lat);
        if (inside == null) throw new IllegalStateException("Missing administrative boundaries");
        return new Decision(inside ? Outcome.ACCEPT : Outcome.SKIP_OUTSIDE_MOSCOW, null, null);
    }

    private static boolean blank(Map<String, String> values, String field) {
        return values.getOrDefault(field, "").isBlank();
    }

    private static double coordinate(String value) {
        if (value == null || !value.matches("[+-]?[0-9]+([.,][0-9]+)?")) return Double.NaN;
        return Double.parseDouble(value.replace(',', '.'));
    }

    private static boolean positive(String value, int min) {
        try {
            return Integer.parseInt(value) >= min;
        } catch (NumberFormatException invalid) {
            return false;
        }
    }

    private static Decision invalid(String key) {
        return new Decision(Outcome.REJECT, key, "Missing or invalid value");
    }
}
