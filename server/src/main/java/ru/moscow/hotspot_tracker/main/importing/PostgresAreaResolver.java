package ru.moscow.hotspot_tracker.main.importing;

import java.util.List;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.stereotype.Component;

@Component
public class PostgresAreaResolver implements AdministrativeAreaResolver {
    private final JdbcTemplate db;

    public PostgresAreaResolver(JdbcTemplate db) {
        this.db = db;
    }

    @Override
    public List<Area> resolve(List<Point> points) {
        if (points.isEmpty()) return List.of();
        Double[] x = new Double[points.size()];
        Double[] y = new Double[points.size()];
        for (int i = 0; i < points.size(); i++) {
            Point p = points.get(i);
            if (p.sourceLine() < 1
                    || !Double.isFinite(p.longitude())
                    || !Double.isFinite(p.latitude())
                    || Math.abs(p.longitude()) > 180
                    || Math.abs(p.latitude()) > 90) throw new IllegalArgumentException("Invalid WGS84 point");
            x[i] = p.longitude();
            y[i] = p.latitude();
        }
        return List.copyOf(db.query(
                """
            WITH points AS (
                SELECT ord, ST_SetSRID(ST_Point(x,y),4326) AS g
                FROM unnest(?::float8[],?::float8[]) WITH ORDINALITY AS t(x,y,ord)
            )
            SELECT EXISTS(SELECT FROM adm_area) AND EXISTS(SELECT FROM district),
                count(DISTINCT a.id), min(a.id), count(DISTINCT d.id), min(d.id),
                bool_and(d.adm_area_id=a.id)
            FROM points p LEFT JOIN adm_area a ON ST_Covers(a.geom,p.g)
                LEFT JOIN district d ON ST_Covers(d.geom,p.g)
            GROUP BY p.ord ORDER BY p.ord
            """,
                (rs, i) -> {
                    if (!rs.getBoolean(1)) throw new IllegalStateException("Missing administrative boundaries");
                    long line = points.get(i).sourceLine();
                    int areas = rs.getInt(2);
                    int districts = rs.getInt(4);
                    if (areas == 0 && districts == 0) return new Area(line, null, null, Match.NO_MATCH);
                    if (areas != 1 || (districts > 0 && !rs.getBoolean(6)))
                        return new Area(line, null, null, Match.AMBIGUOUS);
                    if (districts == 1) return new Area(line, rs.getInt(3), rs.getInt(5), Match.DISTRICT);
                    return new Area(line, rs.getInt(3), null, districts == 0 ? Match.ADM_AREA_ONLY : Match.AMBIGUOUS);
                },
                x,
                y));
    }
}
