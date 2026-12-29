//! Loading of prepared access point rows into PostgreSQL (FR-IMP-04).

use async_trait::async_trait;
use sqlx::postgres::PgCopyIn;
use sqlx::{Connection as _, PgConnection};
use uuid::Uuid;

use crate::importing::mapper::MappedRecord;
use crate::importing::stages::{MergeResult, RowSource, WifiImportLoader};

/// Keys that every row must have.
const REQUIRED: [&str; 10] = [
    "external_id",
    "name",
    "address",
    "longitude",
    "latitude",
    "status",
    "access_point_count",
    "coverage_radius_m",
    "network_name",
    "access_type",
];
/// Keys that may be missing and are then NULL.
const OPTIONAL: [&str; 3] = ["source_updated_at", "adm_area_id", "district_id"];
const COPY: &str = "COPY public.wifi_access_point_stage (job_id, record_number, source_line, \
     external_id, name, address, longitude, latitude, status, access_point_count, \
     coverage_radius_m, network_name, access_type, source_updated_at, adm_area_id, district_id) \
     FROM STDIN WITH (FORMAT csv, ENCODING 'UTF8')";
/// The journal permits one running importer. Both reads see the same snapshot from before the
/// merge, so even unchanged conflicts count as updates without relying on system columns.
const MERGE: &str = "WITH merged AS (
        INSERT INTO public.wifi_access_point (
            external_id, name, address, geom, status, access_point_count, coverage_radius_m,
            network_name, access_type, source_updated_at, adm_area_id, district_id)
        SELECT external_id, name, address,
            ST_SetSRID(ST_MakePoint(longitude::double precision, latitude::double precision), 4326),
            status, access_point_count::integer, coverage_radius_m::integer,
            network_name, access_type, source_updated_at::date, adm_area_id::integer,
            district_id::integer
        FROM public.wifi_access_point_stage WHERE job_id = $1
        ON CONFLICT (external_id) DO UPDATE SET
            name = excluded.name, address = excluded.address, geom = excluded.geom,
            status = excluded.status, access_point_count = excluded.access_point_count,
            coverage_radius_m = excluded.coverage_radius_m, network_name = excluded.network_name,
            access_type = excluded.access_type, source_updated_at = excluded.source_updated_at,
            adm_area_id = excluded.adm_area_id, district_id = excluded.district_id
        RETURNING external_id
    )
    SELECT count(*) FILTER (WHERE existing.id IS NULL), count(existing.id)
    FROM merged LEFT JOIN public.wifi_access_point existing USING (external_id)";
const CLEANUP: &str = "DELETE FROM public.wifi_access_point_stage WHERE job_id = $1";
/// Rows are sent to the server in pieces of about this size.
const BUFFER: usize = 64 * 1024;

/// The loader over `COPY` and one upsert statement.
pub struct PostgresWifiImportLoader;

#[async_trait]
impl WifiImportLoader for PostgresWifiImportLoader {
    async fn load(
        &self,
        transaction: &mut PgConnection,
        job_id: Uuid,
        rows: &mut dyn RowSource,
    ) -> anyhow::Result<MergeResult> {
        anyhow::ensure!(
            transaction.is_in_transaction(),
            "Wi-Fi import requires an explicit transaction"
        );
        let mut copy = transaction.copy_in_raw(COPY).await?;
        match send(&mut copy, job_id, rows).await {
            Ok(()) => {
                copy.finish().await?;
            }
            Err(error) => {
                copy.abort("the rows could not be read").await?;
                return Err(error);
            }
        }
        let (inserted, updated): (i64, i64) = sqlx::query_as(MERGE)
            .bind(job_id)
            .fetch_one(&mut *transaction)
            .await?;
        sqlx::query(CLEANUP)
            .bind(job_id)
            .execute(transaction)
            .await?;
        Ok(MergeResult {
            inserted: u64::try_from(inserted)?,
            updated: u64::try_from(updated)?,
        })
    }
}

async fn send(
    copy: &mut PgCopyIn<&mut PgConnection>,
    job_id: Uuid,
    rows: &mut dyn RowSource,
) -> anyhow::Result<()> {
    let mut buffer = String::new();
    while let Some(row) = rows.next_row()? {
        encode(&mut buffer, job_id, &row)?;
        if buffer.len() >= BUFFER {
            copy.send(buffer.as_bytes()).await?;
            buffer.clear();
        }
    }
    if !buffer.is_empty() {
        copy.send(buffer.as_bytes()).await?;
    }
    Ok(())
}

/// Appends one CSV line. A quoted field is a string, even an empty one; nothing at all is NULL.
fn encode(line: &mut String, job_id: Uuid, row: &MappedRecord) -> anyhow::Result<()> {
    let value = |key: &str| {
        row.values
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    line.push_str(&format!("{job_id},{},{}", row.number, row.source_line));
    for key in REQUIRED {
        let found = value(key).ok_or_else(|| anyhow::anyhow!("Missing required column {key}"))?;
        field(line, Some(found));
    }
    for key in OPTIONAL {
        field(line, value(key));
    }
    line.push('\n');
    Ok(())
}

fn field(line: &mut String, value: Option<&str>) {
    line.push(',');
    if let Some(value) = value {
        line.push('"');
        line.push_str(&value.replace('"', "\"\""));
        line.push('"');
    }
}
