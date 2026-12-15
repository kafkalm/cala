//! All clients of an execution host share discovery for each Agent and connection.
use super::{ApiError, ApiResult, App, Json, StatusCode};
use crate::agents::AgentKind;
use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;

const REFRESH: Duration = Duration::from_secs(300);
type Key = (&'static str, String);
type Catalog = watch::Receiver<Option<ApiResult>>;

#[derive(Default)]
pub(crate) struct ModelCatalogs(Mutex<HashMap<Key, Catalog>>);

impl ModelCatalogs {
    pub(super) async fn get(&self, app: &Arc<App>, agent: AgentKind, id: String) -> ApiResult {
        let host = Arc::downgrade(app);
        self.read((agent.name(), id.clone()), move || {
            let app = host.upgrade();
            let id = id.clone();
            async move {
                let app = app.ok_or_else(|| {
                    ApiError(StatusCode::SERVICE_UNAVAILABLE, "Core stopped".into())
                })?;
                discover(&app, agent, &id).await
            }
        })
        .await
    }

    async fn read<F, Fut>(&self, key: Key, load: F) -> ApiResult
    where
        F: Fn() -> Fut + Send + 'static,
        Fut: Future<Output = ApiResult> + Send + 'static,
    {
        let mut reader = {
            let mut entries = self.0.lock().unwrap();
            // A closed sender means the cold read failed or had no usable models.
            if let Some(reader) = entries.get(&key).filter(|r| r.has_changed().is_ok()) {
                reader.clone()
            } else {
                let (writer, reader) = watch::channel(None);
                entries.insert(key, reader.clone());
                tokio::spawn(refresh(writer, load));
                reader
            }
        };
        let snapshot = reader.wait_for(Option::is_some).await.map_err(|_| {
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "Model discovery stopped".into(),
            )
        })?;
        snapshot.as_ref().unwrap().clone()
    }

    pub(crate) fn invalidate_agent(&self, agent: AgentKind) {
        self.0
            .lock()
            .unwrap()
            .retain(|(name, _), _| *name != agent.name());
    }

    pub(super) fn invalidate_provider(&self, id: &str) {
        self.0
            .lock()
            .unwrap()
            .retain(|(_, provider), _| provider != id);
    }
}

// Dropping the last reader stops the worker, including during a slow refresh.
async fn refresh<F: Future<Output = ApiResult>>(
    writer: watch::Sender<Option<ApiResult>>,
    load: impl Fn() -> F,
) {
    loop {
        let result = tokio::select! {
            _ = writer.closed() => return,
            result = load() => result,
        };
        let available = result.as_ref().is_ok_and(|Json(data)| {
            data["status"] == "available"
                && data["models"].as_array().is_some_and(|v| !v.is_empty())
        });
        if available {
            writer.send_replace(Some(result));
        } else if writer.borrow().is_none() {
            // Only a cold read surfaces the error. A failed refresh keeps the last good list.
            writer.send_replace(Some(result));
            return;
        }
        tokio::select! {
            _ = writer.closed() => return,
            _ = tokio::time::sleep(REFRESH) => {}
        }
    }
}

async fn discover(app: &App, provider: AgentKind, id: &str) -> ApiResult {
    if let Some(s) = crate::subscriptions::pool(id) {
        let catalog = crate::agents::accounts::first_available(app, s.id, None, None)
            .await?
            .1;
        return Ok(Json(catalog));
    }
    if !crate::model_providers::native(id) {
        let service = crate::model_providers::Service::load(app, id, provider)?;
        return Ok(Json(
            service
                .models(provider, &app.data, id)
                .await
                .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?,
        ));
    }
    let env = if let Some((source, account)) = crate::subscriptions::pinned(id) {
        (source.env)(app, account)
    } else {
        Vec::new()
    };
    let catalog = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        crate::agents::models::list_with_env(provider, &app.data, &env, false),
    )
    .await;
    let catalog = catalog
        .map_err(|_| {
            ApiError(
                StatusCode::GATEWAY_TIMEOUT,
                "Model discovery timed out".into(),
            )
        })?
        .map_err(|e| {
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Model discovery unavailable: {e}"),
            )
        })?;
    Ok(Json(catalog))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    fn catalog(id: &str) -> ApiResult {
        Ok(Json(json!({"status":"available","models":[{"id":id}]})))
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_readers_share_discovery_and_refresh_in_the_background() {
        let cache = ModelCatalogs::default();
        let key = ("codex", "chatgpt-pool".to_owned());
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let load = move || {
            let n = count.fetch_add(1, SeqCst);
            async move {
                tokio::time::sleep(Duration::from_secs(1)).await;
                match n {
                    0 => catalog("first"),
                    1 => Err(ApiError(StatusCode::BAD_GATEWAY, "offline".into())),
                    2 => Ok(Json(json!({"status":"available","models":[]}))),
                    _ => catalog("next"),
                }
            }
        };
        let read = || cache.read(key.clone(), load.clone());
        let (a, b) = tokio::join!(read(), read());
        assert_eq!(a.unwrap().0, b.unwrap().0);
        assert_eq!(calls.load(SeqCst), 1);
        for expected in ["first", "first", "next"] {
            tokio::time::advance(REFRESH).await;
            tokio::task::yield_now().await;
            let start = tokio::time::Instant::now();
            assert_eq!(read().await.unwrap().0["models"][0]["id"], "first");
            assert_eq!(start, tokio::time::Instant::now());
            tokio::time::advance(Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
            assert_eq!(read().await.unwrap().0["models"][0]["id"], expected);
        }
        assert_eq!(calls.load(SeqCst), 4);
        cache.invalidate_provider("chatgpt-pool");
        tokio::task::yield_now().await;
        tokio::time::advance(REFRESH).await;
        tokio::task::yield_now().await;
        assert_eq!(calls.load(SeqCst), 4);
    }

    #[tokio::test]
    async fn cold_errors_retry_and_catalogs_are_isolated_by_agent_and_provider() {
        let cache = ModelCatalogs::default();
        let key = ("codex", "api".to_owned());
        let failed = cache
            .read(key.clone(), || async {
                Err(ApiError(StatusCode::BAD_GATEWAY, "offline".into()))
            })
            .await;
        assert_eq!(failed.unwrap_err().0, StatusCode::BAD_GATEWAY);
        for (agent, provider, id) in [
            ("codex", "api", "a"),
            ("pi", "api", "b"),
            ("codex", "chatgpt-pool", "c"),
        ] {
            let result = cache
                .read(
                    (agent, provider.to_owned()),
                    move || async move { catalog(id) },
                )
                .await
                .unwrap();
            assert_eq!(result.0["models"][0]["id"], id);
        }
        cache.invalidate_agent(AgentKind::Codex);
        assert_eq!(
            cache.read(key, || async { catalog("d") }).await.unwrap().0["models"][0]["id"],
            "d"
        );
        assert_eq!(
            cache
                .read(("pi", "api".into()), || async { catalog("e") })
                .await
                .unwrap()
                .0["models"][0]["id"],
            "b"
        );
    }
}
