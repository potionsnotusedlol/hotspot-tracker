//! Administrative areas of locations, found by a spatial join (FR-IMP-07).

use async_trait::async_trait;
use sqlx::PgConnection;

use crate::importing::stages::{AdministrativeAreaResolver, Area, AreaMatch, Point};

const SQL: &str = "WITH points AS (
        SELECT ord, ST_SetSRID(ST_Point(x, y), 4326) AS g
        FROM unnest($1::float8[], $2::float8[]) WITH ORDINALITY AS t(x, y, ord)
    )
    SELECT EXISTS(SELECT FROM adm_area) AND EXISTS(SELECT FROM district),
        count(DISTINCT a.id), min(a.id), count(DISTINCT d.id), min(d.id),
        bool_and(d.adm_area_id = a.id)
    FROM points p LEFT JOIN adm_area a ON ST_Covers(a.geom, p.g)
        LEFT JOIN district d ON ST_Covers(d.geom, p.g)
    GROUP BY p.ord ORDER BY p.ord";

type Row = (bool, i64, Option<i32>, i64, Option<i32>, Option<bool>);

/// The resolver over the `adm_area` and `district` tables.
pub struct PostgresAreaResolver;

#[async_trait]
impl AdministrativeAreaResolver for PostgresAreaResolver {
    async fn resolve(
        &self,
        connection: &mut PgConnection,
        points: &[Point],
    ) -> anyhow::Result<Vec<Area>> {
        if points.is_empty() {
            return Ok(Vec::new());
        }
        for point in points {
            anyhow::ensure!(
                point.source_line >= 1
                    && point.longitude.abs() <= 180.0
                    && point.latitude.abs() <= 90.0,
                "Invalid WGS84 point"
            );
        }
        let longitudes: Vec<f64> = points.iter().map(|point| point.longitude).collect();
        let latitudes: Vec<f64> = points.iter().map(|point| point.latitude).collect();
        let rows: Vec<Row> = sqlx::query_as(SQL)
            .bind(longitudes)
            .bind(latitudes)
            .fetch_all(connection)
            .await?;
        points
            .iter()
            .zip(rows)
            .map(
                |(point, (known, areas, area, districts, district, consistent))| {
                    anyhow::ensure!(known, "Missing administrative boundaries");
                    let consistent = consistent == Some(true);
                    let (adm_area_id, district_id, outcome) = if areas == 0 && districts == 0 {
                        (None, None, AreaMatch::NoMatch)
                    } else if areas != 1 || (districts > 0 && !consistent) {
                        (None, None, AreaMatch::Ambiguous)
                    } else if districts == 1 {
                        (area, district, AreaMatch::District)
                    } else if districts == 0 {
                        (area, None, AreaMatch::AdmAreaOnly)
                    } else {
                        (area, None, AreaMatch::Ambiguous)
                    };
                    Ok(Area {
                        source_line: point.source_line,
                        adm_area_id,
                        district_id,
                        outcome,
                    })
                },
            )
            .collect()
    }
}
