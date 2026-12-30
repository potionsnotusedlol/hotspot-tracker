//! The admin panel (FR-ADM-01..03, FR-LOAD-04) and the report pages (FR-REP-01..06).

mod browser;
mod common;
mod fakes;

use std::sync::Arc;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use browser::{Browser, Shown};
use chrono::{TimeDelta, TimeZone, Utc};
use fakes::{FakeAccounts, FakeLogs, FakeModelParams, FakeUsage};
use hotspot_server::ports::{AuditEntry, Credentials, ImportJob, ModelParam, Ports, UsageSummary};
use hotspot_server::reports::job::{self, ReportJob};
use hotspot_server::reports::params::ReportParams;
use hotspot_server::reports::{ReportStatus, ReportType};
use hotspot_server::users::Role;
use uuid::Uuid;

const ADMIN: &str = "admin@example.com";
const OWNER: &str = "owner@example.com";
const ADMIN_ID: Uuid = Uuid::from_u128(0x3333);
const OWNER_ID: Uuid = Uuid::from_u128(0x2222);

fn accounts(refusal: Option<&'static str>) -> Arc<FakeAccounts> {
    let account = |id, email: &str, role| Credentials {
        id,
        email: email.to_owned(),
        password_hash: "unused".to_owned(),
        role,
        enabled: true,
    };
    Arc::new(FakeAccounts {
        accounts: vec![
            account(ADMIN_ID, ADMIN, Role::Admin),
            account(OWNER_ID, OWNER, Role::User),
        ],
        refusal,
        ..FakeAccounts::default()
    })
}

struct Panel {
    browser: Browser,
    accounts: Arc<FakeAccounts>,
    parameters: Arc<FakeModelParams>,
    logs: Arc<FakeLogs>,
    usage: Arc<FakeUsage>,
}

/// The panel opened by the administrator. A refusal makes every change fail with that text.
async fn panel(refusal: Option<&'static str>) -> Panel {
    let at = Utc.with_ymd_and_hms(2026, 11, 20, 10, 0, 0).unwrap();
    let accounts = accounts(refusal);
    let parameters = Arc::new(FakeModelParams {
        parameters: vec![ModelParam {
            key: "household_size".to_owned(),
            value: "2.4".to_owned(),
            version: 3,
            changed_by: ADMIN.to_owned(),
            changed_at: at,
        }],
        refusal,
        ..FakeModelParams::default()
    });
    let logs = Arc::new(FakeLogs {
        imports: vec![ImportJob {
            id: 7,
            dataset: "wifi-2026-11.csv".to_owned(),
            status: "DONE".to_owned(),
            accepted: 120,
            rejected: 3,
            author: ADMIN.to_owned(),
            started_at: at,
        }],
        audit: vec![AuditEntry {
            at,
            actor: ADMIN.to_owned(),
            action: "LOGIN".to_owned(),
            target: "-".to_owned(),
        }],
        ..FakeLogs::default()
    });
    let usage = Arc::new(FakeUsage {
        summary: UsageSummary {
            web_requests: 4321,
            ..UsageSummary::default()
        },
        ..FakeUsage::default()
    });
    let mut browser = Browser::with_ports(Ports {
        accounts: accounts.clone(),
        model_params: parameters.clone(),
        imports: logs.clone(),
        audit: logs.clone(),
        usage: usage.clone(),
        ..Ports::demo()
    })
    .await;
    browser.sign_in(ADMIN, Role::Admin);
    Panel {
        browser,
        accounts,
        parameters,
        logs,
        usage,
    }
}

/// Submits a form of the panel and returns the panel it redirects to.
async fn submit(panel: &mut Panel, path: &str, fields: &[(&str, &str)]) -> Shown {
    let shown = panel.browser.post(path, fields).await;
    assert_eq!(shown.location(), "/admin");
    panel.browser.get("/admin").await
}

#[tokio::test]
async fn the_panel_shows_users_parameters_logs_and_thirty_days_of_usage() {
    let mut panel = panel(None).await;
    let shown = panel.browser.get("/admin").await;

    shown.assert_shows(&[
        &format!("<td>{OWNER}</td>"),
        "household_size",
        "20.11.2026 13:00",
        "wifi-2026-11.csv",
        "<td>LOGIN</td>",
        "<dd>4321</dd>",
        "<span>30</span> дней",
    ]);
    assert_eq!(*panel.usage.periods.lock().unwrap(), [TimeDelta::days(30)]);
    let mut limits = panel.logs.limits.lock().unwrap().clone();
    limits.sort_unstable();
    assert_eq!(limits, [("audit", 50), ("imports", 20)]);
}

#[tokio::test]
async fn a_role_is_changed_in_the_name_of_the_administrator() {
    let mut panel = panel(None).await;
    let shown = submit(
        &mut panel,
        &format!("/admin/users/{OWNER_ID}/role"),
        &[("role", "ANALYST")],
    )
    .await;

    shown.assert_shows(&["Роль изменена"]);
    assert!(!shown.body.contains("alert-error"));
    assert_eq!(
        *panel.accounts.role_changes.lock().unwrap(),
        [(OWNER_ID, Role::Analyst, ADMIN.to_owned())]
    );
    // The message is shown once.
    assert!(
        !panel
            .browser
            .get("/admin")
            .await
            .body
            .contains("Роль изменена")
    );
}

#[tokio::test]
async fn an_administrator_cannot_remove_their_own_role() {
    let mut panel = panel(None).await;
    submit(
        &mut panel,
        &format!("/admin/users/{ADMIN_ID}/role"),
        &[("role", "USER")],
    )
    .await
    .assert_shows(&["Нельзя снять роль администратора с самого себя"]);
    assert!(panel.accounts.role_changes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn unknown_roles_and_ids_are_a_bad_request() {
    let mut panel = panel(None).await;
    for (id, role) in [(OWNER_ID.to_string(), "ROOT"), ("2".to_owned(), "USER")] {
        let shown = panel
            .browser
            .post(&format!("/admin/users/{id}/role"), &[("role", role)])
            .await;
        assert_eq!(shown.status, StatusCode::BAD_REQUEST, "{id} {role}");
    }
    assert!(panel.accounts.role_changes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_parameter_value_is_trimmed_and_limited() {
    let mut panel = panel(None).await;
    let longest = "x".repeat(100);
    for value in ["  2.4  ", &longest] {
        submit(
            &mut panel,
            "/admin/model-params",
            &[("key", "household_size"), ("value", value)],
        )
        .await
        .assert_shows(&["Параметр «household_size» сохранён"]);
    }
    for value in ["", "   ", &"x".repeat(101)] {
        submit(
            &mut panel,
            "/admin/model-params",
            &[("key", "k"), ("value", value)],
        )
        .await
        .assert_shows(&["Значение пустое или длиннее 100 символов"]);
    }
    let saved = |value: &str| {
        (
            "household_size".to_owned(),
            value.to_owned(),
            ADMIN.to_owned(),
        )
    };
    assert_eq!(
        *panel.parameters.updates.lock().unwrap(),
        [saved("2.4"), saved(&longest)]
    );
}

#[tokio::test]
async fn refusals_of_the_ports_are_shown_to_the_administrator() {
    let mut panel = panel(Some("not available")).await;
    submit(
        &mut panel,
        &format!("/admin/users/{OWNER_ID}/role"),
        &[("role", "ADMIN")],
    )
    .await
    .assert_shows(&["alert-error", "not available"]);
    submit(
        &mut panel,
        "/admin/model-params",
        &[("key", "k"), ("value", "v")],
    )
    .await
    .assert_shows(&["alert-error", "not available"]);
}

/// The report pages of an application whose accounts also exist in the database, as the jobs
/// refer to them.
async fn reports_site() -> Browser {
    let browser = Browser::with_ports(Ports {
        accounts: accounts(None),
        ..Ports::demo()
    })
    .await;
    for (id, email) in [(ADMIN_ID, ADMIN), (OWNER_ID, OWNER)] {
        sqlx::query(
            "INSERT INTO app_user (id, email, email_normalized, password_hash, role, email_verified) \
             VALUES ($1, $2, $2, 'unused', 'USER', true)",
        )
        .bind(id)
        .bind(email)
        .execute(&browser.app.pool)
        .await
        .unwrap();
    }
    browser
}

/// Saves a job of the owner in the given state without queueing it.
async fn saved(browser: &Browser, status: ReportStatus, file: &str) -> ReportJob {
    let pool = &browser.app.pool;
    let mut report = ReportJob::new(ReportType::Moscow, String::new(), OWNER_ID);
    job::insert(pool, &report).await.unwrap();
    match status {
        ReportStatus::Done => report.mark_done(file.to_owned(), Utc::now()),
        ReportStatus::Failed => report.mark_failed("Точка не найдена", Utc::now()),
        other => report.status = other,
    }
    job::update(pool, &report).await.unwrap();
    report
}

async fn requested(browser: &Browser) -> Vec<(String, String, Uuid)> {
    sqlx::query_as("SELECT report_type, parameters, user_id FROM report_job ORDER BY created_at")
        .fetch_all(&browser.app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn only_an_administrator_is_offered_the_usage_report() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    let user = browser.get("/reports").await;
    user.assert_shows(&[
        "value=\"ACCESS_POINT\"",
        "value=\"DISTRICT\"",
        "value=\"MOSCOW\"",
        "Отчётов пока нет",
    ]);
    assert!(!user.body.contains("value=\"USAGE\"") && !user.body.contains("name=\"days\""));

    browser.sign_in(ADMIN, Role::Admin);
    browser
        .get("/reports")
        .await
        .assert_shows(&["value=\"USAGE\"", "name=\"days\""]);
}

#[tokio::test]
async fn a_plain_form_queues_the_report_and_redirects() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    let shown = browser
        .post(
            "/reports",
            &[
                ("type", "DISTRICT"),
                ("accessPointId", ""),
                ("admArea", "Area A"),
                ("district", "District A"),
            ],
        )
        .await;

    assert_eq!(shown.location(), "/reports");
    browser.get("/reports").await.assert_shows(&[
        "Отчёт поставлен в очередь. Статус обновится сам.",
        "Точки округа или района",
    ]);
    let params = ReportParams {
        adm_area: Some("Area A".to_owned()),
        district: Some("District A".to_owned()),
        ..ReportParams::default()
    };
    assert_eq!(
        requested(&browser).await,
        [("DISTRICT".to_owned(), params.to_query(), OWNER_ID)]
    );

    browser.sign_in(ADMIN, Role::Admin);
    let usage = browser
        .post("/reports", &[("type", "USAGE"), ("days", "7")])
        .await;
    assert_eq!(usage.location(), "/reports");
    assert_eq!(requested(&browser).await[1].1, "days=7");
}

async fn htmx_post(browser: &mut Browser, fields: &[(&str, &str)]) -> Shown {
    let csrf = browser.csrf();
    browser
        .post_as_is(
            "/reports",
            &[("x-csrf-token", &csrf), ("hx-request", "true")],
            fields,
        )
        .await
}

#[tokio::test]
async fn an_htmx_form_gets_the_list_with_the_error_if_any() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);

    let queued = htmx_post(&mut browser, &[("type", "MOSCOW")]).await;
    queued.assert_shows(&["id=\"report-list\"", "Сводный отчёт по Москве"]);
    assert!(!queued.body.contains("<html") && !queued.body.contains("alert-error"));

    htmx_post(&mut browser, &[("type", "USAGE")])
        .await
        .assert_shows(&["Этот отчёт доступен только администратору"]);
    htmx_post(&mut browser, &[("type", "DISTRICT")])
        .await
        .assert_shows(&["Выберите округ"]);
}

#[tokio::test]
async fn a_refused_plain_form_shows_the_reason_after_the_redirect() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    let shown = browser.post("/reports", &[("type", "ACCESS_POINT")]).await;
    assert_eq!(shown.location(), "/reports");
    let page = browser.get("/reports").await;
    page.assert_shows(&["Укажите идентификатор точки"]);
    assert_eq!(page.body.matches("alert-error").count(), 1);
    assert!(requested(&browser).await.is_empty());
}

#[tokio::test]
async fn unknown_types_and_numbers_are_a_bad_request() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    for fields in [
        vec![("type", "EVERYTHING")],
        vec![],
        vec![("type", "ACCESS_POINT"), ("accessPointId", "five")],
    ] {
        let shown = browser.post("/reports", &fields).await;
        assert_eq!(shown.status, StatusCode::BAD_REQUEST, "{fields:?}");
    }
}

#[tokio::test]
async fn the_list_polls_only_while_a_report_is_being_made() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    saved(&browser, ReportStatus::Done, "/nowhere.xlsx").await;
    saved(&browser, ReportStatus::Failed, "").await;

    let finished = browser.htmx_get("/reports/list").await;
    finished.assert_shows(&["Готов", "Ошибка", "Точка не найдена", "Скачать Excel"]);
    assert!(!finished.body.contains("hx-trigger") && !finished.body.contains("<html"));

    saved(&browser, ReportStatus::Running, "").await;
    browser.htmx_get("/reports/list").await.assert_shows(&[
        "hx-get=\"/reports/list\" hx-trigger=\"every 5s\" hx-swap=\"outerHTML\"",
        "Готовится",
    ]);

    // Another user sees none of these.
    browser.sign_in(ADMIN, Role::Admin);
    browser
        .htmx_get("/reports/list")
        .await
        .assert_shows(&["Отчётов пока нет"]);
}

#[tokio::test]
async fn a_queued_report_becomes_a_download() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    browser.post("/reports", &[("type", "MOSCOW")]).await;

    let mut list = browser.htmx_get("/reports/list").await;
    for _ in 0..200 {
        if !list.body.contains("hx-trigger") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        list = browser.htmx_get("/reports/list").await;
    }
    list.assert_shows(&["Скачать Excel"]);
    let start = list.body.find("href=\"/reports/").unwrap() + "href=\"".len();
    let address = list.body[start..].split('"').next().unwrap().to_owned();
    let id = address.split('/').nth(2).unwrap().to_owned();

    let file = browser.get(&address).await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(
        file.header("content-type"),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert_eq!(
        file.header("content-disposition"),
        format!("attachment; filename=\"wifi-report-{id}.xlsx\"")
    );
    assert!(file.bytes.starts_with(b"PK"));

    browser.sign_in(ADMIN, Role::Admin);
    assert_eq!(browser.get(&address).await.status, StatusCode::OK);
}

#[tokio::test]
async fn missing_foreign_and_unfinished_reports_are_not_found() {
    let mut browser = reports_site().await;
    browser.sign_in(OWNER, Role::User);
    let pending = saved(&browser, ReportStatus::Pending, "").await;
    let lost = saved(&browser, ReportStatus::Done, "/nowhere.xlsx").await;
    for id in [Uuid::new_v4(), pending.id, lost.id] {
        let shown = browser.get(&format!("/reports/{id}/file")).await;
        assert_eq!(shown.status, StatusCode::NOT_FOUND, "{id}");
    }
    let malformed = browser
        .send(Method::GET, "/reports/..%2Fsecret/file", &[], String::new())
        .await;
    assert_eq!(malformed.status, StatusCode::BAD_REQUEST);
}
