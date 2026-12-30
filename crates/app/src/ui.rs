//! The compiled dashboard, baked into the program. In a debug build the files are read from `web/dist` instead.
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "$CARGO_MANIFEST_DIR/../../web/dist"]
#[allow_missing = true]
struct Web;

pub fn ready() -> bool {
    Web::get("index.html").is_some()
}

pub async fn serve(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    let (name, f) = match Web::get(path) {
        Some(f) if !path.is_empty() => (path, f),
        // Pages are drawn in the browser, so every address without a file gets the same document.
        _ if !path.contains('.') => match Web::get("index.html") {
            Some(f) => ("index.html", f),
            None => return (StatusCode::NOT_FOUND, "The dashboard was not built into this program. Run setup.bat first.").into_response(),
        },
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let tag = format!("\"{}\"", crate::net::hex(&f.metadata.sha256_hash()[..12]));
    if req.headers().get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == tag.as_bytes()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    // Names in this folder contain a hash of the content.
    let keep = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let mut r = f.data.into_owned().into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
    if let Ok(t) = HeaderValue::from_str(&tag) {
        h.insert(header::ETAG, t);
    }
    r
}
