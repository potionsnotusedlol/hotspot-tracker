//! The login form, logout and registration (FR-AUTH-01 on the web).

use askama::Template;
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderValue, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};

use super::session::WebUser;
use super::{Chrome, Fields, Visit, WebResult, redirect, render, session_cookie};
use crate::ports::PortError;
use crate::state::AppState;

const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 128;
const MAX_EMAIL: usize = 255;
/// Checked for an unknown address, so that it takes as long as a wrong password.
const UNKNOWN_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHQxMjM0NTY3OA$\
     2ZzYyXq0w0c3JrZJm0e0m0m0m0m0m0m0m0m0m0m0m0k";

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_form).post(login))
        .route("/logout", post(logout))
        .route("/register", get(register_form).post(register))
}

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginPage {
    chrome: Chrome,
    failed: bool,
    signed_out: bool,
    message: Option<String>,
}

#[derive(Template)]
#[template(path = "auth/register.html")]
struct RegisterPage {
    chrome: Chrome,
    email: String,
    error: Option<String>,
}

async fn login_form(
    State(state): State<AppState>,
    visit: Visit,
    RawQuery(query): RawQuery,
) -> WebResult<Html<String>> {
    let fields = Fields::parse(query.unwrap_or_default().as_bytes());
    let (message, _) = visit.take_flash(&state);
    render(&LoginPage {
        failed: fields.get("error").is_some(),
        signed_out: fields.get("logout").is_some(),
        message,
        chrome: visit.chrome,
    })
}

/// A disabled account, an unknown address and a wrong password give the same answer.
async fn login(State(state): State<AppState>, visit: Visit, form: Fields) -> WebResult<Response> {
    let email = form.get("username").unwrap_or_default().trim().to_owned();
    let password = form.get("password").unwrap_or_default().to_owned();
    let credentials = state.ports.accounts.find_credentials(&email).await?;
    let hash = credentials
        .as_ref()
        .map_or(UNKNOWN_HASH, |found| &found.password_hash)
        .to_owned();
    let matches = state
        .passwords
        .matches(password, hash)
        .await
        .map_err(|error| super::WebError::internal(format!("{error:?}")))?;
    let Some(account) = credentials.filter(|found| matches && found.enabled) else {
        return Ok(redirect("/login?error"));
    };

    // A new session, so that a token planted before the login is of no use after it.
    let wanted = match &visit.session {
        Some(token) => {
            let saved = state
                .sessions
                .get(token)
                .and_then(|session| session.saved_path);
            state.sessions.remove(token);
            saved
        }
        None => None,
    };
    let (token, _) = state.sessions.create(Some(WebUser {
        email: account.email,
        role: account.role,
    }));
    Ok(with_cookie(
        redirect(wanted.as_deref().unwrap_or("/")),
        session_cookie(Some(&token), visit.secure),
    ))
}

async fn logout(State(state): State<AppState>, visit: Visit) -> Response {
    if let Some(token) = &visit.session {
        state.sessions.remove(token);
    }
    with_cookie(redirect("/"), session_cookie(None, visit.secure))
}

fn with_cookie(response: Response, cookie: HeaderValue) -> Response {
    ([(header::SET_COOKIE, cookie)], response).into_response()
}

async fn register_form(visit: Visit) -> WebResult<Html<String>> {
    render(&RegisterPage {
        chrome: visit.chrome,
        email: String::new(),
        error: None,
    })
}

async fn register(
    State(state): State<AppState>,
    visit: Visit,
    form: Fields,
) -> WebResult<Response> {
    let email = form.required("email")?.trim().to_owned();
    let password = form.required("password")?;
    let repeat = form.required("passwordRepeat")?;

    let mut error = validate(&email, password, repeat);
    if error.is_none() {
        match state.ports.accounts.register(&email, password).await {
            Ok(_) => {
                visit.flash(
                    &state,
                    Ok("Аккаунт создан. Войдите с этим email и паролем."),
                );
                return Ok(redirect("/login"));
            }
            Err(PortError::Rejected(message)) => error = Some(message),
            Err(other) => return Err(other.into()),
        }
    }
    let page = RegisterPage {
        chrome: visit.chrome,
        email,
        error,
    };
    Ok(render(&page)?.into_response())
}

fn validate(email: &str, password: &str, repeat: &str) -> Option<String> {
    let length = password.encode_utf16().count();
    if !is_email(email) {
        Some("Введите корректный email".to_owned())
    } else if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&length) {
        Some(format!(
            "Пароль должен быть от {MIN_PASSWORD} до {MAX_PASSWORD} символов"
        ))
    } else if password != repeat {
        Some("Пароли не совпадают".to_owned())
    } else {
        None
    }
}

/// One "@", no spaces and a domain with dots between non-empty parts.
fn is_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    email.encode_utf16().count() <= MAX_EMAIL
        && !local.is_empty()
        && !domain.contains('@')
        && !email.contains([' ', '\t', '\n', '\x0B', '\x0C', '\r'])
        && domain.find('.').is_some_and(|dot| dot > 0)
        && !domain.ends_with('.')
        && !domain.contains("..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_need_a_name_and_a_domain_with_a_dot() {
        assert!(is_email("new@example.com"));
        for email in [
            "",
            "plain",
            "no-domain@",
            "@example.com",
            "two@@example.com",
            "a b@example.com",
            "leading-dot@.example.com",
            "trailing-dot@example.",
            "two-dots@example..com",
            "no-tld@example",
        ] {
            assert!(!is_email(email), "{email}");
        }
        assert!(!is_email(&format!("{}@example.com", "a".repeat(250))));
    }

    #[tokio::test]
    async fn the_hash_for_unknown_addresses_is_checked_like_a_real_one() {
        let parsed = argon2::password_hash::phc::PasswordHash::new(UNKNOWN_HASH);
        assert!(parsed.is_ok(), "{parsed:?}");
    }
}
