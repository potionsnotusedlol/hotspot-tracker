package ru.moscow.hotspot_tracker.main.importing;

import java.sql.SQLException;
import java.util.List;

/**
 * FR-IMP-07 (#106). Enriches validated locations by a spatial join against a consistent
 * snapshot of admin_okrug and district MultiPolygon geometries (FR-DB-02, PR #97).
 * FR-IMP-05 owns the decision to skip a location outside Moscow. An unresolved ID alone
 * is not evidence that the point is outside the city.
 */
@FunctionalInterface
public interface AdministrativeAreaResolver {
    /** One-based physical start line and finite WGS84 coordinates in longitude, latitude order. */
    record Point(long sourceLine, double longitude, double latitude) {}

    /** Reason for the most specific level resolved, or for leaving a level unresolved. */
    enum Match {
        DISTRICT,
        OKRUG_ONLY,
        NO_MATCH,
        AMBIGUOUS
    }

    /**
     * Administrative IDs resolved for one input point.
     *
     * @param sourceLine unchanged physical start line, including headers
     * @param okrugId positive admin_okrug.id when uniquely known, otherwise null
     * @param districtId positive district.id only for DISTRICT, otherwise null
     * @param match resolution outcome, independent of validation and rejection counters
     */
    record Area(long sourceLine, Integer okrugId, Integer districtId, Match match) {}

    /**
     * Include every component of each MultiPolygon and respect interior holes.
     * Resolve one bounded batch by spatial join in SRID 4326. Preserve input order and repeated
     * coordinates. The caller supplies batches rather than accumulating the file.
     *
     * <p>Proposed boundary policy for review with FR-IMP-05: use polygon containment including
     * the boundary. A unique district must belong to the unique matching okrug. Without a district
     * use OKRUG_ONLY for a unique okrug. Without any match use NO_MATCH with both IDs null.
     * For multiple districts keep only a unique consistent parent. For conflicting parents,
     * an inconsistent hierarchy or multiple okrugs keep neither ID. Report both cases as AMBIGUOUS.
     * Never choose a polygon by database row order. Source labels and fallback rules are outside
     * this lookup. Missing or unusable reference data is a job error, not a batch of NO_MATCH rows.
     *
     * @param points validated locations with positive source lines
     * @return immutable list with one result per input, empty for an empty batch
     * @throws NullPointerException for a null list or element
     * @throws IllegalArgumentException for a nonpositive line, nonfinite coordinate, longitude
     *         outside [-180, 180] or latitude outside [-90, 90]
     * @throws IllegalStateException if the reference dataset is unavailable or invalid
     * @throws SQLException if the spatial query fails
     */
    List<Area> resolve(List<Point> points) throws SQLException;
}
