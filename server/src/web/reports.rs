//! The report page, its status polling and downloads (FR-REP-01..06).

use askama::Template;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use super::pages::Choice;
use super::{Chrome, Fields, Visit, WebError, WebResult, moscow_time, redirect, render};
use crate::reports::job::ReportJob;
use crate::reports::params::ReportParams;
use crate::reports::service::ReportError;
use crate::reports::{ReportStatus, ReportType};
use crate::state::AppState;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(page).post(create))
        .route("/list", get(list))
        .route("/{id}/file", get(download))
}

struct ReportRow {
    id: Uuid,
    kind: &'static str,
    created: String,
    status: &'static str,
    ready: bool,
    failure: Option<String>,
}

impl From<ReportJob> for ReportRow {
    fn from(job: ReportJob) -> Self {
        Self {
            id: job.id,
            kind: job.report_type.label(),
            created: moscow_time(job.created_at),
            status: job.status.label(),
            ready: job.status == ReportStatus::Done,
            failure: job
                .error_message
                .filter(|_| job.status == ReportStatus::Failed),
        }
    }
}

/// The table of the newest reports; it asks for itself again while one is not finished.
struct Reports {
    rows: Vec<ReportRow>,
    active: bool,
    error: Option<String>,
}

#[derive(Template)]
#[template(path = "reports/index.html")]
struct ReportsPage {
    chrome: Chrome,
    message: Option<String>,
    error: Option<String>,
    types: Vec<Choice>,
    list: Reports,
}

#[derive(Template)]
#[template(path = "reports/list.html")]
struct ListFragment {
    list: Reports,
}

/// The account of the signed-in email.
async fn owner(state: &AppState, visit: &Visit) -> WebResult<Uuid> {
    state
        .ports
        .accounts
        .find_credentials(&visit.user()?.email)
        .await?
        .map(|account| account.id)
        .ok_or(WebError::Status(StatusCode::FORBIDDEN))
}

async fn reports(state: &AppState, owner: Uuid, error: Option<String>) -> WebResult<Reports> {
    let jobs = state.reports.list_for(owner).await?;
    Ok(Reports {
        active: jobs
            .iter()
            .any(|job| matches!(job.status, ReportStatus::Pending | ReportStatus::Running)),
        rows: jobs.into_iter().map(ReportRow::from).collect(),
        error,
    })
}

async fn page(State(state): State<AppState>, visit: Visit) -> WebResult<Html<String>> {
    let admin = visit.chrome.is_admin();
    let types = ReportType::ALL
        .into_iter()
        .filter(|kind| admin || !kind.admin_only())
        .map(|kind| Choice::new(kind.name(), kind.label(), false))
        .collect();
    let owner = owner(&state, &visit).await?;
    let list = reports(&state, owner, None).await?;
    let (message, error) = visit.take_flash(&state);
    render(&ReportsPage {
        chrome: visit.chrome,
        message,
        error,
        types,
        list,
    })
}

/// A form sent by htmx gets the list back, a plain form is redirected to the page.
async fn create(
    State(state): State<AppState>,
    visit: Visit,
    headers: HeaderMap,
    form: Fields,
) -> WebResult<Response> {
    let kind = ReportType::parse(form.required("type")?).ok_or_else(WebError::bad_request)?;
    let params = ReportParams {
        access_point_id: form.parsed("accessPointId", |value| value.parse().ok())?,
        adm_area: form.get("admArea").map(str::to_owned),
        district: form.get("district").map(str::to_owned),
        days: form.parsed("days", |value| value.parse().ok())?,
    };
    let owner = owner(&state, &visit).await?;
    let requested = state
        .reports
        .request(kind, &params, owner, visit.chrome.is_admin())
        .await;
    let refusal = match requested {
        Ok(_) => None,
        Err(error @ (ReportError::Invalid(_) | ReportError::Denied(_))) => Some(error.to_string()),
        Err(other) => return Err(other.into()),
    };
    if !headers.contains_key("hx-request") {
        visit.flash(
            &state,
            match &refusal {
                Some(error) => Err(error),
                None => Ok("Отчёт поставлен в очередь. Статус обновится сам."),
            },
        );
        return Ok(redirect("/reports"));
    }
    let list = reports(&state, owner, refusal).await?;
    Ok(render(&ListFragment { list })?.into_response())
}

async fn list(State(state): State<AppState>, visit: Visit) -> WebResult<Html<String>> {
    let owner = owner(&state, &visit).await?;
    let list = reports(&state, owner, None).await?;
    render(&ListFragment { list })
}

/// A missing, foreign or unfinished report is not found.
async fn download(
    State(state): State<AppState>,
    visit: Visit,
    Path(id): Path<String>,
) -> WebResult<Response> {
    let id: Uuid = id.parse().map_err(|_| WebError::bad_request())?;
    let owner = owner(&state, &visit).await?;
    let path = state
        .reports
        .ready_file(id, owner, visit.chrome.is_admin())
        .await?;
    let file = tokio::fs::File::open(&path).await.map_err(|error| {
        tracing::warn!(path = %path.display(), %error, "report file cannot be opened");
        WebError::not_found()
    })?;
    let headers = [
        (header::CONTENT_TYPE, XLSX.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"wifi-report-{id}.xlsx\""),
        ),
    ];
    Ok((headers, Body::from_stream(ReaderStream::new(file))).into_response())
}
