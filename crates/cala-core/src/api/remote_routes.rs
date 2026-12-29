//! Host-only route settings. The control socket we test is the one we keep.
use super::*;
use crate::{relay, remote};
use futures_util::StreamExt;
use std::time::Duration;
use tokio::time::timeout;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Https,
    Relay,
}

impl Kind {
    fn managed(self) -> bool {
        match self {
            Self::Https => std::env::var_os("CALA_REMOTE_URL").is_some(),
            Self::Relay => {
                std::env::var_os("CALA_RELAY_URL").is_some()
                    || std::env::var_os("CALA_RELAY_HOST_KEY").is_some()
            }
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Settings {
    url: String,
    key: Option<String>,
}

fn database_url(app: &App) -> Result<Option<String>, ApiError> {
    app.db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT remote_url FROM pairing_host WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(pairing::db_error)
}

pub(super) async fn list(State(app): State<Arc<App>>) -> ApiResult {
    let https = database_url(&app)?.or_else(|| app.remote.https.lock().unwrap().clone());
    let relay = app.remote.relay();
    Ok(Json(json!({
        "https": https.map(|url| json!({"url":url, "managed": Kind::Https.managed()})),
        "relay": relay.map(|host| json!({
            "url":host.offer.origin.origin().ascii_serialization(),
            "managed":Kind::Relay.managed() || host.binding().is_some(),
            "connected":host.connected(),
        }))
    })))
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    Path(kind): Path<Kind>,
    Json(settings): Json<Settings>,
) -> ApiResult {
    update(app, kind, Some(settings)).await
}

pub(super) async fn remove(State(app): State<Arc<App>>, Path(kind): Path<Kind>) -> ApiResult {
    update(app, kind, None).await
}

fn unreachable() -> ApiError {
    ApiError(StatusCode::BAD_GATEWAY, "Route is unreachable".into())
}
fn invalid_key() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Relay key rejected".into())
}
fn invalid_address() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid route address".into())
}
fn cannot_save(_: impl Into<anyhow::Error>) -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Cannot save route".into(),
    )
}

async fn update(app: Arc<App>, kind: Kind, settings: Option<Settings>) -> ApiResult {
    if kind.managed() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Route managed by environment".into(),
        ));
    }
    let _lock = pair_code::GENERATE.lock().await;
    let changed = match kind {
        Kind::Https => set_https(&app, settings).await?,
        Kind::Relay => set_relay(&app, settings).await?,
    };
    if changed {
        routes_changed(&app).await?;
    }
    list(State(app)).await
}

async fn routes_changed(app: &App) -> Result<(), ApiError> {
    app.refresh_keep_awake().map_err(pairing::db_error)?;
    pair_code::invalidate(app).await
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

async fn set_https(app: &App, input: Option<Settings>) -> Result<bool, ApiError> {
    let next = if let Some(settings) = input {
        let origin = crate::peers::origin(&settings.url, true).map_err(|_| invalid_address())?;
        let probe = async {
            let mut socket = relay::open(&origin, "/v1/pairing/channel?probe=true", None)
                .await
                .ok()?;
            let message = socket.next().await?.ok()?;
            let _ = socket.close(None).await;
            message.into_text().ok()
        };
        let id = timeout(PROBE_TIMEOUT, probe)
            .await
            .ok()
            .flatten()
            .ok_or_else(unreachable)?;
        if id.as_str() != peers::own_host(app)? {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Wrong Cala host".into()));
        }
        Some(origin.origin().ascii_serialization())
    } else {
        None
    };

    // Older versions persisted an explicit override via PUT /pairing/endpoints.
    if let Some(previous) = database_url(app)? {
        if next.as_ref() == Some(&previous) {
            return Ok(false);
        }
        app.db
            .0
            .lock()
            .unwrap()
            .execute(
                "UPDATE pairing_host SET remote_url=?1 WHERE singleton=1",
                [&next],
            )
            .map_err(pairing::db_error)?;
    } else {
        let mut current = app.remote.https.lock().unwrap();
        if next == *current {
            return Ok(false);
        }
        remote::write(&app.data, &[("CALA_REMOTE_URL", next.as_deref())]).map_err(cannot_save)?;
        *current = next;
    }
    Ok(true)
}

async fn set_relay(app: &App, input: Option<Settings>) -> Result<bool, ApiError> {
    let previous = app.remote.relay();
    if previous.as_ref().is_some_and(|h| h.binding().is_some()) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Disconnect Cala Cloud first".into(),
        ));
    }
    let Some(settings) = input else {
        if previous.is_none() {
            return Ok(false);
        }
        remote::write(
            &app.data,
            &[("CALA_RELAY_URL", None), ("CALA_RELAY_HOST_KEY", None)],
        )
        .map_err(cannot_save)?;
        app.remote.set_relay(None);
        return Ok(true);
    };
    let origin = crate::peers::origin(&settings.url, false).map_err(|_| invalid_address())?;
    if origin.scheme() != "https" && !crate::peers::is_loopback(&origin) {
        return Err(invalid_address());
    }
    // A saved key must never be sent to a different address.
    let same = previous.filter(|host| host.offer.origin == origin);
    let key = settings
        .key
        .or_else(|| same.as_ref()?.key().map(String::from))
        .ok_or_else(invalid_key)?;
    if key.len() < 32 || key.contains(['\n', '\r']) {
        return Err(invalid_key());
    }
    let changed = same.as_ref().is_none_or(|host| host.key() != Some(&key));
    if !changed && same.is_some_and(|host| host.connected()) {
        return Ok(false);
    }
    let socket = timeout(PROBE_TIMEOUT, relay::open(&origin, "/control", Some(&key)))
        .await
        .map_err(|_| unreachable())?
        .map_err(
            |e| match e.downcast_ref::<tokio_tungstenite::tungstenite::Error>() {
                Some(tokio_tungstenite::tungstenite::Error::Http(response))
                    if matches!(response.status().as_u16(), 401 | 403) =>
                {
                    invalid_key()
                }
                _ => unreachable(),
            },
        )?;
    let identity = match app.remote.identity.get() {
        Some(identity) => identity.clone(),
        None => relay::Identity::load(&app.data).map_err(cannot_save)?,
    };
    let host = relay::Host::new(identity.clone(), origin, key).map_err(|_| invalid_key())?;
    if changed {
        let url = host.offer.origin.origin().ascii_serialization();
        remote::write(
            &app.data,
            &[
                ("CALA_RELAY_URL", Some(&url)),
                ("CALA_RELAY_HOST_KEY", host.key()),
            ],
        )
        .map_err(cannot_save)?;
    }
    app.remote.identity.get_or_init(|| identity);
    app.remote.set_relay(Some((
        host,
        relay::Control {
            socket,
            lease: None,
        },
    )));
    Ok(changed)
}

#[derive(Deserialize)]
pub(super) struct Enrollment {
    url: String,
    account_key: String,
}

pub(super) async fn cloud_status(State(app): State<Arc<App>>) -> ApiResult {
    if let Some(host) = app.remote.relay() {
        if let Some(binding) = host.binding() {
            return Ok(Json(json!({
                "enabled": true,
                "connected": host.connected(),
                "url": binding.url.origin().ascii_serialization(),
                "relay_url": binding.relay_url.origin().ascii_serialization(),
                "route": binding.route,
            })));
        }
    }
    Ok(Json(json!({"enabled":false})))
}

pub(super) async fn connect_cloud(
    State(app): State<Arc<App>>,
    Json(input): Json<Enrollment>,
) -> ApiResult {
    let url = relay::cloud::origin(&input.url).map_err(|_| invalid_address())?;
    let _lock = pair_code::GENERATE.lock().await;
    if Kind::Relay.managed() || app.remote.relay().is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "A Relay route is already configured".into(),
        ));
    }
    let binding = relay::cloud::Binding::enroll(url, &input.account_key, &pair_code::device_name())
        .await
        .map_err(|error| {
            match error
                .downcast_ref::<reqwest::Error>()
                .and_then(|e| e.status())
            {
                Some(StatusCode::UNAUTHORIZED) => {
                    ApiError(StatusCode::UNAUTHORIZED, "Invalid Cala account key".into())
                }
                Some(StatusCode::FORBIDDEN) => {
                    ApiError(StatusCode::FORBIDDEN, "Cala account expired".into())
                }
                Some(StatusCode::CONFLICT) => {
                    ApiError(StatusCode::CONFLICT, "No free host slots".into())
                }
                Some(StatusCode::SERVICE_UNAVAILABLE) => ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "No Relay capacity available".into(),
                ),
                _ => ApiError(
                    StatusCode::BAD_GATEWAY,
                    "Cannot register host with Cala Cloud".into(),
                ),
            }
        })?;
    let binding = Arc::new(binding);
    let setup = async {
        let identity = match app.remote.identity.get() {
            Some(identity) => identity.clone(),
            None => relay::Identity::load(&app.data).map_err(cannot_save)?,
        };
        let host = relay::Host::hosted(identity.clone(), binding.clone())
            .map_err(|_| invalid_address())?;
        let socket = timeout(PROBE_TIMEOUT, host.control())
            .await
            .map_err(|_| unreachable())?
            .map_err(|_| unreachable())?;
        let data = serde_json::to_string(binding.as_ref()).map_err(cannot_save)?;
        remote::write(&app.data, &[("CALA_CLOUD_HOST", Some(&data))]).map_err(cannot_save)?;
        app.remote.identity.get_or_init(|| identity);
        app.remote.set_relay(Some((host, socket)));
        Ok::<_, ApiError>(())
    }
    .await;
    if let Err(error) = setup {
        let _ = binding.release().await;
        return Err(error);
    }
    routes_changed(&app).await?;
    cloud_status(State(app)).await
}

pub(super) async fn disconnect_cloud(State(app): State<Arc<App>>) -> ApiResult {
    let _lock = pair_code::GENERATE.lock().await;
    if let Some(host) = app.remote.relay() {
        if let Some(binding) = host.binding() {
            binding.release().await.map_err(|_| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    "Cannot release Cala Cloud host".into(),
                )
            })?;
            remote::write(&app.data, &[("CALA_CLOUD_HOST", None)]).map_err(cannot_save)?;
            app.remote.set_relay(None);
            routes_changed(&app).await?;
        }
    }
    cloud_status(State(app)).await
}
