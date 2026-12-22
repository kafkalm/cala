// The web client is a static, self-contained HTML document. A reload must
// validate the running Core version before reusing it. Live development
// paths bypass the cache so edits are visible without restarting the Core.
use super::*;
use axum::http::{header, HeaderMap, HeaderValue};
use std::io::Read;

const GZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.html.gz"));
const ETAG: &str = concat!("W/\"", env!("CALA_APP_VERSION"), "\"");

async fn embedded(request: HeaderMap) -> Response {
    let headers = [
        (header::CACHE_CONTROL, "no-cache"),
        (header::ETAG, ETAG),
        (header::VARY, "Accept-Encoding"),
    ];
    if request
        .get(header::IF_NONE_MATCH)
        .is_some_and(|value| value == ETAG)
    {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }
    if compression::accepts_gzip(&request) {
        return (headers, [(header::CONTENT_ENCODING, "gzip")], GZIP).into_response();
    }
    match tokio::task::spawn_blocking(|| {
        let mut html = Vec::new();
        flate2::read::GzDecoder::new(GZIP).read_to_end(&mut html)?;
        Ok::<_, std::io::Error>(html)
    })
    .await
    {
        Ok(Ok(html)) => (headers, html).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(super) fn route() -> axum::routing::MethodRouter<Arc<App>> {
    let path = std::env::var_os("CALA_APP_HTML").filter(|path| !path.is_empty());
    get(move |request: HeaderMap| {
        let path = path.clone();
        async move {
            let mut response = match path {
                None => embedded(request).await,
                Some(path) => match tokio::fs::read(path).await {
                    Ok(html) => ([(header::CACHE_CONTROL, "no-store")], html).into_response(),
                    Err(error) => {
                        eprintln!("Cala application: {error}");
                        StatusCode::SERVICE_UNAVAILABLE.into_response()
                    }
                },
            };
            let headers = response.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            headers.insert(
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            );
            headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
            response
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn embedded_app_negotiates_compression_and_revalidates_updates() {
        let original = std::fs::read("../../docs/design/workspace/preview.html").unwrap();
        let mut request = HeaderMap::new();
        request.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_static("br, Gzip; q=0.8"),
        );
        request.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("W/\"previous\""),
        );
        let response = embedded(request.clone()).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_ENCODING], "gzip");
        assert_eq!(response.headers()[header::VARY], "Accept-Encoding");
        let version = response.headers()[header::ETAG].clone();
        let bytes = axum::body::to_bytes(response.into_body(), original.len())
            .await
            .unwrap();
        let mut decoded = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_end(&mut decoded)
            .unwrap();
        assert!(decoded == original);

        request.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_static("gzip;q=0, br"),
        );
        let response = embedded(request.clone()).await;
        assert!(!response.headers().contains_key(header::CONTENT_ENCODING));
        assert!(
            axum::body::to_bytes(response.into_body(), original.len())
                .await
                .unwrap()
                == original
        );
        request.insert(header::IF_NONE_MATCH, version);
        let cached = embedded(request).await;
        assert_eq!(cached.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(cached.headers()[header::ETAG], ETAG);
        assert_eq!(cached.headers()[header::CACHE_CONTROL], "no-cache");
        assert!(axum::body::to_bytes(cached.into_body(), 0)
            .await
            .unwrap()
            .is_empty());
    }
}
