//! PostgreSQL and PostGIS environment over a real database (FR-DB-01).
//!
//! Contract from `docs/contracts/FR-DB-01.md`: PostgreSQL 16 or newer with the `postgis` and
//! `pg_trgm` extensions; the migration role owns the public schema and may run DDL; the
//! application role has no superuser rights and no CREATE on public, and works with the tables
//! that the migration role creates; a point is stored with SRID 4326, X is longitude and Y is
//! latitude.
//!
//! The database is the one `ops/compose/initdb/20-roles.sh` has initialised.

use std::str::FromStr as _;

use hotspot_server::config::Config;
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, Connection as _, PgConnection};
use uuid::Uuid;

fn url(variable: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is not set"))
}

async fn connect(variable: &str) -> PgConnection {
    let options = PgConnectOptions::from_str(&url(variable)).unwrap();
    PgConnection::connect_with(&options).await.unwrap()
}

async fn app() -> PgConnection {
    connect("TEST_APP_DATABASE_URL").await
}

async fn migrator() -> PgConnection {
    connect("TEST_MIGRATION_DATABASE_URL").await
}

async fn execute(connection: &mut PgConnection, sql: String) -> Result<(), sqlx::Error> {
    sqlx::query(AssertSqlSafe(sql))
        .execute(connection)
        .await
        .map(|_| ())
}

async fn flag(connection: &mut PgConnection, sql: &'static str) -> bool {
    sqlx::query_scalar(sql).fetch_one(connection).await.unwrap()
}

/// A table that the migration role has created for one test.
struct Probe {
    name: String,
}

impl Probe {
    async fn create(columns: &str) -> Self {
        let name = format!("frdb01_probe_{}", Uuid::new_v4().simple());
        let sql = format!("CREATE TABLE public.{name} ({columns})");
        execute(&mut migrator().await, sql).await.unwrap();
        Self { name }
    }

    async fn drop(self) {
        let sql = format!("DROP TABLE public.{}", self.name);
        execute(&mut migrator().await, sql).await.unwrap();
    }
}

#[tokio::test]
async fn the_server_is_postgresql_sixteen_or_newer() {
    let version: i32 = sqlx::query_scalar("SELECT current_setting('server_version_num')::int")
        .fetch_one(&mut app().await)
        .await
        .unwrap();
    assert!(version >= 160_000, "{version}");
}

#[tokio::test]
async fn postgis_and_pg_trgm_are_installed() {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT extname::text FROM pg_extension WHERE extname IN ('postgis', 'pg_trgm') ORDER BY 1",
    )
    .fetch_all(&mut migrator().await)
    .await
    .unwrap();
    assert_eq!(names, ["pg_trgm", "postgis"]);
}

#[tokio::test]
async fn neither_role_is_a_superuser() {
    let superuser = "SELECT rolsuper FROM pg_roles WHERE rolname = current_user";
    assert!(!flag(&mut app().await, superuser).await);
    assert!(!flag(&mut migrator().await, superuser).await);
}

#[tokio::test]
async fn only_the_migration_role_can_create_tables() {
    let create = "SELECT has_schema_privilege(current_user, 'public', 'CREATE')";
    assert!(flag(&mut migrator().await, create).await);
    assert!(!flag(&mut app().await, create).await);

    let refused = execute(
        &mut app().await,
        "CREATE TABLE public.frdb01_denied (id bigint)".into(),
    )
    .await
    .unwrap_err();
    assert!(
        refused.to_string().contains("permission denied"),
        "{refused}"
    );
}

#[tokio::test]
async fn the_application_works_with_tables_of_the_migration_role() {
    let probe =
        Probe::create("id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL")
            .await;
    let mut application = app().await;
    let insert = format!("INSERT INTO public.{} (name) VALUES ('probe')", probe.name);
    execute(&mut application, insert).await.unwrap();
    let count: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT count(*) FROM public.{}",
        probe.name
    )))
    .fetch_one(&mut application)
    .await
    .unwrap();
    assert_eq!(count, 1);
    application.close().await.unwrap();
    probe.drop().await;
}

#[tokio::test]
async fn a_point_is_stored_with_srid_4326_and_longitude_first() {
    let probe = Probe::create(
        "id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, geom geometry(Point, 4326)",
    )
    .await;
    let mut application = app().await;
    let (id, x, y, srid): (i64, f64, f64, i32) = sqlx::query_as(AssertSqlSafe(format!(
        "INSERT INTO public.{} (geom) VALUES (ST_SetSRID(ST_Point(37.59, 55.75), 4326)) \
         RETURNING id, ST_X(geom), ST_Y(geom), ST_SRID(geom)",
        probe.name
    )))
    .fetch_one(&mut application)
    .await
    .unwrap();
    assert!(id > 0);
    assert_eq!((x, y, srid), (37.59, 55.75, 4326));
    application.close().await.unwrap();
    probe.drop().await;
}

/// User, password and the rest of a `postgres://user:password@host:port/database` address.
fn credentials(variable: &str) -> (String, String, String) {
    let address = url(variable);
    let (scheme, rest) = address.split_once("://").unwrap();
    let (login, host_and_database) = rest.rsplit_once('@').unwrap();
    let (user, password) = login.split_once(':').unwrap();
    let bare = format!("{scheme}://{host_and_database}");
    (user.into(), password.into(), bare)
}

/// The server connects the way `ops/compose` configures it: the credentials are apart from the
/// address, and the migrations run under their own role.
#[tokio::test]
async fn the_server_migrates_with_one_role_and_works_with_the_other() {
    let (user, password, address) = credentials("TEST_APP_DATABASE_URL");
    let (migration_user, migration_password, _) = credentials("TEST_MIGRATION_DATABASE_URL");
    let mut config = Config::with_database(address);
    config.database_user = Some(user);
    config.database_password = Some(password);
    config.migration_user = Some(migration_user.clone());
    config.migration_password = Some(migration_password);

    let mut migration = PgConnection::connect_with(&config.migration_options().unwrap())
        .await
        .unwrap();
    hotspot_server::MIGRATOR.run(&mut migration).await.unwrap();

    let mut application = PgConnection::connect_with(&config.connect_options().unwrap())
        .await
        .unwrap();
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM app_user")
        .fetch_one(&mut application)
        .await
        .unwrap();
    assert!(accounts >= 0);
    let owner: String =
        sqlx::query_scalar("SELECT tableowner::text FROM pg_tables WHERE tablename = 'app_user'")
            .fetch_one(&mut application)
            .await
            .unwrap();
    assert_eq!(owner, migration_user);
}
