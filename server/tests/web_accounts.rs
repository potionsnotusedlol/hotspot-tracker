//! Access rules, sessions, CSRF, security headers, login, registration, profile and chat
//! (FR-AUTH-01, FR-AUTH-04, FR-WEB-05, FR-WEB-07).

mod browser;
mod common;
mod fakes;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use browser::{Browser, Shown};
use common::PASSWORD;
use fakes::{FakeAccounts, FakeChat};
use hotspot_server::auth::password::PasswordHasher;
use hotspot_server::ports::{Credentials, Ports};
use hotspot_server::users::Role;
use uuid::Uuid;

const USER: &str = "user@example.com";

async fn account(email: &str, role: Role, enabled: bool) -> Credentials {
    Credentials {
        id: Uuid::new_v4(),
        email: email.to_owned(),
        password_hash: PasswordHasher::new()
            .hash(PASSWORD.to_owned())
            .await
            .unwrap(),
        role,
        enabled,
    }
}

async fn site(accounts: FakeAccounts) -> (Browser, Arc<FakeAccounts>, Arc<FakeChat>) {
    let accounts = Arc::new(accounts);
    let chat = Arc::new(FakeChat {
        answer: "<b onclick=x()>answer</b>",
        ..FakeChat::default()
    });
    let browser = Browser::with_ports(Ports {
        accounts: accounts.clone(),
        chat: chat.clone(),
        ..Ports::demo()
    })
    .await;
    (browser, accounts, chat)
}

async fn with_user() -> Browser {
    let accounts = FakeAccounts {
        accounts: vec![account(USER, Role::User, true).await],
        ..FakeAccounts::default()
    };
    site(accounts).await.0
}

/// Opens the login form and submits it.
async fn log_in(browser: &mut Browser, email: &str, password: &str) -> Shown {
    browser.get("/login").await;
    browser
        .post("/login", &[("username", email), ("password", password)])
        .await
}

#[tokio::test]
async fn personal_pages_send_guests_to_the_login_form() {
    let mut browser = Browser::open().await;
    let report = format!("/reports/{}/file", Uuid::new_v4());
    for path in ["/reports", "/reports/list", "/profile", "/admin", &report] {
        assert_eq!(browser.get(path).await.location(), "/login", "{path}");
    }
    browser.get("/login").await;
    let chat = browser.post("/chat/widget", &[("message", "hello")]).await;
    assert_eq!(chat.location(), "/login");
}

#[tokio::test]
async fn the_admin_panel_is_only_for_administrators() {
    let mut browser = Browser::open().await;
    for role in [Role::Guest, Role::User, Role::Analyst] {
        browser.sign_in(USER, role);
        assert_eq!(browser.get("/admin").await.status, StatusCode::FORBIDDEN);
        let change = browser
            .post(
                &format!("/admin/users/{}/role", Uuid::new_v4()),
                &[("role", "ADMIN")],
            )
            .await;
        assert_eq!(change.status, StatusCode::FORBIDDEN);
        let update = browser
            .post("/admin/model-params", &[("key", "k"), ("value", "v")])
            .await;
        assert_eq!(update.status, StatusCode::FORBIDDEN);
    }
    browser.sign_in("admin@example.com", Role::Admin);
    browser.get("/admin").await.assert_shows(&["Админ-панель"]);
}

#[tokio::test]
async fn forms_need_the_csrf_token_of_the_session() {
    let mut browser = Browser::open().await;
    let registration = [
        ("email", "new@example.com"),
        ("password", "password-123"),
        ("passwordRepeat", "password-123"),
    ];
    // Without any session.
    let refused = browser.post_as_is("/register", &[], &registration).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    browser.sign_in(USER, Role::User);
    for (path, fields) in [
        ("/chat/widget", vec![("message", "hello")]),
        ("/reports", vec![("type", "MOSCOW")]),
        ("/logout", vec![]),
        (
            "/chat/widget",
            vec![("_csrf", "guess"), ("message", "hello")],
        ),
    ] {
        let refused = browser.post_as_is(path, &[], &fields).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path} {fields:?}");
    }

    // htmx sends the token in a header, as app.js does.
    let token = browser.csrf();
    let accepted = browser
        .post_as_is(
            "/chat/widget",
            &[("x-csrf-token", &token)],
            &[("message", "hello")],
        )
        .await;
    accepted.assert_shows(&["hello"]);
}

#[tokio::test]
async fn pages_of_a_signed_in_user_carry_the_token() {
    let mut browser = Browser::open().await;
    assert!(!browser.get("/").await.body.contains("name=\"_csrf\""));
    assert!(browser.session.is_none());

    browser.sign_in(USER, Role::User);
    let home = browser.get("/").await;
    let meta = format!("<meta name=\"_csrf\" content=\"{}\">", browser.csrf());
    home.assert_shows(&[
        &meta,
        "<meta name=\"_csrf_header\" content=\"X-CSRF-TOKEN\">",
    ]);
}

#[tokio::test]
async fn a_wrong_password_returns_to_the_form_with_an_error() {
    let mut browser = with_user().await;
    for (email, password) in [(USER, "wrong-password"), ("nobody@example.com", PASSWORD)] {
        let shown = log_in(&mut browser, email, password).await;
        assert_eq!(shown.location(), "/login?error");
    }
    browser
        .get("/login?error")
        .await
        .assert_shows(&["Неверный email или пароль."]);
    assert_eq!(browser.get("/profile").await.location(), "/login");
}

#[tokio::test]
async fn a_disabled_account_cannot_sign_in_with_the_right_password() {
    let accounts = FakeAccounts {
        accounts: vec![account(USER, Role::User, false).await],
        ..FakeAccounts::default()
    };
    let (mut browser, _, _) = site(accounts).await;
    let shown = log_in(&mut browser, USER, PASSWORD).await;
    assert_eq!(shown.location(), "/login?error");
    assert_eq!(browser.get("/profile").await.location(), "/login");
}

#[tokio::test]
async fn the_login_form_starts_a_new_session() {
    let mut browser = with_user().await;
    browser.get("/login").await;
    let before = browser.session.clone().unwrap();

    let shown = log_in(&mut browser, &format!(" {USER} "), PASSWORD).await;
    assert_eq!(shown.location(), "/");
    let cookie = shown.header("set-cookie");
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"),
        "{cookie}"
    );
    assert!(!cookie.contains("Secure"), "{cookie}");
    let after = browser.session.clone().unwrap();
    assert_ne!(before, after);
    assert!(browser.app.state.sessions.get(&before).is_none());

    browser
        .get("/profile")
        .await
        .assert_shows(&[&format!("<dd>{USER}</dd>"), "<dd>USER</dd>"]);
}

#[tokio::test]
async fn after_the_login_the_wanted_page_opens() {
    let mut browser = with_user().await;
    assert_eq!(browser.get("/profile?tab=1").await.location(), "/login");
    let shown = log_in(&mut browser, USER, PASSWORD).await;
    assert_eq!(shown.location(), "/profile?tab=1");
}

#[tokio::test]
async fn logout_ends_the_session() {
    let mut browser = with_user().await;
    log_in(&mut browser, USER, PASSWORD).await;
    let token = browser.session.clone().unwrap();

    let shown = browser.post("/logout", &[]).await;
    assert_eq!(shown.location(), "/");
    assert!(shown.header("set-cookie").contains("Max-Age=0"));
    assert!(browser.app.state.sessions.get(&token).is_none());
}

#[tokio::test]
async fn pages_forbid_inline_code_framing_and_sniffing() {
    let mut browser = Browser::open().await;
    for path in ["/", "/css/main.css", "/no-such-page"] {
        let shown = browser.get(path).await;
        let policy = shown.header("content-security-policy");
        for directive in [
            "default-src 'self'",
            "script-src 'self'",
            "style-src 'self'",
            "object-src 'none'",
            "frame-ancestors 'none'",
        ] {
            assert!(policy.contains(directive), "{path}: {policy}");
        }
        assert!(!policy.contains("unsafe"), "{path}: {policy}");
        assert_eq!(shown.header("x-frame-options"), "DENY", "{path}");
        assert_eq!(shown.header("x-content-type-options"), "nosniff", "{path}");
        assert!(shown.header("cache-control").contains("no-store"), "{path}");
        assert_eq!(shown.header("strict-transport-security"), "", "{path}");
    }
}

#[tokio::test]
async fn https_responses_carry_hsts_and_secure_cookies() {
    let mut browser = Browser::open().await;
    let shown = browser
        .send(
            Method::GET,
            "/login",
            &[("x-forwarded-proto", "https")],
            String::new(),
        )
        .await;
    let policy = shown.header("strict-transport-security");
    assert!(policy.contains("max-age=31536000") && policy.contains("includeSubDomains"));
    assert!(shown.header("set-cookie").contains("; Secure"));
}

#[tokio::test]
async fn the_web_rules_do_not_apply_to_the_api() {
    let mut browser = Browser::open().await;
    for path in [
        "/api/v1/access-points",
        "/api/v1/auth/login",
        "/actuator/health",
    ] {
        for method in [Method::GET, Method::POST] {
            let shown = browser.send(method, path, &[], String::new()).await;
            assert_eq!(shown.header("content-security-policy"), "", "{path}");
            assert_eq!(shown.header("location"), "", "{path}");
            assert_eq!(shown.header("set-cookie"), "", "{path}");
            assert_ne!(shown.status, StatusCode::FORBIDDEN, "{path}");
            assert!(!shown.body.contains("<html"), "{path}");
        }
    }
    let unknown = browser.get("/api/v1/unknown").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.header("content-type"), "application/problem+json");
}

#[tokio::test]
async fn the_chat_widget_and_the_admin_link_depend_on_the_account() {
    let mut browser = Browser::open().await;
    let guest = browser.get("/").await;
    assert!(!guest.body.contains("chat-widget"));
    assert!(!guest.body.contains("href=\"/reports\" class=\"nav-link\""));

    browser.sign_in(USER, Role::User);
    let user = browser.get("/").await;
    user.assert_shows(&["chat-widget", "href=\"/profile\""]);
    assert!(!user.body.contains("href=\"/admin\""));

    browser.sign_in("admin@example.com", Role::Admin);
    browser.get("/").await.assert_shows(&["href=\"/admin\""]);
}

async fn register(browser: &mut Browser, email: &str, password: &str, repeat: &str) -> Shown {
    browser.get("/register").await;
    browser
        .post(
            "/register",
            &[
                ("email", email),
                ("password", password),
                ("passwordRepeat", repeat),
            ],
        )
        .await
}

#[tokio::test]
async fn a_valid_registration_leads_to_the_login_form() {
    let (mut browser, accounts, _) = site(FakeAccounts::default()).await;
    let shown = register(&mut browser, "  new@example.com ", PASSWORD, PASSWORD).await;

    assert_eq!(shown.location(), "/login");
    assert_eq!(
        *accounts.registered.lock().unwrap(),
        [("new@example.com".to_owned(), PASSWORD.to_owned())]
    );
    let message = "Аккаунт создан. Войдите с этим email и паролем.";
    browser.get("/login").await.assert_shows(&[message]);
    assert!(!browser.get("/login").await.body.contains(message));
}

#[tokio::test]
async fn an_invalid_registration_never_reaches_the_service() {
    let (mut browser, accounts, _) = site(FakeAccounts::default()).await;
    let long_email = format!("{}@example.com", "a".repeat(250));
    let seven = "p".repeat(7);
    let too_long = "p".repeat(129);
    for (email, password, repeat) in [
        ("plain", PASSWORD, PASSWORD),
        (long_email.as_str(), PASSWORD, PASSWORD),
        ("new@example.com", seven.as_str(), seven.as_str()),
        ("new@example.com", too_long.as_str(), too_long.as_str()),
        ("new@example.com", PASSWORD, "Another-Secret-42"),
    ] {
        let shown = register(&mut browser, email, password, repeat).await;
        shown.assert_shows(&["alert-error", &format!("value=\"{email}\"")]);
        // The password is never sent back.
        assert!(!shown.body.contains(password) && !shown.body.contains(repeat));
    }
    assert!(accounts.registered.lock().unwrap().is_empty());

    for length in [8, 128] {
        let password = "p".repeat(length);
        let shown = register(&mut browser, "new@example.com", &password, &password).await;
        assert_eq!(shown.location(), "/login", "{length}");
    }
}

#[tokio::test]
async fn a_refusal_of_the_service_and_the_typed_address_are_shown_escaped() {
    let accounts = FakeAccounts {
        refusal: Some("email is taken"),
        ..FakeAccounts::default()
    };
    let (mut browser, _, _) = site(accounts).await;
    register(&mut browser, "taken@example.com", PASSWORD, PASSWORD)
        .await
        .assert_shows(&["email is taken"]);

    let shown = register(
        &mut browser,
        "\"><script>x()</script>@a.b",
        PASSWORD,
        "other",
    )
    .await;
    shown.assert_shows(&["&#60;script&#62;x()&#60;/script&#62;"]);
    assert!(!shown.body.contains("<script>x()</script>"));
}

#[tokio::test]
async fn a_missing_field_is_a_bad_request() {
    let mut browser = Browser::open().await;
    browser.get("/register").await;
    let shown = browser.post("/register", &[("email", "a@b.cd")]).await;
    assert_eq!(shown.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_chat_answers_in_the_name_of_the_user_and_escapes_the_exchange() {
    let (mut browser, _, chat) = site(FakeAccounts::default()).await;
    browser.sign_in(USER, Role::User);

    let shown = browser
        .post("/chat/widget", &[("message", "  <img src=x>  ")])
        .await;
    shown.assert_shows(&["&#60;img src=x&#62;", "&#60;b onclick=x()&#62;answer"]);
    assert!(!shown.body.contains("<img") && !shown.body.contains("<b onclick"));
    assert!(!shown.body.contains("<html"));
    assert_eq!(
        *chat.questions.lock().unwrap(),
        [(USER.to_owned(), "<img src=x>".to_owned())]
    );

    let longest = "ы".repeat(500);
    browser
        .post("/chat/widget", &[("message", &longest)])
        .await
        .assert_shows(&[&longest]);
    for message in [
        vec![("message", "   ")],
        vec![],
        vec![("message", &*"q".repeat(501))],
    ] {
        let refused = browser.post("/chat/widget", &message).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{message:?}");
    }
    assert_eq!(chat.questions.lock().unwrap().len(), 2);
}
