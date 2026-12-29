//! Large JSON responses on board, usage and transcript reads. Leave small and
//! unchanged responses alone, and negotiate only on the HTTP routes.
use super::*;
use axum::http::{header, HeaderMap, HeaderValue};
use hyper::body::Body as _;
use std::io::Write;

pub(super) fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|coding| {
            let mut parts = coding.split(';');
            parts.next().unwrap().trim().eq_ignore_ascii_case("gzip")
                && !parts.any(|field| {
                    field
                        .trim()
                        .strip_prefix("q=")
                        .and_then(|q| q.parse::<f32>().ok())
                        == Some(0.)
                })
        })
}

#[derive(Clone)]
pub(super) struct FullBoard;

pub(super) async fn large_json(req: Request<axum::body::Body>, next: Next) -> Response {
    let gzip = accepts_gzip(req.headers());
    let mut res = next.run(req).await;
    let Some(size) = res.body().size_hint().exact() else {
        return res;
    };
    let threshold = if res.extensions().get::<FullBoard>().is_some() {
        16 * 1024
    } else {
        128 * 1024
    };
    if size < threshold || !res.status().is_success() {
        return res;
    }
    res.headers_mut()
        .append(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if !gzip {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, size as usize).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(Ok(body)) = tokio::task::spawn_blocking(move || {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&bytes)?;
        encoder.finish()
    })
    .await
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    parts
        .headers
        .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    Response::from_parts(parts, body.into())
}
