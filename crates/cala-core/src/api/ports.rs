//! Each WebView gets its own loopback listener. Only the local management API can open one.
use super::*;
use anyhow::{ensure, Context};
use axum::{
    body::Body,
    http::{header::*, HeaderMap, HeaderValue, Method, Uri},
};
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::watch,
};
use tokio_tungstenite::tungstenite::{
    handshake::server::create_response_with_body, protocol::Role,
};
use uuid::Uuid;

const COOKIE_PREFIX: &str = "cala_preview_";
const ENTRY: &str = "/.cala/open/";
#[derive(Default)]
pub(crate) struct Previews(Mutex<HashMap<Uuid, watch::Sender<()>>>);
struct View {
    app: Arc<App>,
    host: Option<String>,
    task: String,
    port: u16,
    authority: String,
    ticket: String,
    claimed: AtomicBool,
    cookie: String,
    closed: watch::Receiver<()>,
}
trait Channel: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Channel for T {}
#[derive(Deserialize)]
pub(super) struct Open {
    port: u16,
}
pub(super) async fn open_local(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(input): Json<Open>,
) -> ApiResult {
    open(app, None, task, input.port).await
}
pub(super) async fn open_remote(
    State(app): State<Arc<App>>,
    Path((host, task)): Path<(String, String)>,
    Json(input): Json<Open>,
) -> ApiResult {
    open(app, Some(host), task, input.port).await
}
async fn open(app: Arc<App>, host: Option<String>, task: String, port: u16) -> ApiResult {
    if port == 0
        || !task
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid task or port".into(),
        ));
    }
    if let Some(host) = &host {
        let peer = app
            .peers
            .get(host)
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown host".into()))?;
        let (status, _, _) = app
            .peers
            .forward(
                &peer,
                Method::GET,
                &format!("/v1/tasks/{task}"),
                Default::default(),
                None,
            )
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Executor unavailable".into(),
                )
            })?;
        if !status.is_success() {
            return Err(ApiError(status, "Executor could not open this Task".into()));
        }
    } else {
        app.db.tasks().get_task(&task)?;
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(anyhow::Error::from)?;
    let authority = listener
        .local_addr()
        .map_err(anyhow::Error::from)?
        .to_string();
    let id = Uuid::new_v4();
    let ticket = Uuid::new_v4().simple().to_string();
    let url = format!("http://{authority}{ENTRY}{ticket}");
    let (stop, mut closed) = watch::channel(());
    let mut shutdown = app.shutdown.subscribe();
    let view = Arc::new(View {
        app: app.clone(),
        host,
        task,
        port,
        authority,
        ticket,
        claimed: AtomicBool::new(false),
        cookie: format!("{COOKIE_PREFIX}{}={}", id.simple(), Uuid::new_v4().simple()),
        closed: closed.clone(),
    });
    app.ports.0.lock().unwrap().insert(id, stop);
    tokio::spawn(async move {
        let router = Router::new().fallback(dispatch).with_state(view);
        tokio::select! {
            _=axum::serve(listener,router).into_future()=>{},
            _=closed.changed()=>{},
            _=shutdown.changed()=>{},
            _=tokio::time::sleep(Duration::from_secs(3600))=>{},
        }
        app.ports.0.lock().unwrap().remove(&id);
    });
    Ok(Json(json!({"id":id,"url":url,"expires_in":3600})))
}
pub(super) async fn close(State(app): State<Arc<App>>, Path(id): Path<Uuid>) -> ApiResult {
    app.ports.0.lock().unwrap().remove(&id);
    Ok(Json(json!({"closed":true})))
}
fn error(status: StatusCode, text: &'static str) -> Response {
    (status, [(CACHE_CONTROL, "no-store")], text).into_response()
}
fn cookie_values(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    headers
        .get_all(COOKIE_HEADER)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(';'))
        .map(str::trim)
}
const COOKIE_HEADER: axum::http::HeaderName = axum::http::header::COOKIE;
async fn dispatch(State(view): State<Arc<View>>, req: Request<Body>) -> Response {
    if view.closed.has_changed().is_err()
        || req
            .headers()
            .get(HOST)
            .is_none_or(|v| v.as_bytes() != view.authority.as_bytes())
    {
        return error(StatusCode::FORBIDDEN, "Invalid preview origin");
    }
    if req
        .headers()
        .get(ORIGIN)
        .is_some_and(|h| h.as_bytes() != format!("http://{}", view.authority).as_bytes())
    {
        return error(StatusCode::FORBIDDEN, "Cross-origin preview request");
    }
    if let Some(ticket) = req.uri().path().strip_prefix(ENTRY) {
        if req.method() != Method::GET
            || ticket != view.ticket
            || view.claimed.swap(true, Ordering::Relaxed)
        {
            return error(StatusCode::UNAUTHORIZED, "Invalid preview link");
        }
        return (
            StatusCode::SEE_OTHER,
            [
                (
                    SET_COOKIE,
                    format!(
                        "{}; Path=/; HttpOnly; SameSite=Strict; Max-Age=3600",
                        view.cookie
                    ),
                ),
                (LOCATION, "/".into()),
                (CACHE_CONTROL, "no-store".into()),
                (REFERRER_POLICY, "no-referrer".into()),
            ],
        )
            .into_response();
    }
    if !cookie_values(req.headers()).any(|pair| pair == view.cookie) {
        return error(StatusCode::UNAUTHORIZED, "Open this preview from Cala");
    }
    match proxy(req, &view).await {
        Ok(res) => res,
        Err(_) => error(
            StatusCode::BAD_GATEWAY,
            "Executor or development server unavailable",
        ),
    }
}
async fn connect_local(port: u16) -> std::io::Result<TcpStream> {
    use std::net::{Ipv6Addr, SocketAddr};
    TcpStream::connect(
        &[
            SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
        ][..],
    )
    .await
}

// The outer upgrade is authenticated by the normal Core API middleware. Its payload
// contains the inner HTTP exchange, including any development-server WebSocket upgrade.
pub(super) async fn executor(
    State(app): State<Arc<App>>,
    Path((task, port)): Path<(String, u16)>,
    mut req: Request<Body>,
) -> Result<Response, ApiError> {
    app.db.tasks().get_task(&task)?;
    let response = create_response_with_body(&req, Body::empty).map_err(|_| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Expected WebSocket handshake".into(),
        )
    })?;
    let tcp = connect_local(port).await.map_err(|_| {
        ApiError(
            StatusCode::BAD_GATEWAY,
            "Development port unavailable".into(),
        )
    })?;
    let mut shutdown = app.shutdown.subscribe();
    let mut revocations = app.devices_revoked.subscribe();
    let device_token = bearer(&req)
        .filter(|token| *token != app.token)
        .map(str::to_owned);
    let revoked = async move {
        if let Some(token) = device_token {
            while pairing::authorized_device(&app.db, &token).unwrap_or(false) {
                if revocations.changed().await.is_err() {
                    break;
                }
            }
        } else {
            std::future::pending::<()>().await;
        }
    };
    let upgrade = hyper::upgrade::on(&mut req);
    tokio::spawn(async move {
        if let Ok(io) = upgrade.await {
            tokio::select! {_=crate::peers::stream::bridge(TokioIo::new(io),Role::Server,tcp)=>{},_=shutdown.changed()=>{},_=revoked=>{}}
        }
    });
    Ok(response)
}
use std::future::IntoFuture;
fn strip_hop(headers: &mut HeaderMap) {
    let named: Vec<_> = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(','))
        .map(|s| s.trim().to_owned())
        .collect();
    for name in named {
        headers.remove(name);
    }
    for h in [
        "connection",
        "upgrade",
        "proxy-connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailer",
        "transfer-encoding",
    ] {
        headers.remove(h);
    }
}
fn upgrade(headers: &mut HeaderMap) {
    headers.insert(CONNECTION, HeaderValue::from_static("upgrade"));
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
}
async fn proxy(mut req: Request<Body>, preview: &View) -> Result<Response> {
    let port = preview.port;
    let websocket = req.method() == Method::GET
        && req
            .headers()
            .get(UPGRADE)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"websocket"));
    ensure!(req.method() != Method::CONNECT, "Unsupported method");
    let client_upgrade = websocket.then(|| hyper::upgrade::on(&mut req));
    let authority = format!("localhost:{port}");
    let cookies = cookie_values(req.headers())
        .filter(|pair| {
            pair.split_once('=')
                .is_some_and(|(k, _)| !k.starts_with(COOKIE_PREFIX))
        })
        .collect::<Vec<_>>()
        .join("; ");
    let path = req
        .uri()
        .path_and_query()
        .context("Missing path")?
        .as_str()
        .parse::<Uri>()?;
    *req.uri_mut() = path;
    *req.version_mut() = axum::http::Version::HTTP_11;
    let headers = req.headers_mut();
    strip_hop(headers);
    headers.insert(HOST, authority.parse()?);
    headers.remove(COOKIE_HEADER);
    if !cookies.is_empty() {
        headers.insert(COOKIE_HEADER, cookies.parse()?);
    }
    if headers.contains_key(ORIGIN) {
        headers.insert(ORIGIN, format!("http://{authority}").parse()?);
    }
    if websocket {
        upgrade(headers)
    }
    let tcp: Box<dyn Channel> = if let Some(host) = &preview.host {
        let peer = preview.app.peers.get(host).context("Device removed")?;
        Box::new(
            preview
                .app
                .peers
                .open_stream(
                    &peer,
                    &format!("/v1/tasks/{}/preview-stream/{port}", preview.task),
                )
                .await?,
        )
    } else {
        Box::new(connect_local(port).await?)
    };
    let mut closing = preview.closed.clone();
    let (mut sender, conn) = http1::handshake(TokioIo::new(tcp)).await?;
    tokio::spawn(async move {
        tokio::select! {_=conn.with_upgrades()=>{},_=closing.changed()=>{}}
    });
    let mut res = sender.send_request(req).await?;
    let switching = res.status() == StatusCode::SWITCHING_PROTOCOLS;
    if switching {
        let client = client_upgrade.context("Unexpected upstream upgrade")?;
        let server = hyper::upgrade::on(&mut res);
        let mut closing = preview.closed.clone();
        tokio::spawn(async move {
            if let Ok((a, b)) = tokio::try_join!(client, server) {
                let (mut a, mut b) = (TokioIo::new(a), TokioIo::new(b));
                tokio::select! {_=tokio::io::copy_bidirectional(&mut a,&mut b)=>{},_=closing.changed()=>{}}
            }
        });
    }
    let headers = res.headers_mut();
    strip_hop(headers);
    if switching {
        upgrade(headers)
    }
    let cookies: Vec<_> = headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .filter_map(|s| {
            let mut parts = s.split(';');
            let first = parts.next()?.trim();
            if first.split_once('=')?.0.starts_with(COOKIE_PREFIX) {
                return None;
            }
            let value = std::iter::once(first)
                .chain(parts.map(str::trim).filter(|s| {
                    !s.split_once('=')
                        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("domain"))
                }))
                .collect::<Vec<_>>()
                .join("; ");
            HeaderValue::from_str(&value).ok()
        })
        .collect();
    headers.remove(SET_COOKIE);
    for cookie in cookies {
        headers.append(SET_COOKIE, cookie);
    }
    if let Some(url) = headers
        .get(LOCATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| url::Url::parse(s).ok())
    {
        if url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
            && url.port_or_known_default() == Some(port)
        {
            headers.insert(
                LOCATION,
                format!(
                    "http://{}{}",
                    preview.authority,
                    &url[url::Position::BeforePath..]
                )
                .parse()?,
            );
        }
    }
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(res.map(Body::new))
}
