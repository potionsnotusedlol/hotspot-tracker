//! Loading of prepared Wi-Fi rows (FR-IMP-04). The target tables are not in the migrations yet, so
//! the test creates them as the FR-DB-02 contract describes them.

mod common;

use common::TestApp;
use hotspot_server::importing::loader::PostgresWifiImportLoader;
use hotspot_server::importing::mapper::MappedRecord;
use hotspot_server::importing::stages::{MergeResult, RowSource, WifiImportLoader};
use sqlx::PgPool;
use uuid::Uuid;

const SCHEMA: &str = "
CREATE EXTENSION IF NOT EXISTS postgis;
CREATE TABLE wifi_access_point (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    external_id text NOT NULL UNIQUE, name text NOT NULL, address text NOT NULL,
    geom geometry(Point, 4326) NOT NULL, status text NOT NULL,
    access_point_count integer NOT NULL, coverage_radius_m integer NOT NULL,
    network_name text NOT NULL, access_type text NOT NULL,
    source_updated_at date, ao_id integer, district_id integer);
CREATE TABLE wifi_access_point_stage (
    job_id uuid NOT NULL, record_number bigint NOT NULL, source_line bigint NOT NULL,
    external_id text, name text, address text, longitude text, latitude text, status text,
    access_point_count text, coverage_radius_m text, network_name text, access_type text,
    source_updated_at text, ao_id text, district_id text,
    PRIMARY KEY (job_id, record_number));";

/// Rows handed out one by one; `fail_at_end` stands for a source that cannot be read further.
struct Rows {
    rows: std::vec::IntoIter<MappedRecord>,
    fail_at_end: bool,
}

impl RowSource for Rows {
    fn next_row(&mut self) -> anyhow::Result<Option<MappedRecord>> {
        match self.rows.next() {
            None if self.fail_at_end => anyhow::bail!("the file cannot be read"),
            row => Ok(row),
        }
    }
}

fn row(number: u64, external_id: &str, name: &str) -> MappedRecord {
    let values = [
        ("name", name),
        ("external_id", external_id),
        ("address", ""),
        ("longitude", "37.59"),
        ("latitude", "55.75"),
        ("status", "ACTIVE"),
        ("access_point_count", "2"),
        ("coverage_radius_m", "50"),
        ("network_name", "Moscow \"Free\", Wi-Fi"),
        ("access_type", "open\nfor all"),
    ];
    MappedRecord {
        number,
        source_line: number + 2,
        values: values
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .to_vec(),
    }
}

async fn database() -> TestApp {
    let app = TestApp::start().await;
    sqlx::raw_sql(SCHEMA).execute(&app.pool).await.unwrap();
    app
}

/// Loads the rows in one transaction that is committed only on success.
async fn load(pool: &PgPool, rows: Vec<MappedRecord>, fail: bool) -> anyhow::Result<MergeResult> {
    let mut source = Rows {
        rows: rows.into_iter(),
        fail_at_end: fail,
    };
    let mut transaction = pool.begin().await?;
    let result = PostgresWifiImportLoader
        .load(&mut transaction, Uuid::new_v4(), &mut source)
        .await;
    if result.is_ok() {
        transaction.commit().await?;
    } else {
        transaction.rollback().await?;
    }
    result
}

fn counts(inserted: u64, updated: u64) -> MergeResult {
    MergeResult { inserted, updated }
}

#[tokio::test]
async fn new_locations_are_inserted_and_known_ones_updated_in_place() {
    let app = database().await;
    let mut first = row(3, "a", "First");
    first
        .values
        .push(("source_updated_at".into(), "2026-05-01".into()));
    let result = load(&app.pool, vec![first, row(4, "b", "Second")], false).await;
    assert_eq!(result.unwrap(), counts(2, 0));
    let id: i64 = app
        .count("SELECT id FROM wifi_access_point WHERE external_id = 'a'")
        .await;

    let again = vec![row(3, "a", "Renamed"), row(4, "c", "Third")];
    assert_eq!(load(&app.pool, again, false).await.unwrap(), counts(1, 1));
    let found: (i64, String, f64, f64, String, String, String, bool, bool) = sqlx::query_as(
        "SELECT id, name, ST_X(geom), ST_Y(geom), network_name, access_type, address, \
         source_updated_at IS NULL, ao_id IS NULL FROM wifi_access_point WHERE external_id = 'a'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let expected = (
        id,
        "Renamed".to_owned(),
        37.59,
        55.75,
        "Moscow \"Free\", Wi-Fi".to_owned(),
        "open\nfor all".to_owned(),
        String::new(),
        true,
        true,
    );
    assert_eq!(found, expected);
    assert_eq!(app.count("SELECT count(*) FROM wifi_access_point").await, 3);
    assert_eq!(
        app.count("SELECT count(*) FROM wifi_access_point_stage")
            .await,
        0
    );
}

#[tokio::test]
async fn rows_of_other_jobs_are_left_alone_and_an_empty_input_changes_nothing() {
    let app = database().await;
    sqlx::query(
        "INSERT INTO wifi_access_point_stage (job_id, record_number, source_line, external_id) \
         VALUES (gen_random_uuid(), 1, 3, 'other')",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        load(&app.pool, Vec::new(), false).await.unwrap(),
        counts(0, 0)
    );
    assert_eq!(
        app.count("SELECT count(*) FROM wifi_access_point_stage")
            .await,
        1
    );
    assert_eq!(app.count("SELECT count(*) FROM wifi_access_point").await, 0);
}

#[tokio::test]
async fn a_large_input_is_sent_in_pieces() {
    let app = database().await;
    let rows = (0..3000)
        .map(|n| row(n + 1, &n.to_string(), "Point"))
        .collect();
    assert_eq!(load(&app.pool, rows, false).await.unwrap(), counts(3000, 0));
}

#[tokio::test]
async fn a_failure_leaves_nothing_behind() {
    let app = database().await;
    let mut incomplete = row(2, "b", "Second");
    incomplete.values.retain(|(key, _)| key != "latitude");
    let error = load(&app.pool, vec![row(1, "a", "First"), incomplete], false)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Missing required column latitude");

    let error = load(&app.pool, vec![row(1, "a", "First")], true)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "the file cannot be read");

    let mut wrong = row(1, "a", "First");
    wrong.values[3].1 = "east".into();
    assert!(load(&app.pool, vec![wrong], false).await.is_err());

    for table in [
        "SELECT count(*) FROM wifi_access_point",
        "SELECT count(*) FROM wifi_access_point_stage",
    ] {
        assert_eq!(app.count(table).await, 0);
    }
    assert_eq!(
        load(&app.pool, vec![row(1, "a", "First")], false)
            .await
            .unwrap(),
        counts(1, 0)
    );
}

#[tokio::test]
async fn a_transaction_is_required() {
    let app = database().await;
    let mut connection = app.pool.acquire().await.unwrap();
    let mut source = Rows {
        rows: Vec::new().into_iter(),
        fail_at_end: false,
    };
    let result = PostgresWifiImportLoader
        .load(&mut connection, Uuid::new_v4(), &mut source)
        .await;
    assert!(result.is_err());
}
