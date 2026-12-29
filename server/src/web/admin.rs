//! The admin panel (FR-ADM-01..03, FR-LOAD-04, FR-REP-05). The access rules admit only
//! administrators to these routes.

use askama::Template;
use axum::Router;
use axum::extract::{Path, State};
use axum::response::{Html, Response};
use axum::routing::{get, post};
use chrono::{TimeDelta, Utc};
use uuid::Uuid;

use super::pages::Choice;
use super::{Chrome, Fields, Visit, WebError, WebResult, moscow_time, redirect, render};
use crate::ports::{PortError, PortResult, UsageSummary};
use crate::state::AppState;
use crate::users::Role;

const USAGE_DAYS: i64 = 30;
const MAX_PARAMETER_LENGTH: usize = 100;
const IMPORTS_SHOWN: usize = 20;
const AUDIT_SHOWN: usize = 50;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(dashboard))
        .route("/users/{id}/role", post(change_role))
        .route("/model-params", post(update_parameter))
}

struct UserRow {
    id: Uuid,
    email: String,
    role: &'static str,
    roles: Vec<Choice>,
}

struct ParameterRow {
    key: String,
    value: String,
    version: i32,
    changed_by: String,
    changed_at: String,
}

struct ImportRow {
    dataset: String,
    status: String,
    accepted: i32,
    rejected: i32,
    author: String,
}

struct AuditRow {
    at: String,
    actor: String,
    action: String,
    target: String,
}

#[derive(Template)]
#[template(path = "admin/index.html")]
struct AdminPage {
    chrome: Chrome,
    message: Option<String>,
    error: Option<String>,
    users: Vec<UserRow>,
    parameters: Vec<ParameterRow>,
    imports: Vec<ImportRow>,
    audit: Vec<AuditRow>,
    usage: UsageSummary,
    usage_days: i64,
}

async fn dashboard(State(state): State<AppState>, visit: Visit) -> WebResult<Html<String>> {
    let ports = &state.ports;
    let users = ports
        .accounts
        .find_all()
        .await?
        .into_iter()
        .map(|user| UserRow {
            id: user.id,
            email: user.email,
            role: user.role.as_str(),
            roles: [Role::Guest, Role::User, Role::Analyst, Role::Admin]
                .map(|role| Choice::new(role.as_str(), role.as_str(), role == user.role))
                .into(),
        })
        .collect();
    let parameters = ports
        .model_params
        .find_all()
        .await?
        .into_iter()
        .map(|parameter| ParameterRow {
            key: parameter.key,
            value: parameter.value,
            version: parameter.version,
            changed_by: parameter.changed_by,
            changed_at: moscow_time(parameter.changed_at),
        })
        .collect();
    let imports = ports
        .imports
        .recent(IMPORTS_SHOWN)
        .await?
        .into_iter()
        .map(|job| ImportRow {
            dataset: job.dataset,
            status: job.status,
            accepted: job.accepted,
            rejected: job.rejected,
            author: job.author,
        })
        .collect();
    let audit = ports
        .audit
        .recent(AUDIT_SHOWN)
        .await?
        .into_iter()
        .map(|entry| AuditRow {
            at: moscow_time(entry.at),
            actor: entry.actor,
            action: entry.action,
            target: entry.target,
        })
        .collect();
    let to = Utc::now();
    let usage = ports
        .usage
        .summary(to - TimeDelta::days(USAGE_DAYS), to)
        .await?;
    let (message, error) = visit.take_flash(&state);
    render(&AdminPage {
        chrome: visit.chrome,
        message,
        error,
        users,
        parameters,
        imports,
        audit,
        usage,
        usage_days: USAGE_DAYS,
    })
}

/// Shows the outcome of a change on the panel; unexpected failures become error pages.
fn report(state: &AppState, visit: &Visit, outcome: PortResult<()>, done: &str) -> WebResult<()> {
    match outcome {
        Ok(()) => visit.flash(state, Ok(done)),
        Err(PortError::Rejected(message) | PortError::NotFound(message)) => {
            visit.flash(state, Err(&message));
        }
        Err(other) => return Err(other.into()),
    }
    Ok(())
}

async fn change_role(
    State(state): State<AppState>,
    visit: Visit,
    Path(id): Path<String>,
    form: Fields,
) -> WebResult<Response> {
    let id: Uuid = id.parse().map_err(|_| WebError::bad_request())?;
    let role = Role::parse(form.required("role")?).ok_or_else(WebError::bad_request)?;
    let actor = visit.user()?.email.clone();
    let accounts = &state.ports.accounts;
    // An administrator cannot remove their own role: it would be easy to lose the panel.
    let own = role != Role::Admin
        && accounts
            .find_all()
            .await?
            .iter()
            .any(|user| user.id == id && user.email == actor);
    let outcome = if own {
        Err(PortError::Rejected(
            "Нельзя снять роль администратора с самого себя".to_owned(),
        ))
    } else {
        accounts.change_role(id, role, &actor).await
    };
    report(&state, &visit, outcome, "Роль изменена")?;
    Ok(redirect("/admin"))
}

async fn update_parameter(
    State(state): State<AppState>,
    visit: Visit,
    form: Fields,
) -> WebResult<Response> {
    let key = form.required("key")?;
    let value = form.required("value")?.trim_matches(|c: char| c <= ' ');
    let outcome = if value.is_empty() || value.encode_utf16().count() > MAX_PARAMETER_LENGTH {
        Err(PortError::Rejected(format!(
            "Значение пустое или длиннее {MAX_PARAMETER_LENGTH} символов"
        )))
    } else {
        let actor = &visit.user()?.email;
        state.ports.model_params.update(key, value, actor).await
    };
    let done = format!("Параметр «{key}» сохранён");
    report(&state, &visit, outcome, &done)?;
    Ok(redirect("/admin"))
}
