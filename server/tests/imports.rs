//! Import of an access point file from the upload to the published points (FR-IMP-05 to
//! FR-IMP-12), over a real database with two made-up administrative areas.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use common::{Reply, TestApp, assert_problem};
use hotspot_server::importing::areas::PostgresAreaResolver;
use hotspot_server::importing::dataset::Dataset;
use hotspot_server::importing::jobs::{Calculations, ImportRecovery as _, RecoveryOutcome};
use hotspot_server::importing::schedule::submit_file;
use hotspot_server::importing::stages::{AdministrativeAreaResolver as _, AreaMatch, Point};
use hotspot_server::importing::worker::ImportWorker;
use hotspot_server::maintenance;
use hotspot_server::ports::Ports;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use tower::ServiceExt as _;
use uuid::Uuid;

const HEADER: &str = "\"global_id\";\"Name\";\"Location\";\"Longitude_WGS84\";\"Latitude_WGS84\";\
     \"FunctionFlag\";\"NumberOfAccessPoints\";\"CoverageArea\";\"WiFiName\";\"AccessFlag\";";
const TITLES: &str = "\"global_id\";\"Наименование\";\"Месторасположение\";\"Долгота\";\"Широта\";\
     \"Признак\";\"Количество\";\"Зона\";\"Имя сети\";\"Условия\";";
/// In the district of the first okrug.
const DISTRICT: (&str, &str) = ("37.60", "55.75");

/// External id, name, address, status, okrug, district and longitude of a loaded point.
type StoredPoint = (
    String,
    String,
    String,
    String,
    Option<i32>,
    Option<i32>,
    f64,
);

/// Remembers the calls instead of calculating.
#[derive(Default)]
struct Calc {
    calls: Mutex<Vec<&'static str>>,
    broken: AtomicBool,
}

impl Calc {
    fn call(&self, name: &'static str) -> anyhow::Result<()> {
        anyhow::ensure!(!self.broken.load(Ordering::SeqCst), "calculation failed");
        self.calls.lock().unwrap().push(name);
        Ok(())
    }
}

#[async_trait]
impl Calculations for Calc {
    async fn rebuild_links(&self, _: &mut PgConnection, _: Uuid) -> anyhow::Result<()> {
        self.call("links")
    }

    async fn rebuild_profiles(&self, _: &mut PgConnection, _: Uuid) -> anyhow::Result<()> {
        self.call("profiles")
    }

    async fn invalidate_caches(&self, _: &mut PgConnection, _: Uuid) -> anyhow::Result<()> {
        self.call("caches")
    }
}

/// Okrug 1 is 37.5..37.7 by 55.7..55.8 with the district 37.55..37.65 by 55.72..55.78.
async fn boundaries(pool: &PgPool) {
    sqlx::raw_sql(
        "INSERT INTO adm_area(name, short_name, geom) VALUES ('Central', 'C', ST_Multi(ST_MakeEnvelope(37.5, 55.7, 37.7, 55.8, 4326)));
         INSERT INTO district(adm_area_id, name, geom) VALUES (1, 'Arbat', ST_Multi(ST_MakeEnvelope(37.55, 55.72, 37.65, 55.78, 4326)));",
    )
    .execute(pool)
    .await
    .unwrap();
}

struct Importer {
    app: TestApp,
    calc: Arc<Calc>,
    token: String,
}

impl Importer {
    async fn start() -> Self {
        Self::start_with(|_| {}).await
    }

    async fn start_with(configure: impl FnOnce(&mut hotspot_server::config::Config)) -> Self {
        let calc = Arc::new(Calc::default());
        let mut ports = Ports::demo();
        ports.calculations = Some(calc.clone());
        let app = TestApp::start_app(configure, ports).await;
        boundaries(&app.pool).await;
        let token = app.admin_token().await;
        Self { app, calc, token }
    }

    fn worker(&self) -> ImportWorker {
        ImportWorker::new(
            self.app.pool.clone(),
            self.app.state.ports.calculations.clone(),
        )
    }

    async fn upload(&self, parts: &[Part<'_>]) -> Reply {
        upload(&self.app, Some(&self.token), parts).await
    }

    /// Queues the file and returns the id of the job. The delimiter is named, as a broken record
    /// in the sample keeps it from being detected.
    async fn queue(&self, content: &str) -> String {
        let [dataset, file] = parts("wifi.csv", content.as_bytes());
        let reply = self
            .upload(&[dataset, file, ("delimiter", None, b";")])
            .await;
        assert_eq!(reply.status.as_u16(), 202, "{}", reply.body);
        reply.body["id"].as_str().unwrap().to_owned()
    }

    async fn job(&self, id: &str) -> Value {
        let path = format!("/api/v1/admin/imports/{id}");
        let reply = self.app.get(&path, Some(&self.token)).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.body);
        reply.body
    }

    /// The status, the headers and the text of the export of rejected rows.
    async fn export(&self, id: &str) -> (u16, String, String) {
        let request = Request::builder()
            .uri(format!("/api/v1/admin/imports/{id}/rejected"))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
            .body(Body::empty())
            .unwrap();
        let response = self.app.router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let headers = [header::CONTENT_TYPE, header::CONTENT_DISPOSITION]
            .map(|name| {
                response
                    .headers()
                    .get(name)
                    .map_or("", |value| value.to_str().unwrap())
                    .to_owned()
            })
            .join(" | ");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, String::from_utf8(body.to_vec()).unwrap())
    }

    /// Files left in the import directory.
    fn files(&self) -> usize {
        std::fs::read_dir(&self.app.state.config.imports.directory)
            .map_or(0, |entries| entries.count())
    }

    async fn expire_lease(&self) {
        sqlx::query(
            "UPDATE import_job SET lease_until = clock_timestamp() - interval '1 second' \
             WHERE status = 'RUNNING'",
        )
        .execute(&self.app.pool)
        .await
        .unwrap();
    }
}

/// Name, file name of a file part and the content.
type Part<'a> = (&'a str, Option<&'a str>, &'a [u8]);

fn parts<'a>(file_name: &'a str, content: &'a [u8]) -> [Part<'a>; 2] {
    [
        ("dataset", None, b"ACCESS_POINTS"),
        ("file", Some(file_name), content),
    ]
}

async fn upload(app: &TestApp, token: Option<&str>, parts: &[Part<'_>]) -> Reply {
    let boundary = "5f0e2c1b-boundary";
    let mut body = Vec::new();
    for (name, file_name, content) in parts {
        let file = file_name.map_or(String::new(), |file| format!("; filename=\"{file}\""));
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let mut request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/admin/imports")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        );
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    app.reply(request.body(Body::from(body)).unwrap()).await
}

fn row(id: &str, name: &str, at: (&str, &str), status: &str) -> String {
    let (longitude, latitude) = at;
    format!(
        "\"{id}\";\"{name}\";\"Arbat   street\";\"{longitude}\";\"{latitude}\";\"{status}\";\"2\";\
         \"50\";\"Moscow_WiFi_Free\";\"open\";"
    )
}

fn file(rows: &[String]) -> String {
    format!("{HEADER}\n{TITLES}\n{}\n", rows.join("\n"))
}

/// Ten data rows: three good, one outside Moscow and six bad ones.
fn mixed() -> String {
    file(&[
        row("1", "  Point   one ", DISTRICT, "действует"),
        row("2", "Point two", ("37.69", "55.71"), "ACTIVE"),
        row("3", "Far away", ("30.3", "59.9"), "действует"),
        row("1", "Again", DISTRICT, "действует"),
        row("4", "No latitude", ("37.60", "north"), "действует"),
        row("5", "Odd status", DISTRICT, "broken"),
        row("2", "=SUM(A1)", DISTRICT, "действует"),
        "\"7\";\"a\"b\";".into(),
        row("8", "Comma", ("37,61", "55,75"), "действует"),
        "\"9\";\"short\";".into(),
    ])
}

/// Two good rows.
fn clean() -> String {
    file(&[
        row("1", "Point one", DISTRICT, "действует"),
        row("2", "Point two", DISTRICT, "действует"),
    ])
}

fn error(line: u64, field: Option<&str>, message: &str) -> Value {
    json!({ "line": line, "field": field, "message": message })
}

#[tokio::test]
async fn an_uploaded_file_is_processed_and_published() {
    let importer = Importer::start().await;
    let content = mixed();
    let [dataset, file_part] = parts("wifi.csv", content.as_bytes());
    let reply = importer
        .upload(&[dataset, file_part, ("delimiter", None, b";")])
        .await;
    assert_eq!(reply.status.as_u16(), 202, "{}", reply.body);
    let id = reply.body["id"].as_str().unwrap();
    assert_eq!(
        reply.headers[header::LOCATION],
        format!("/api/v1/admin/imports/{id}")
    );
    assert_eq!(reply.body["dataset"], "ACCESS_POINTS");
    assert_eq!(reply.body["fileName"], "wifi.csv");
    assert_eq!(reply.body["status"], "PENDING");
    let queued = importer.job(id).await;
    assert_eq!(queued["startedBy"], "admin@example.com");
    assert_eq!(queued["stage"], Value::Null);
    assert_eq!(queued["inserted"], Value::Null);

    importer.worker().poll().await.unwrap();

    let job = importer.job(id).await;
    assert_eq!(job["status"], "DONE");
    assert_eq!(job["stage"], Value::Null);
    let counts = [
        "rowsRead",
        "inserted",
        "updated",
        "rejected",
        "skippedOutsideMoscow",
    ]
    .map(|name| job[name].as_u64().unwrap());
    assert_eq!(counts, [10, 3, 0, 6, 1]);
    assert_eq!(
        job["errors"],
        json!([
            error(6, Some("global_id"), "Duplicate identifier"),
            error(7, Some("Latitude_WGS84"), "Missing or invalid value"),
            error(8, Some("FunctionFlag"), "Unrecognized value"),
            error(9, Some("global_id"), "Duplicate identifier"),
            error(10, None, "INVALID_QUOTE"),
            error(12, None, "FIELD_COUNT_MISMATCH"),
        ])
    );
    assert_eq!(
        *importer.calc.calls.lock().unwrap(),
        ["links", "profiles", "caches"]
    );
    let points: Vec<StoredPoint> = sqlx::query_as(
        "SELECT external_id, name, address, status, adm_area_id, district_id, ST_X(geom) \
             FROM wifi_access_point ORDER BY external_id",
    )
    .fetch_all(&importer.app.pool)
    .await
    .unwrap();
    let point = |id: &str, name: &str, district, longitude| {
        (
            id.to_owned(),
            name.to_owned(),
            "Arbat street".to_owned(),
            "ACTIVE".to_owned(),
            Some(1),
            district,
            longitude,
        )
    };
    assert_eq!(
        points,
        [
            point("1", "Point one", Some(1), 37.60),
            point("2", "Point two", None, 37.69),
            point("8", "Comma", Some(1), 37.61),
        ]
    );
    let stats: (i64, i64) =
        sqlx::query_as("SELECT locations, devices::bigint FROM wifi_district_stats")
            .fetch_one(&importer.app.pool)
            .await
            .unwrap();
    assert_eq!(stats, (2, 4));
    assert_eq!(importer.files(), 0);
    for table in [
        "SELECT count(*) FROM import_seen",
        "SELECT count(*) FROM wifi_access_point_stage",
    ] {
        assert_eq!(importer.app.count(table).await, 0);
    }
}

#[tokio::test]
async fn rejected_rows_can_be_exported_corrected_and_loaded_again() {
    let importer = Importer::start().await;
    let id = importer.queue(&mixed()).await;
    importer.worker().poll().await.unwrap();

    let (status, headers, text) = importer.export(&id).await;
    assert_eq!(status, 200, "{text}");
    let today: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'Europe/Moscow', 'YYYY-MM-DD')")
            .fetch_one(&importer.app.pool)
            .await
            .unwrap();
    assert_eq!(
        headers,
        format!(
            "text/csv;charset=UTF-8 | attachment; \
             filename=\"rejected-access-points-{today}.csv\""
        )
    );
    let lines: Vec<&str> = text
        .strip_prefix('\u{feff}')
        .unwrap()
        .split_terminator("\r\n")
        .collect();
    assert_eq!(lines.len(), 8, "{text}");
    let header = format!("import_line;import_error;{HEADER}\"\"");
    assert_eq!(lines[0], header);
    let formula = lines[5];
    assert!(
        formula.starts_with("9;\"Duplicate identifier\";\"2\";\"'=SUM(A1)\";"),
        "{formula}"
    );
    assert_eq!(
        lines[6],
        "10;\"INVALID_QUOTE\";\"\"\"7\"\";\"\"a\"\"b\"\";\n\""
    );

    // The corrected file keeps the two added columns and the apostrophe.
    let corrected = format!(
        "{}\r\n{}\r\n{}\r\n",
        lines[0],
        lines[1],
        formula.replacen("\"2\";", "\"10\";", 1)
    );
    let again = importer.queue(&corrected).await;
    importer.worker().poll().await.unwrap();
    let job = importer.job(&again).await;
    assert_eq!(job["status"], "DONE", "{job}");
    assert_eq!(job["inserted"], 1);
    assert_eq!(job["rejected"], 0);
    let name: String =
        sqlx::query_scalar("SELECT name FROM wifi_access_point WHERE external_id = '10'")
            .fetch_one(&importer.app.pool)
            .await
            .unwrap();
    assert_eq!(name, "=SUM(A1)");
    // Without rejections there are the header rows only.
    let (_, _, empty) = importer.export(&again).await;
    assert_eq!(empty.split_terminator("\r\n").count(), 2, "{empty}");
}

#[tokio::test]
async fn an_interrupted_reading_resumes_without_counting_twice() {
    let importer = Importer::start().await;
    let mut rows: Vec<String> = (1..=250)
        .map(|n| row(&n.to_string(), "Point", DISTRICT, "действует"))
        .collect();
    // One bad row in the first transaction and one in the second.
    rows[10] = row("1", "Again", DISTRICT, "действует");
    rows[119] = row("120", "Odd", DISTRICT, "broken");
    let id = importer.queue(&file(&rows)).await;
    sqlx::raw_sql(
        "CREATE FUNCTION stop_here() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'the database went away'; END $$;
         CREATE TRIGGER stop_here BEFORE INSERT ON import_seen FOR EACH ROW \
         WHEN (NEW.external_id = '150') EXECUTE FUNCTION stop_here();",
    )
    .execute(&importer.app.pool)
    .await
    .unwrap();

    assert!(importer.worker().poll().await.is_err());
    let job = importer.job(&id).await;
    assert_eq!(job["status"], "RUNNING");
    assert_eq!(job["stage"], "READING");
    assert_eq!(job["rowsRead"], 98);
    assert_eq!(job["rejected"], 1);
    let uuid = Uuid::parse_str(&id).unwrap();
    assert_eq!(
        importer.worker().resume(uuid).await.unwrap(),
        RecoveryOutcome::Busy
    );

    sqlx::raw_sql("DROP TRIGGER stop_here ON import_seen")
        .execute(&importer.app.pool)
        .await
        .unwrap();
    importer.expire_lease().await;
    assert_eq!(
        importer.worker().resume(uuid).await.unwrap(),
        RecoveryOutcome::ReplayedInput
    );
    let job = importer.job(&id).await;
    assert_eq!(job["status"], "DONE", "{job}");
    assert_eq!(job["rowsRead"], 250);
    assert_eq!(job["inserted"], 248);
    assert_eq!(job["rejected"], 2);
    assert_eq!(job["errors"].as_array().unwrap().len(), 2);
    assert_eq!(
        importer.worker().resume(uuid).await.unwrap(),
        RecoveryOutcome::NotInterrupted
    );
    assert_eq!(
        importer.worker().resume(Uuid::new_v4()).await.unwrap(),
        RecoveryOutcome::UnknownJob
    );
}

#[tokio::test]
async fn a_failed_publication_is_repeated_without_loading_again() {
    let importer = Importer::start().await;
    let id = importer
        .queue(&file(&[row("1", "Point", DISTRICT, "действует")]))
        .await;
    importer.calc.broken.store(true, Ordering::SeqCst);
    assert!(importer.worker().poll().await.is_err());
    let job = importer.job(&id).await;
    assert_eq!(job["status"], "RUNNING");
    assert_eq!(job["stage"], "RECALCULATING");
    assert_eq!(job["inserted"], 1);
    assert_eq!(importer.files(), 0);

    importer.calc.broken.store(false, Ordering::SeqCst);
    importer.expire_lease().await;
    let uuid = Uuid::parse_str(&id).unwrap();
    assert_eq!(
        importer.worker().resume(uuid).await.unwrap(),
        RecoveryOutcome::ResumedRecalculation
    );
    assert_eq!(importer.job(&id).await["status"], "DONE");
}

#[tokio::test]
async fn a_changed_input_fails_the_job_and_loads_nothing() {
    let importer = Importer::start().await;
    let id = importer.queue(&mixed()).await;
    let source = std::fs::read_dir(&importer.app.state.config.imports.directory)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(source, "changed").unwrap();

    let error = importer.worker().poll().await.unwrap_err();
    assert_eq!(error.to_string(), "Input changed");
    let job = importer.job(&id).await;
    assert_eq!(job["status"], "FAILED");
    assert_eq!(job["stage"], "READING");
    assert_eq!(job["failureReason"], "Cannot process the stored input");
    assert_eq!(importer.files(), 0);
    assert_eq!(
        importer
            .app
            .count("SELECT count(*) FROM wifi_access_point")
            .await,
        0
    );
    // The next file is processed.
    let next = importer.queue(&mixed()).await;
    importer.worker().poll().await.unwrap();
    assert_eq!(importer.job(&next).await["status"], "DONE");
}

#[tokio::test]
async fn a_file_in_windows_1251_is_recognised() {
    let importer = Importer::start().await;
    let content = file(&[row("1", "Точка доступа", DISTRICT, "действует")]);
    let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(&content);
    let reply = importer.upload(&parts("wifi.csv", &bytes)).await;
    assert_eq!(reply.status.as_u16(), 202, "{}", reply.body);
    importer.worker().poll().await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM wifi_access_point")
        .fetch_one(&importer.app.pool)
        .await
        .unwrap();
    assert_eq!(name, "Точка доступа");
}

#[tokio::test]
async fn refused_uploads_leave_nothing_behind() {
    let importer = Importer::start().await;
    let good = clean();
    let content = good.as_bytes();
    assert_eq!(
        upload(&importer.app, None, &parts("wifi.csv", content))
            .await
            .status
            .as_u16(),
        401
    );
    importer.app.register("user@example.com").await;
    let user = importer
        .app
        .login("user@example.com", common::PASSWORD)
        .await;
    let user = user.body["accessToken"].as_str().unwrap();
    assert_eq!(
        upload(&importer.app, Some(user), &parts("wifi.csv", content))
            .await
            .status
            .as_u16(),
        403
    );

    let dataset: Part = ("dataset", None, b"ACCESS_POINTS");
    let file_part: Part = ("file", Some("wifi.csv"), content);
    let missing_column = good.replace("\"CoverageArea\";", "\"Area\";");
    for refused in [
        vec![dataset],
        vec![dataset, ("file", None, content)],
        vec![file_part],
        vec![("dataset", None, b"ROADS"), file_part],
        vec![dataset, ("file", Some("wifi.zip"), content)],
        vec![dataset, ("file", Some("dir/wifi.csv"), content)],
        vec![dataset, file_part, ("encoding", None, b"koi8-r")],
        vec![dataset, file_part, ("delimiter", None, b";;")],
        vec![dataset, file_part, ("delimiter", None, b"\"")],
        vec![
            dataset,
            ("file", Some("wifi.csv"), missing_column.as_bytes()),
        ],
        vec![dataset, ("file", Some("wifi.csv"), b"")],
        vec![dataset, ("file", Some("wifi.csv"), HEADER.as_bytes())],
    ] {
        let reply = importer.upload(&refused).await;
        assert_problem(&reply, 400, "VALIDATION_FAILED");
    }
    let json = importer
        .app
        .send(
            Method::POST,
            "/api/v1/admin/imports",
            Some(&importer.token),
            Some("{}".into()),
        )
        .await;
    assert_problem(&json, 400, "VALIDATION_FAILED");
    let houses: Part = (
        "file",
        Some("houses.csv"),
        b"house_id,latitude,longitude,address\n1,55.75,37.6,Arbat\n",
    );
    let reply = importer
        .upload(&[("dataset", None, b"HOUSES"), houses])
        .await;
    assert_problem(&reply, 503, "IMPORT_UNAVAILABLE");
    assert_eq!(importer.files(), 0);

    importer.queue(&good).await;
    let second = importer.upload(&[dataset, file_part]).await;
    assert_problem(&second, 409, "IMPORT_IN_PROGRESS");
    assert_eq!(importer.files(), 1);
}

#[tokio::test]
async fn a_file_over_the_limit_is_refused() {
    let importer = Importer::start_with(|config| config.imports.max_bytes = 100).await;
    let reply = importer
        .upload(&parts("wifi.csv", mixed().as_bytes()))
        .await;
    assert_problem(&reply, 413, "FILE_TOO_LARGE");
    assert_eq!(importer.files(), 0);
}

#[tokio::test]
async fn without_calculations_or_boundaries_no_file_is_accepted() {
    let content = clean();
    let app = TestApp::start().await;
    boundaries(&app.pool).await;
    let token = app.admin_token().await;
    let reply = upload(&app, Some(&token), &parts("wifi.csv", content.as_bytes())).await;
    assert_problem(&reply, 503, "IMPORT_UNAVAILABLE");
    // The worker leaves the journal alone.
    ImportWorker::new(app.pool.clone(), None)
        .poll()
        .await
        .unwrap();

    let importer = Importer::start().await;
    sqlx::raw_sql("DELETE FROM district")
        .execute(&importer.app.pool)
        .await
        .unwrap();
    let reply = importer
        .upload(&parts("wifi.csv", content.as_bytes()))
        .await;
    assert_problem(&reply, 503, "IMPORT_UNAVAILABLE");
}

#[tokio::test]
async fn the_journal_is_paged_and_the_export_expires() {
    let importer = Importer::start().await;
    let token = Some(importer.token.as_str());
    let first = importer.queue(&mixed()).await;
    let (status, _, body) = importer.export(&first).await;
    assert_eq!(status, 409, "{body}");
    importer.worker().poll().await.unwrap();
    let second = importer.queue(&mixed()).await;

    let list = |query: &str| format!("/api/v1/admin/imports{query}");
    let page = importer.app.get(&list("?size=1&page=1"), token).await.body;
    assert_eq!(page["totalElements"], 2);
    assert_eq!(page["totalPages"], 2);
    assert_eq!(page["content"][0]["id"], first.as_str());
    let pending = importer.app.get(&list("?status=PENDING"), token).await.body;
    assert_eq!(pending["content"][0]["id"], second.as_str());
    assert_eq!(pending["totalElements"], 1);
    let houses = importer.app.get(&list("?dataset=HOUSES"), token).await.body;
    assert_eq!(houses["content"], json!([]));
    for query in [
        "?page=-1",
        "?page=10001",
        "?size=0",
        "?size=101",
        "?size=ten",
        "?status=done",
        "?dataset=ROADS",
    ] {
        let reply = importer.app.get(&list(query), token).await;
        assert_problem(&reply, 400, "VALIDATION_FAILED");
    }
    let unknown = format!("/api/v1/admin/imports/{}", Uuid::new_v4());
    assert_problem(&importer.app.get(&unknown, token).await, 404, "NOT_FOUND");
    let rejected = format!("{unknown}/rejected");
    assert_problem(&importer.app.get(&rejected, token).await, 404, "NOT_FOUND");
    let wrong = importer.app.get(&list("/abc"), token).await;
    assert_problem(&wrong, 400, "VALIDATION_FAILED");
    assert_eq!(importer.app.get(&list(""), None).await.status.as_u16(), 401);

    sqlx::query(
        "UPDATE import_job SET finished_at = now() - interval '721 hours' WHERE status = 'DONE'",
    )
    .execute(&importer.app.pool)
    .await
    .unwrap();
    let reply = importer
        .app
        .get(&format!("/api/v1/admin/imports/{first}/rejected"), token)
        .await;
    assert_problem(&reply, 410, "REJECTED_FILE_EXPIRED");
    maintenance::run_once(
        &importer.app.pool,
        importer.app.state.config.audit_retention,
    )
    .await
    .unwrap();
    let kept = importer
        .app
        .count(
            "SELECT count(*) FROM import_rejection r JOIN import_job j ON j.id = r.job_id \
             WHERE r.source_row IS NOT NULL OR j.source_headers IS NOT NULL",
        )
        .await;
    assert_eq!(kept, 0);
    // The counts and the diagnostics stay.
    let job = importer.job(&first).await;
    assert_eq!(job["rejected"], 6);
    assert_eq!(job["errors"].as_array().unwrap().len(), 6);
}

#[tokio::test]
async fn a_local_file_is_queued_without_an_actor() {
    let importer = Importer::start().await;
    let directory = std::env::temp_dir().join(format!("local_{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("wifi.csv");
    std::fs::write(&path, clean()).unwrap();
    let launcher = &importer.app.state.launcher;

    let receipt = submit_file(launcher, &path, Dataset::AccessPoints, false)
        .await
        .unwrap()
        .unwrap();
    let job = importer.job(&receipt.id.to_string()).await;
    assert_eq!(job["startedBy"], Value::Null);
    assert_eq!(job["fileName"], "wifi.csv");
    // A scheduled occurrence skips the active job, the command line reports it.
    let scheduled = submit_file(launcher, &path, Dataset::AccessPoints, true).await;
    assert_eq!(scheduled.unwrap(), None);
    let repeated = submit_file(launcher, &path, Dataset::AccessPoints, false).await;
    assert_eq!(
        repeated.unwrap_err().to_string(),
        "Import in progress: An import is already active"
    );
    let missing = directory.join("none.csv");
    assert!(
        submit_file(launcher, &missing, Dataset::AccessPoints, false)
            .await
            .is_err()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn areas_are_resolved_by_the_geometry_alone() {
    let app = TestApp::start().await;
    let mut connection = app.pool.acquire().await.unwrap();
    let point = |source_line, longitude, latitude| Point {
        source_line,
        longitude,
        latitude,
    };
    let inside = point(3, 37.60, 55.75);
    let none = PostgresAreaResolver.resolve(&mut connection, &[]).await;
    assert_eq!(none.unwrap(), []);
    // Without the reference data nothing can be resolved.
    assert!(
        PostgresAreaResolver
            .resolve(&mut connection, &[inside])
            .await
            .is_err()
    );
    boundaries(&app.pool).await;
    sqlx::raw_sql(
        "INSERT INTO adm_area(name, short_name, geom) VALUES ('West', 'W', ST_Multi(ST_MakeEnvelope(37.4, 55.7, 37.52, 55.8, 4326)))",
    )
    .execute(&app.pool)
    .await
    .unwrap();

    let points = [
        inside,
        // On the edge of the district.
        point(4, 37.55, 55.75),
        point(5, 37.69, 55.71),
        point(6, 30.3, 59.9),
        // Both okrugs.
        point(7, 37.51, 55.75),
    ];
    let areas = PostgresAreaResolver
        .resolve(&mut connection, &points)
        .await
        .unwrap();
    let found: Vec<_> = areas
        .iter()
        .map(|a| (a.source_line, a.adm_area_id, a.district_id, a.outcome))
        .collect();
    assert_eq!(
        found,
        [
            (3, Some(1), Some(1), AreaMatch::District),
            (4, Some(1), Some(1), AreaMatch::District),
            (5, Some(1), None, AreaMatch::AdmAreaOnly),
            (6, None, None, AreaMatch::NoMatch),
            (7, None, None, AreaMatch::Ambiguous),
        ]
    );
    for wrong in [
        point(0, 37.6, 55.75),
        point(3, 181.0, 55.75),
        point(3, 37.6, f64::NAN),
    ] {
        assert!(
            PostgresAreaResolver
                .resolve(&mut connection, &[wrong])
                .await
                .is_err()
        );
    }
}
