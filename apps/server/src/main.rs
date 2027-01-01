//! Lumbra accounts: sign-in with email and password, syncing between each person's devices and rooms for watching something at the same time.
//!
//! Configured with environment variables:
//! `LUMBRA_DB` (data file), `LUMBRA_ESCUCHA` (address, 0.0.0.0:8080), `LUMBRA_SMTP` (smtps://user:key@server:465) and `LUMBRA_REMITE` (Fosfo <email>).
//! `LUMBRA_NOMBRE` is the name of the app in the emails; without it, Fosfo.
//! `LUMBRA_WEB` is the only website that can sign in; without it, https://fosfo.tv.
//! `LUMBRA_PLANES=1` turns the plans on: limits, Plus trial and payment. `LUMBRA_STRIPE` is the Stripe key and `LUMBRA_STRIPE_AVISOS`, the one that signs its events.
//! `LUMBRA_COPIAS` is the folder of the daily copies; without it none are made.
//! With `LUMBRA_SMTP=consola` the codes are printed on screen: for tests only.
mod accounts;
mod db;
mod limit;
mod mail;
mod plans;
mod rooms;
mod sync;
#[cfg(test)]
mod tests;

use axum::extract::{DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use std::sync::{Arc, LazyLock};

pub struct Server { pub db: db::Db, pub limits: limit::Limits, pub mail: mail::Mail, pub rooms: rooms::Rooms, pub plans: plans::Plans, pub hashing: tokio::sync::Semaphore }
pub type App = Arc<Server>;

/// Failure told to the client: a short, stable code, which the app translates.
#[derive(Debug, PartialEq)]
pub enum Fail { Bad(&'static str), /** A paid plan is needed. */ Plan(&'static str), Login, Session, Busy, Full, Inside }
impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Bad(c) => (StatusCode::BAD_REQUEST, c),
            Self::Plan(c) => (StatusCode::PAYMENT_REQUIRED, c),
            Self::Login => (StatusCode::FORBIDDEN, "credenciales"),
            Self::Session => (StatusCode::UNAUTHORIZED, "sesion"),
            Self::Busy => (StatusCode::TOO_MANY_REQUESTS, "espera"),
            Self::Full => (StatusCode::INSUFFICIENT_STORAGE, "lleno"),
            Self::Inside => (StatusCode::INTERNAL_SERVER_ERROR, "servidor"),
        };
        (status, Json(serde_json::json!({ "error": code }))).into_response()
    }
}
impl From<rusqlite::Error> for Fail { fn from(e: rusqlite::Error) -> Self { eprintln!("database: {e}"); Self::Inside } }
impl From<tokio::task::JoinError> for Fail { fn from(e: tokio::task::JoinError) -> Self { eprintln!("task: {e}"); Self::Inside } }

/// Address of the caller. Our proxy sets the last one; the client can make up the earlier ones.
pub struct Ip(pub String);
impl<S: Send + Sync> FromRequestParts<S> for Ip {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(p: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(p.headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()).map_or_else(|| "directo".into(), |v| v.trim().into())))
    }
}
pub fn bearer(h: &HeaderMap) -> Option<&str> { h.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ") }

static WEB: LazyLock<HeaderValue> = LazyLock::new(|| std::env::var("LUMBRA_WEB").ok().and_then(|w| w.parse().ok()).unwrap_or(HeaderValue::from_static("https://fosfo.tv")));
pub fn web() -> &'static str { WEB.to_str().unwrap_or("https://fosfo.tv") }
/// Lets the browser call from our website, and from no other.
async fn from_web(q: Request, next: Next) -> Response {
    let ours = q.headers().get(header::ORIGIN) == Some(&*WEB);
    let mut r = if ours && q.method() == Method::OPTIONS { StatusCode::NO_CONTENT.into_response() } else { next.run(q).await };
    let h = r.headers_mut();
    h.insert(header::VARY, HeaderValue::from_static("origin"));
    if ours {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, WEB.clone());
        h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization, content-type"));
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("POST, DELETE"));
        h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
    }
    r
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/health", get(|State(a): State<App>| async move { a.db.run(|c| Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?)).await.map(|_| "bien") }))
        .route("/privacy", get(|| async { axum::response::Html(include_str!("privacy.html")) }))
        .route("/v1/register", post(accounts::register))
        .route("/v1/confirm", post(accounts::confirm))
        .route("/v1/login", post(accounts::login))
        .route("/v1/logout", post(accounts::logout))
        .route("/v1/forgot", post(accounts::forgot))
        .route("/v1/reset", post(accounts::reset))
        .route("/v1/password", post(accounts::password))
        .route("/v1/account", delete(accounts::remove))
        .route("/v1/sync", post(sync::sync))
        .route("/v1/plan", post(plans::plan))
        .route("/v1/device", post(plans::drop_device))
        .route("/v1/family", post(plans::family))
        .route("/v1/checkout", post(plans::checkout))
        .route("/v1/portal", post(plans::portal))
        .route("/v1/stripe", post(plans::hook))
        .route("/v1/room", post(rooms::room))
        .layer(DefaultBodyLimit::max(4 << 20))
        .layer(from_fn(from_web))
        .with_state(app)
}

#[tokio::main]
async fn main() {
    let var = |n: &str, d: &str| std::env::var(n).unwrap_or_else(|_| d.into());
    // `lumbra-server gift email`: Family plan for life, from the machine itself.
    let args: Vec<String> = std::env::args().collect();
    if let [_, order, email] = &args[..] && order == "gift" {
        let done = db::Db::open(&var("LUMBRA_DB", "lumbra-server.db")).map_err(|e| e.to_string());
        let done = match done { Ok(db) => { let email = email.trim().to_lowercase(); db.run(move |c| plans::gift(c, &email)).await.map_err(|e| format!("{e:?}")) } Err(e) => Err(e) };
        println!("{}", match done { Ok(true) => "hecho".into(), Ok(false) => "no hay ninguna cuenta con ese correo".into(), Err(e) => format!("no se ha podido: {e}") });
        return;
    }
    let start = || -> Result<App, String> {
        Ok(Arc::new(Server {
            db: db::Db::open(&var("LUMBRA_DB", "lumbra-server.db")).map_err(|e| e.to_string())?,
            limits: Default::default(), rooms: Default::default(), plans: plans::Plans::from_env(),
            mail: mail::Mail::new(&std::env::var("LUMBRA_SMTP").map_err(|_| "falta LUMBRA_SMTP")?, &var("LUMBRA_REMITE", "Fosfo <no-reply@localhost>"))?,
            hashing: tokio::sync::Semaphore::new(3),
        }))
    };
    let app = match start() { Ok(a) => a, Err(e) => { eprintln!("cannot start: {e}"); std::process::exit(1) } };
    let listen = var("LUMBRA_ESCUCHA", "0.0.0.0:8080");
    let socket = match tokio::net::TcpListener::bind(&listen).await { Ok(s) => s, Err(e) => { eprintln!("{listen}: {e}"); std::process::exit(1) } };
    let cleaner = app.clone();
    tokio::spawn(async move {
        let copies = std::env::var_os("LUMBRA_COPIAS").map(std::path::PathBuf::from);
        loop {
            cleaner.limits.prune();
            cleaner.rooms.prune();
            let _ = cleaner.db.run(db::prune).await;
            if let Err(e) = plans::tend(&cleaner).await { eprintln!("plans: {e:?}") }
            if let Some(d) = copies.clone() { let _ = cleaner.db.run(move |c| db::backup(c, &d)).await; }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
    println!("listening on {listen}");
    if let Err(e) = axum::serve(socket, router(app)).with_graceful_shutdown(stop()).await { eprintln!("{e}") }
}
/// Docker warns with SIGTERM before cutting off.
async fn stop() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
