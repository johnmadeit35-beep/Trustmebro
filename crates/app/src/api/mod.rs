//! The private dashboard's server: login, live feed, and one endpoint per thing the owner can do.
//!
//! Every request passes `guard`. It checks the host name (against DNS rebinding), the origin (against other
//! websites), the session, and for changes the CSRF token. Destructive calls also need `x-confirm: yes`,
//! which the page only sends after a confirmation dialog.
mod bot;
mod content;
mod plan;
mod simulator;
mod system;

use crate::app::App;
use crate::auth::{self, Session, same};
use crate::events::Level;
use crate::ui;
use anyhow::anyhow;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};

pub type S = State<Arc<App>>;
pub type R<T = Json<Value>> = Result<T, Oops>;

/// What went wrong, in words the owner can act on.
pub struct Oops(pub StatusCode, pub String);
impl IntoResponse for Oops {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}
impl<E: Into<anyhow::Error>> From<E> for Oops {
    fn from(e: E) -> Oops {
        let e = e.into();
        // Problems of the machine go to the log. Problems of the request go back to the owner.
        if e.chain().any(|c| c.is::<sqlx::Error>() || c.is::<std::io::Error>()) {
            tracing::error!("request failed: {e:#}");
            return Oops(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong inside the program. The log has the details".into());
        }
        let m = tmb_brain::secrets::redact(&format!("{e:#}")).into_owned();
        let code = if e.is::<auth::Slower>() { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::BAD_REQUEST };
        let mut c = m.chars();
        Oops(code, c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default())
    }
}
pub fn ok() -> R {
    Ok(Json(json!({"ok": true})))
}
pub fn missing(what: &str) -> Oops {
    Oops(StatusCode::NOT_FOUND, format!("{what} was not found"))
}

/// Proof that the owner confirmed a dialog. Used as a handler argument on everything that cannot be undone.
pub struct Sure;
impl<St: Send + Sync> axum::extract::FromRequestParts<St> for Sure {
    type Rejection = Oops;
    async fn from_request_parts(p: &mut axum::http::request::Parts, _: &St) -> Result<Sure, Oops> {
        match p.headers.get("x-confirm") {
            Some(v) if v == "yes" => Ok(Sure),
            _ => Err(Oops(StatusCode::PRECONDITION_REQUIRED, "This needs your confirmation".into())),
        }
    }
}

pub fn router(app: Arc<App>) -> Router {
    let plain = DefaultPredicate::new().and(NotForContentType::const_new("video/"));
    Router::new()
        .route("/health", get(health))
        .route("/api/session", get(session))
        .route("/api/setup", post(setup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/stop", post(stop))
        .route("/api/ws", get(live))
        .merge(bot::routes())
        .merge(content::routes())
        .merge(plan::routes())
        .merge(simulator::routes())
        .merge(system::routes())
        .route("/api/{*rest}", axum::routing::any(|| async { missing("This address") }))
        .fallback(ui::serve)
        .layer(DefaultBodyLimit::max(2 << 20))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .layer(CompressionLayer::new().compress_when(plain))
        .layer(middleware::map_response(harden))
        .with_state(app)
}

async fn harden(mut r: Response) -> Response {
    let h = r.headers_mut();
    for (k, v) in [
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
        ),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("permissions-policy", "camera=(), microphone=(), geolocation=(), payment=()"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        h.entry(k).or_insert(HeaderValue::from_static(v));
    }
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    r
}

/// The name without its port.
fn bare(host: &str) -> &str {
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or("");
    }
    host.rsplit_once(':').map_or(host, |x| x.0)
}

/// A page on the internet can point its own name at this computer. Only names the owner knows are answered.
fn known_host(app: &App, host: &str) -> bool {
    let h = bare(host).to_lowercase();
    h == "localhost" || h.parse::<IpAddr>().is_ok() || app.core.cfg.allowed_hosts.contains(&h)
}

/// The visitor's address as the proxy tells it. Nobody who comes through a proxy counts as sitting at this computer.
fn visitor(h: &HeaderMap) -> IpAddr {
    h.get("x-real-ip")
        .and_then(|v| v.to_str().ok()?.trim().parse::<IpAddr>().ok())
        .filter(|ip| !ip.to_canonical().is_loopback())
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

fn cookie(h: &HeaderMap) -> Option<&str> {
    h.get_all(header::COOKIE).iter().filter_map(|c| c.to_str().ok()).flat_map(|c| c.split(';')).find_map(|c| c.trim().strip_prefix("tmb="))
}

const OPEN: [&str; 5] = ["/api/session", "/api/setup", "/api/login", "/api/stop", "/api/mascot"];

async fn guard(State(app): S, mut req: Request, next: Next) -> Result<Response, Oops> {
    let h = req.headers();
    let text = |k: header::HeaderName| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
    // HTTP/2 puts the host into the address instead of a header.
    let host = Some(text(header::HOST)).filter(|h| !h.is_empty()).or(req.uri().authority().map(|a| a.as_str())).unwrap_or("").to_string();
    if !known_host(&app, &host) {
        return Err(Oops(
            StatusCode::MISDIRECTED_REQUEST,
            "This address is not allowed. Add it to TMB_ALLOWED_HOSTS in .env if it is yours".into(),
        ));
    }
    let path = req.uri().path().to_string();
    if !path.starts_with("/api/") {
        return Ok(next.run(req).await);
    }
    let change = !matches!(*req.method(), Method::GET | Method::HEAD);
    if change || path == "/api/ws" {
        let origin = text(header::ORIGIN);
        let other = !origin.is_empty() && origin.split_once("://").is_none_or(|o| !o.1.eq_ignore_ascii_case(&host));
        if other || path == "/api/ws" && origin.is_empty() || text(header::HeaderName::from_static("sec-fetch-site")) == "cross-site" {
            return Err(Oops(StatusCode::FORBIDDEN, "This request came from another website".into()));
        }
    }
    let s = match cookie(h) {
        Some(c) => app.auth.session(c).await?,
        None => None,
    };
    if !OPEN.contains(&path.as_str()) || path == "/api/mascot" && change {
        let Some(s) = &s else { return Err(Oops(StatusCode::UNAUTHORIZED, "Please sign in".into())) };
        if change && !h.get("x-csrf").and_then(|v| v.to_str().ok()).is_some_and(|t| same(t, &s.csrf)) {
            return Err(Oops(StatusCode::FORBIDDEN, "This page is out of date. Reload it and try again".into()));
        }
    }
    // Without this, five wrong passwords from a stranger would lock the owner out too.
    let from = app.core.cfg.behind_proxy.then(|| visitor(h));
    if let Some(ip) = from {
        req.extensions_mut().insert(ConnectInfo(SocketAddr::new(ip, 0)));
    }
    req.extensions_mut().insert(s);
    if !change && path != "/api/ws" {
        tokio::time::timeout(Duration::from_secs(10), app.switching.lock()).await.ok();
    }
    let _turn = if *req.method() == Method::PATCH || path == "/api/ai" { Some(app.editing.lock().await) } else { None };
    Ok(next.run(req).await)
}

pub type Who = Extension<Option<Session>>;

async fn health(State(app): S) -> Response {
    let ok = sqlx::query("SELECT 1").execute(&app.core.db).await.is_ok();
    let code = if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (code, Json(json!({"status": if ok { "ok" } else { "database unavailable" }}))).into_response()
}

async fn session(State(app): S, Extension(s): Who, ConnectInfo(ip): ConnectInfo<SocketAddr>) -> R {
    let setup = app.auth.needs_setup().await?;
    let look: Value = tmb_brain::db::get(&app.core.db, "appearance").await?;
    Ok(Json(json!({
        "setup": setup, "needs_code": setup && !ip.ip().is_loopback(), "signed_in": s.is_some(), "csrf": s.map(|s| s.csrf),
        "version": env!("CARGO_PKG_VERSION"), "appearance": look,
    })))
}

fn with_cookie(value: &str, age: i64, h: &HeaderMap, body: Value) -> Response {
    let https = h.get("x-forwarded-proto").is_some_and(|p| p == "https");
    let c = format!("tmb={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={age}{}", if https { "; Secure" } else { "" });
    ([(header::SET_COOKIE, c)], Json(body)).into_response()
}

#[derive(Deserialize)]
struct Pass {
    password: String,
    code: Option<String>,
}

fn agent(h: &HeaderMap) -> &str {
    h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("")
}

async fn setup(State(app): S, ConnectInfo(ip): ConnectInfo<SocketAddr>, h: HeaderMap, Json(p): Json<Pass>) -> R<Response> {
    app.auth.setup(&p.password, p.code.as_deref(), ip.ip().is_loopback(), ip.ip()).await?;
    app.core.hub.app(Level::Success, "SECURITY", "The owner password was chosen").await;
    let (c, csrf) = app.auth.open(agent(&h), ip.ip()).await?;
    Ok(with_cookie(&c, auth::LONGEST, &h, json!({"csrf": csrf})))
}

async fn login(State(app): S, ConnectInfo(ip): ConnectInfo<SocketAddr>, h: HeaderMap, Json(p): Json<Pass>) -> R<Response> {
    if !app.auth.check(&p.password, ip.ip()).await? {
        app.core.hub.app(Level::Warning, "SECURITY", format!("Wrong password from {}", ip.ip())).await;
        return Err(Oops(StatusCode::UNAUTHORIZED, "That password is not right".into()));
    }
    app.core.hub.app(Level::Info, "SECURITY", format!("Signed in from {}", ip.ip())).await;
    let (c, csrf) = app.auth.open(agent(&h), ip.ip()).await?;
    Ok(with_cookie(&c, auth::LONGEST, &h, json!({"csrf": csrf})))
}

async fn logout(State(app): S, Extension(s): Who, h: HeaderMap) -> R<Response> {
    if let Some(s) = s {
        app.auth.end(Some(s.id), 0).await?;
    }
    Ok(with_cookie("", 0, &h, json!({"ok": true})))
}

/// Used by `TrustMeBro stop`. The key is in a file only this user can read, and changes on every start.
async fn stop(State(app): S, h: HeaderMap) -> R {
    if !h.get("x-run-key").and_then(|v| v.to_str().ok()).is_some_and(|k| same(k, &app.run_key)) {
        return Err(Oops(StatusCode::FORBIDDEN, "Wrong key".into()));
    }
    app.quit.cancel();
    ok()
}

async fn live(State(app): S, Extension(s): Who, up: WebSocketUpgrade) -> R<Response> {
    let s = s.ok_or_else(|| anyhow!("please sign in"))?;
    Ok(up.max_message_size(4096).on_upgrade(move |w| feed(app, s, w)))
}

/// Everything that changes, as it happens. The socket only listens; commands go through the normal endpoints.
async fn feed(app: Arc<App>, s: Session, mut ws: WebSocket) {
    let mut rx = app.core.hub.subscribe();
    let hello = [
        json!({"type": "status", "data": app.world().status().await.unwrap_or_default()}),
        json!({"type": "metrics", "data": app.core.meter.last()}),
        json!({"type": "sim", "data": *app.sim.job.lock().expect("lock")}),
    ];
    for m in hello {
        if ws.send(Message::Text(m.to_string().into())).await.is_err() {
            return;
        }
    }
    let mut beat = tokio::time::interval(Duration::from_secs(25));
    loop {
        tokio::select! {
            _ = app.quit.cancelled() => break,
            m = rx.recv() => {
                let m = match m {
                    Ok(m) => Message::Text(m.as_ref().into()),
                    // This tab slept too long. It reloads everything instead of showing a gap.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => Message::Text(r#"{"type":"changed","data":"everything"}"#.into()),
                    Err(_) => break,
                };
                if ws.send(m).await.is_err() { return }
            }
            m = ws.recv() => match m {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
            // Signing out somewhere else closes this feed too.
            _ = app.auth.ended.notified() => if !app.auth.alive(s.id).await { break },
            _ = beat.tick() => {
                if !app.auth.alive(s.id).await || ws.send(Message::Ping(Default::default())).await.is_err() { break }
            }
        }
    }
    ws.send(Message::Close(None)).await.ok();
}

/// A file from the library folder, with support for seeking inside videos.
pub async fn file(path: std::path::PathBuf, req: Request) -> R<Response> {
    use tower::ServiceExt;
    let r = tower_http::services::ServeFile::new(path).oneshot(req).await.map_err(|e| anyhow!("{e}"))?;
    if r.status() == StatusCode::NOT_FOUND {
        return Err(missing("This file"));
    }
    let mut r = r.map(Body::new);
    // Files never change under the same name.
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    Ok(r)
}

/// A cell for a spreadsheet. A leading sign would make it run as a formula.
pub fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub fn download(name: &str, mime: &'static str, body: String) -> Response {
    ([(header::CONTENT_TYPE, mime.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))], body)
        .into_response()
}

pub fn group_or_all(v: Option<i64>) -> Option<i64> {
    v.filter(|g| *g != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visitors_behind_a_proxy() {
        let ip = |v: &str| visitor(&HeaderMap::from_iter([(header::HeaderName::from_static("x-real-ip"), v.parse().unwrap())])).to_string();
        assert_eq!((ip("203.0.113.7"), ip("2001:db8::1")), ("203.0.113.7".into(), "2001:db8::1".into()));
        for v in ["127.0.0.1", "::1", "::ffff:127.0.0.1", "1.2.3.4, 127.0.0.1", ""] {
            assert_eq!(ip(v), "0.0.0.0", "{v} must not pass as this computer");
        }
        assert!(!visitor(&HeaderMap::new()).is_loopback());
    }

    #[test]
    fn hosts_and_cells() {
        assert_eq!((bare("localhost:3000"), bare("[::1]:3000"), bare("example.com")), ("localhost", "::1", "example.com"));
        assert_eq!(cell("=1+1"), "\"'=1+1\"");
        assert_eq!(cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    }
}
