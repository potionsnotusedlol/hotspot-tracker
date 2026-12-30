//! Validation of mapped rows (FR-IMP-05). The database keeps the keys seen, so memory does not
//! grow with the file.

use async_trait::async_trait;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::importing::dataset::Dataset;
use crate::importing::mapper::MappedRecord;
use crate::importing::normalizer::strip;
use crate::importing::stages::{CsvRowValidator, Decision, FieldError};

/// One instance per attempt: the duplicates belong to one job and one generation.
pub struct PostgresRowValidator {
    pub dataset: Dataset,
    pub generation: i64,
}

#[async_trait]
impl CsvRowValidator for PostgresRowValidator {
    async fn validate(
        &self,
        connection: &mut PgConnection,
        job_id: Uuid,
        row: &MappedRecord,
    ) -> anyhow::Result<Decision> {
        let value = |key: &str| {
            row.values
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        let blank = |key: &str| value(key).is_none_or(|text| strip(text).is_empty());
        let Some(key) = value("external_id").filter(|key| !strip(key).is_empty()) else {
            return Ok(invalid("external_id"));
        };
        let inserted = sqlx::query(
            "INSERT INTO import_seen(job_id, generation, external_id) VALUES ($1, $2, $3) \
             ON CONFLICT DO NOTHING",
        )
        .bind(job_id)
        .bind(self.generation)
        .bind(key)
        .execute(&mut *connection)
        .await?
        .rows_affected();
        if inserted == 0 {
            return Ok(reject("external_id", "Duplicate identifier"));
        }
        let wifi = self.dataset == Dataset::AccessPoints;
        if wifi && blank("name") {
            return Ok(invalid("name"));
        }
        if (wifi || self.dataset == Dataset::Houses) && blank("address") {
            return Ok(invalid("address"));
        }
        let Some(longitude) = coordinate(value("longitude")).filter(|x| x.abs() <= 180.0) else {
            return Ok(invalid("longitude"));
        };
        let Some(latitude) = coordinate(value("latitude")).filter(|y| y.abs() <= 90.0) else {
            return Ok(invalid("latitude"));
        };
        if wifi && !at_least(value("access_point_count"), 1) {
            return Ok(invalid("access_point_count"));
        }
        if wifi && !at_least(value("coverage_radius_m"), 0) {
            return Ok(invalid("coverage_radius_m"));
        }
        let inside: Option<bool> = sqlx::query_scalar(
            "SELECT CASE WHEN EXISTS (SELECT FROM adm_area) THEN EXISTS (SELECT FROM adm_area \
             WHERE ST_Covers(geom, ST_SetSRID(ST_Point($1, $2), 4326))) END",
        )
        .bind(longitude)
        .bind(latitude)
        .fetch_one(connection)
        .await?;
        let inside = inside.ok_or_else(|| anyhow::anyhow!("Missing administrative boundaries"))?;
        Ok(if inside {
            Decision::Accept
        } else {
            Decision::SkipOutsideMoscow
        })
    }
}

fn coordinate(value: Option<&str>) -> Option<f64> {
    value
        .filter(|text| is_number(text))?
        .replace(',', ".")
        .parse()
        .ok()
}

/// Digits with an optional sign and an optional decimal part after a point or a comma.
pub(crate) fn is_number(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once(['.', ',']) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    digits(whole) && fraction.is_none_or(digits)
}

fn at_least(value: Option<&str>, minimum: i32) -> bool {
    value
        .and_then(|text| text.parse::<i32>().ok())
        .is_some_and(|number| number >= minimum)
}

fn invalid(key: &str) -> Decision {
    reject(key, "Missing or invalid value")
}

fn reject(key: &str, message: &str) -> Decision {
    Decision::Reject(FieldError {
        field: Some(key.into()),
        message: message.into(),
    })
}
