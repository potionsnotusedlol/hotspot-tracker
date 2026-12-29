//! Browser pages (FR-WEB-01..07): sessions, CSRF protection, access rules and error pages.

mod account;
mod admin;
mod assets;
mod pages;
mod reports;
pub mod session;

use std::collections::HashMap;

use askama::Template;
use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{FromRequest, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use chrono::{DateTime, FixedOffset, Utc};

use self::session::{Session, WebUser};
use crate::error::{ApiError, ErrorCode};
use crate::ports::PortError;
use crate::reports::service::ReportError;
use crate::state::AppState;
use crate::users::Role;

const SESSION_COOKIE: &str = "session";
const CSRF_HEADER: &str = "x-csrf-token";
const CSRF_FIELD: &str = "_csrf";
/// The largest accepted form.
const MAX_FORM_BYTES: usize = 64 * 1024;
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
     img-src 'self' data: https://*.tile.openstreetmap.org; connect-src 'self'; font-src 'self'; \
     object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

/// All web routes. Unknown paths outside the API end up here as well.
pub fn router(state: &AppState) -> Router<AppState> {
    Router::new()
        .merge(pages::router())
        .merge(account::router())
        .merge(assets::router())
        .nest("/admin", admin::router())
        .nest("/reports", reports::router())
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard))
}

/// What every page shows besides its own content.
#[derive(Clone, Debug)]
pub(crate) struct Chrome {
    pub user: Option<WebUser>,
    pub csrf: Option<String>,
    /// Some of the data on the site is made up.
    pub placeholders: bool,
    pub path: String,
}

impl Chrome {
    pub fn signed_in(&self) -> bool {
        self.user.is_some()
    }

    pub fn is_admin(&self) -> bool {
        self.user
            .as_ref()
            .is_some_and(|user| user.role == Role::Admin)
    }

    pub fn email(&self) -> &str {
        self.user.as_ref().map_or("", |user| &user.email)
    }

    pub fn csrf_value(&self) -> &str {
        self.csrf.as_deref().unwrap_or_default()
    }

    pub fn at(&self, path: &str) -> bool {
        self.path == path
    }

    pub fn under(&self, prefix: &str) -> bool {
        self.path.starts_with(prefix)
    }
}

/// The request as the access rules saw it.
#[derive(Clone)]
pub(crate) struct Visit {
    pub chrome: Chrome,
    /// The token of the session cookie when the session exists.
    pub session: Option<String>,
    pub secure: bool,
}

impl Visit {
    /// The signed-in user of a page that the access rules allow only to users.
    pub fn user(&self) -> Result<&WebUser, WebError> {
        self.chrome
            .user
            .as_ref()
            .ok_or(WebError::Status(StatusCode::FORBIDDEN))
    }

    /// Returns and forgets the message and error left by the previous request.
    pub fn take_flash(&self, state: &AppState) -> (Option<String>, Option<String>) {
        match &self.session {
            Some(token) => state.sessions.take_flash(token),
            None => (None, None),
        }
    }

    /// Leaves a message or an error for the next page.
    pub fn flash(&self, state: &AppState, outcome: Result<&str, &str>) {
        if let Some(token) = &self.session {
            state.sessions.update(token, |session| match outcome {
                Ok(message) => session.message = Some(message.to_owned()),
                Err(error) => session.error = Some(error.to_owned()),
            });
        }
    }
}

impl FromRequestParts<AppState> for Visit {
    type Rejection = WebError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or(WebError::Status(StatusCode::INTERNAL_SERVER_ERROR))
    }
}

/// A page that cannot be shown. The error page itself is rendered by [`guard`].
#[derive(Debug)]
pub(crate) enum WebError {
    Status(StatusCode),
    Internal(String),
}

impl WebError {
    pub fn internal(error: impl std::fmt::Display) -> Self {
        Self::Internal(error.to_string())
    }

    pub fn bad_request() -> Self {
        Self::Status(StatusCode::BAD_REQUEST)
    }

    pub fn not_found() -> Self {
        Self::Status(StatusCode::NOT_FOUND)
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        match self {
            Self::Status(status) => status.into_response(),
            Self::Internal(error) => {
                tracing::error!(%error, "page failed");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }
}

impl From<PortError> for WebError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::NotFound(_) => Self::not_found(),
            PortError::Rejected(message) => Self::Internal(message),
            PortError::Failed(error) => Self::Internal(format!("{error:#}")),
        }
    }
}

impl From<sqlx::Error> for WebError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl From<ReportError> for WebError {
    fn from(error: ReportError) -> Self {
        match error {
            ReportError::Denied(_) => Self::Status(StatusCode::FORBIDDEN),
            ReportError::Invalid(_) => Self::bad_request(),
            ReportError::NotFound(_) => Self::not_found(),
            ReportError::Database(error) => error.into(),
        }
    }
}

pub(crate) type WebResult<T> = Result<T, WebError>;

/// Renders a page or a fragment.
pub(crate) fn render(template: &impl Template) -> WebResult<Html<String>> {
    template.render().map(Html).map_err(WebError::internal)
}

/// Date and time as the pages show them. Moscow has had no summer time since 2014.
pub(crate) fn moscow_time(at: DateTime<Utc>) -> String {
    let moscow = FixedOffset::east_opt(3 * 3600).expect("three hours are a valid offset");
    at.with_timezone(&moscow)
        .format("%d.%m.%Y %H:%M")
        .to_string()
}

/// A temporary redirect after a form or to the login page.
pub(crate) fn redirect(to: &str) -> Response {
    match HeaderValue::from_str(to) {
        Ok(location) => (StatusCode::FOUND, [(header::LOCATION, location)]).into_response(),
        Err(error) => WebError::internal(error).into_response(),
    }
}

/// Query or form parameters; the first value of a repeated name counts.
pub(crate) struct Fields(HashMap<String, String>);

impl Fields {
    pub fn parse(encoded: &[u8]) -> Self {
        let mut fields = HashMap::new();
        for (name, value) in form_urlencoded::parse(encoded) {
            fields
                .entry(name.into_owned())
                .or_insert_with(|| value.into_owned());
        }
        Self(fields)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// The value unless it is absent or only spaces.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|value| !value.trim().is_empty())
    }

    /// A parameter the request cannot do without.
    pub fn required(&self, name: &str) -> WebResult<&str> {
        self.get(name).ok_or_else(WebError::bad_request)
    }

    /// An optional number or enumeration; blank means absent and anything unreadable is refused.
    pub fn parsed<T>(
        &self,
        name: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> WebResult<Option<T>> {
        match self.get(name).map(str::trim) {
            None | Some("") => Ok(None),
            Some(value) => parse(value).map(Some).ok_or_else(WebError::bad_request),
        }
    }
}

impl<S: Send + Sync> FromRequest<S> for Fields {
    type Rejection = WebError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let body = if is_form(request.headers()) {
            Bytes::from_request(request, state)
                .await
                .map_err(|_| WebError::bad_request())?
        } else {
            Bytes::new()
        };
        Ok(Self::parse(&body))
    }
}

fn is_form(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/x-www-form-urlencoded"))
}

/// Who may open a path.
#[derive(Debug, PartialEq, Eq)]
enum Access {
    Everyone,
    SignedIn,
    Admin,
}

/// Anything not listed as public needs a login.
fn access(path: &str) -> Access {
    let public = matches!(
        path,
        "/" | "/catalog"
            | "/catalog/rows"
            | "/catalog/districts"
            | "/access-points"
            | "/map"
            | "/map/points"
            | "/stats"
            | "/login"
            | "/register"
            | "/logout"
            | "/error"
    ) || ["/access-points/", "/stats/", "/css/", "/js/", "/webjars/"]
        .iter()
        .any(|prefix| path.starts_with(prefix));
    if public {
        Access::Everyone
    } else if path == "/admin" || path.starts_with("/admin/") {
        Access::Admin
    } else {
        Access::SignedIn
    }
}

/// The API and the health check have their own authentication and error format.
fn is_web(path: &str) -> bool {
    !(path == "/api" || path.starts_with("/api/") || path.starts_with("/actuator"))
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// The `Set-Cookie` value that stores the token, or removes the cookie when there is none.
pub(crate) fn session_cookie(token: Option<&str>, secure: bool) -> HeaderValue {
    let mut cookie = match token {
        Some(token) => format!("{SESSION_COOKIE}={token}"),
        None => format!("{SESSION_COOKIE}=; Max-Age=0"),
    };
    cookie.push_str("; Path=/; HttpOnly; SameSite=Lax");
    if secure {
        cookie.push_str("; Secure");
    }
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn is_secure(request: &Request) -> bool {
    request.uri().scheme_str() == Some("https")
        || request
            .headers()
            .get("x-forwarded-proto")
            .is_some_and(|value| value == "https")
}

/// Compares without stopping at the first difference.
fn same(expected: &str, actual: &str) -> bool {
    expected.len() == actual.len()
        && expected
            .bytes()
            .zip(actual.bytes())
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}

/// Checks the CSRF token of a request that changes something and gives the request back.
async fn check_csrf(request: Request, session: Option<&Session>) -> Result<Request, StatusCode> {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS | Method::TRACE
    );
    if safe {
        return Ok(request);
    }
    let expected = &session.ok_or(StatusCode::FORBIDDEN)?.csrf;
    if let Some(token) = request.headers().get(CSRF_HEADER) {
        let matches = token.to_str().is_ok_and(|token| same(expected, token));
        return matches.then_some(request).ok_or(StatusCode::FORBIDDEN);
    }
    if !is_form(request.headers()) {
        return Err(StatusCode::FORBIDDEN);
    }
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, MAX_FORM_BYTES)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    if !Fields::parse(&body)
        .get(CSRF_FIELD)
        .is_some_and(|token| same(expected, token))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Request::from_parts(parts, Body::from(body)))
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage {
    chrome: Chrome,
    status: u16,
}

fn error_page(chrome: Chrome, status: StatusCode) -> Response {
    let page = ErrorPage {
        chrome,
        status: status.as_u16(),
    };
    match page.render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(error) => {
            tracing::error!(%error, "error page failed");
            status.into_response()
        }
    }
}

/// Applies the session, CSRF and access rules to web requests, renders error pages and adds the
/// security headers of the pages.
async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if !is_web(&path) {
        return next.run(request).await;
    }
    let secure = is_secure(&request);
    let mut token = cookie(request.headers(), SESSION_COOKIE).map(str::to_owned);
    let mut session = token.as_deref().and_then(|token| state.sessions.get(token));
    if session.is_none() {
        token = None;
    }

    // The forms of these pages need a CSRF token, and a guest sent to log in has a page to
    // return to.
    let required = access(&path);
    let is_page = request.method() == Method::GET && !request.headers().contains_key("hx-request");
    let guest = session
        .as_ref()
        .is_none_or(|session| session.user.is_none());
    let sent_to_login = guest && required != Access::Everyone;
    let starts_session = request.method() == Method::GET
        && (matches!(path.as_str(), "/login" | "/register") || (sent_to_login && is_page));
    let mut new_cookie = None;
    if session.is_none() && starts_session {
        let (created, started) = state.sessions.create(None);
        new_cookie = Some(session_cookie(Some(&created), secure));
        token = Some(created);
        session = Some(started);
    }

    let chrome = Chrome {
        user: session.as_ref().and_then(|session| session.user.clone()),
        csrf: session.as_ref().map(|session| session.csrf.clone()),
        placeholders: state.ports.demo,
        path: path.clone(),
    };

    let mut response = match check_csrf(request, session.as_ref()).await {
        Err(status) => status.into_response(),
        Ok(request) if sent_to_login => {
            if let Some(token) = token.as_deref().filter(|_| is_page) {
                let wanted = request
                    .uri()
                    .path_and_query()
                    .map_or_else(|| path.clone(), |wanted| wanted.as_str().to_owned());
                state
                    .sessions
                    .update(token, |session| session.saved_path = Some(wanted));
            }
            redirect("/login")
        }
        Ok(_) if required == Access::Admin && !chrome.is_admin() => {
            StatusCode::FORBIDDEN.into_response()
        }
        Ok(mut request) => {
            request.extensions_mut().insert(Visit {
                chrome: chrome.clone(),
                session: token,
                secure,
            });
            next.run(request).await
        }
    };

    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        response = error_page(chrome, status);
    }
    let headers = response.headers_mut();
    if let Some(cookie) = new_cookie {
        headers.append(header::SET_COOKIE, cookie);
    }
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    if secure {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000 ; includeSubDomains"),
        );
    }
    response
}

/// Adds the headers that every response of the server carries, the API included.
pub(crate) async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let defaults: [(HeaderName, &str); 6] = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::X_XSS_PROTECTION, "0"),
        (
            header::CACHE_CONTROL,
            "no-cache, no-store, max-age=0, must-revalidate",
        ),
        (header::PRAGMA, "no-cache"),
        (header::EXPIRES, "0"),
    ];
    for (name, value) in defaults {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

async fn not_found(request: Request) -> Response {
    if is_web(request.uri().path()) {
        WebError::not_found().into_response()
    } else {
        ApiError::new(404, ErrorCode::NotFound, "Resource not found.").into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_paths_are_public() {
        for path in [
            "/",
            "/catalog",
            "/catalog/rows",
            "/access-points/5",
            "/map/points",
            "/stats",
            "/login",
            "/css/main.css",
            "/webjars/leaflet/1.9.4/leaflet.js",
        ] {
            assert_eq!(access(path), Access::Everyone, "{path}");
        }
        for path in [
            "/reports",
            "/reports/list",
            "/profile",
            "/chat/widget",
            "/x",
        ] {
            assert_eq!(access(path), Access::SignedIn, "{path}");
        }
        for path in ["/admin", "/admin/model-params"] {
            assert_eq!(access(path), Access::Admin, "{path}");
        }
        assert_eq!(access("/administrator"), Access::SignedIn);
    }

    #[test]
    fn a_session_cookie_is_found_among_others() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, HeaderValue::from_static("a=1; session=abc"));
        assert_eq!(cookie(&headers, SESSION_COOKIE), Some("abc"));
        assert_eq!(cookie(&headers, "missing"), None);
    }

    #[test]
    fn tokens_are_compared_whole() {
        assert!(same("secret", "secret"));
        assert!(!same("secret", "secreT"));
        assert!(!same("secret", "secret2"));
        assert!(!same("secret", ""));
    }
}
