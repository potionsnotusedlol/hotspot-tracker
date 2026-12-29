//! Style sheets, scripts and the vendored browser libraries, built into the binary.

use axum::Router;
use axum::extract::Path;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;

use super::{WebError, WebResult};
use crate::state::AppState;

#[derive(Embed)]
#[folder = "../client/static"]
struct Static;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/css/{*file}",
            get(|Path(file): Path<String>| async move { send("css", &file) }),
        )
        .route(
            "/js/{*file}",
            get(|Path(file): Path<String>| async move { send("js", &file) }),
        )
        .route(
            "/webjars/{*file}",
            get(|Path(file): Path<String>| async move { send("webjars", &file) }),
        )
}

/// Only the embedded files can be found, so a path cannot lead outside of them.
fn send(directory: &str, file: &str) -> WebResult<Response> {
    let found = Static::get(&format!("{directory}/{file}")).ok_or_else(WebError::not_found)?;
    let content_type = match file.rsplit_once('.').map(|(_, extension)| extension) {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("png") => "image/png",
        Some("md") => "text/markdown; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    };
    Ok(([(header::CONTENT_TYPE, content_type)], found.data).into_response())
}
