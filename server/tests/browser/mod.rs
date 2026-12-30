//! A minimal browser over the in-process application: it keeps the session cookie and sends the
//! CSRF token with forms.

// Every test file uses its own part of these helpers.
#![allow(dead_code)]

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use hotspot_server::ports::Ports;
use hotspot_server::users::Role;
use hotspot_server::web::session::WebUser;
use tower::ServiceExt as _;

use crate::common::TestApp;

pub struct Browser {
    pub app: TestApp,
    /// The token of the session cookie.
    pub session: Option<String>,
}

pub struct Shown {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
    pub body: String,
}

impl Shown {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }

    /// The target of a redirect.
    pub fn location(&self) -> &str {
        assert_eq!(self.status, StatusCode::FOUND, "{}", self.body);
        self.header("location")
    }

    /// Asserts a successful page containing every fragment.
    pub fn assert_shows(&self, fragments: &[&str]) {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        for fragment in fragments {
            assert!(
                self.body.contains(fragment),
                "no {fragment:?} in {}",
                self.body
            );
        }
    }

    /// The value of the first attribute with this name.
    pub fn attribute(&self, name: &str) -> &str {
        let start = self
            .body
            .find(&format!("{name}=\""))
            .unwrap_or_else(|| panic!("no {name} in {}", self.body))
            + name.len()
            + 2;
        let length = self.body[start..].find('"').unwrap();
        &self.body[start..start + length]
    }
}

impl Browser {
    /// A guest of the application with the demo data.
    pub async fn open() -> Self {
        Self::with_ports(Ports::demo()).await
    }

    pub async fn with_ports(ports: Ports) -> Self {
        Self {
            app: TestApp::start_with_ports(ports).await,
            session: None,
        }
    }

    /// Starts a session of this account without going through the login form.
    pub fn sign_in(&mut self, email: &str, role: Role) {
        let (token, _) = self.app.state.sessions.create(Some(WebUser {
            email: email.to_owned(),
            role,
        }));
        self.session = Some(token);
    }

    pub fn csrf(&self) -> String {
        self.session
            .as_deref()
            .and_then(|token| self.app.state.sessions.get(token))
            .map(|session| session.csrf)
            .unwrap_or_default()
    }

    pub async fn send(
        &mut self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: String,
    ) -> Shown {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = &self.session {
            request = request.header(header::COOKIE, format!("session={token}"));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .app
            .router
            .clone()
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        for cookie in headers.get_all(header::SET_COOKIE) {
            let value = cookie.to_str().unwrap().split(';').next().unwrap();
            let token = value.strip_prefix("session=").unwrap();
            self.session = (!token.is_empty()).then(|| token.to_owned());
        }
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Shown {
            status,
            headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
            bytes,
        }
    }

    pub async fn get(&mut self, path: &str) -> Shown {
        self.send(Method::GET, path, &[], String::new()).await
    }

    pub async fn htmx_get(&mut self, path: &str) -> Shown {
        self.send(Method::GET, path, &[("hx-request", "true")], String::new())
            .await
    }

    /// Submits a form with the CSRF token of the session.
    pub async fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Shown {
        let csrf = self.csrf();
        let mut all = vec![("_csrf", csrf.as_str())];
        all.extend_from_slice(fields);
        self.post_as_is(path, &[], &all).await
    }

    /// Submits a form exactly as given.
    pub async fn post_as_is(
        &mut self,
        path: &str,
        headers: &[(&str, &str)],
        fields: &[(&str, &str)],
    ) -> Shown {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let mut all = vec![("content-type", "application/x-www-form-urlencoded")];
        all.extend_from_slice(headers);
        self.send(Method::POST, path, &all, body).await
    }
}
