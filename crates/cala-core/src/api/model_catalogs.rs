//! All clients of an execution host share discovery for each Agent and connection.
use super::{ApiError, ApiResult, App, Json, StatusCode};
use crate::agents::AgentKind;
use std::{
    collections::HashSet,
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::watch;

const REFRESH: Duration = Duration::from_secs(300);
const MAX_CATALOGS: usize = 32;
type Key = (&'static str, String);
struct Catalog {
    reader: watch::Receiver<Option<ApiResult>>,
    requested: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct ModelCatalogs(Mutex<hashlink::LinkedHashMap<Key, Catalog>>);

impl ModelCatalogs {
    // Use the same model metadata as the launcher. Don't spawn a second native
    // CLI just to size a background prompt when discovery hasn't run yet.
    pub(crate) async fn context_window(
        &self,
        app: &Arc<App>,
        agent: AgentKind,
        id: &str,
        model: Option<&str>,
    ) -> Option<usize> {
        let window = |page: &serde_json::Value| {
            let row = page["models"].as_array()?.iter().find(|row| match model {
                Some(name) => row["id"] == name,
                None => row["is_default"] == true,
            })?;
            let limit = ["context_window", "max_input_tokens"]
                .iter()
                .filter_map(|key| row[*key].as_u64())
                .min()?;
            usize::try_from(limit).ok().filter(|n| *n > 0)
        };
        if !crate::model_providers::native(id) {
            return window(&self.get(app, agent, id.to_owned()).await.ok()?.0);
        }
        let catalogs = self.0.lock().unwrap();
        let snapshot = catalogs
            .get(&(agent.name(), id.to_owned()))?
            .reader
            .borrow();
        window(&snapshot.as_ref()?.as_ref().ok()?.0)
    }

    pub(crate) async fn get(&self, app: &Arc<App>, agent: AgentKind, id: String) -> ApiResult {
        let host = Arc::downgrade(app);
        let connection = id.clone();
        let mut catalog = self
            .read((agent.name(), id.clone()), move || {
                let app = host.upgrade();
                let id = connection.clone();
                async move {
                    let app = app.ok_or_else(|| {
                        ApiError(StatusCode::SERVICE_UNAVAILABLE, "Core stopped".into())
                    })?;
                    discover(&app, agent, &id).await
                }
            })
            .await?;
        if !crate::model_providers::native(&id) {
            // Apply after cloning the shared catalog so a successful turn shows up immediately.
            let c = app.db.0.lock().unwrap();
            prioritize_verified(&c, &id, agent, &mut catalog.0)?;
        }
        Ok(catalog)
    }

    async fn read<F, Fut>(&self, key: Key, load: F) -> ApiResult
    where
        F: Fn() -> Fut + Send + 'static,
        Fut: Future<Output = ApiResult> + Send + 'static,
    {
        let mut reader = {
            let mut entries = self.0.lock().unwrap();
            // A closed sender means the cold read failed or had no usable models.
            if let Some(catalog) = entries
                .to_back(&key)
                .filter(|c| c.reader.has_changed().is_ok())
            {
                catalog.requested.store(true, Ordering::Relaxed);
                catalog.reader.clone()
            } else {
                let (writer, reader) = watch::channel(None);
                let api = !crate::model_providers::native(&key.1);
                let requested = Arc::new(AtomicBool::new(true));
                entries.insert(
                    key,
                    Catalog {
                        reader: reader.clone(),
                        requested: requested.clone(),
                    },
                );
                if entries.len() > MAX_CATALOGS {
                    entries.pop_front();
                }
                tokio::spawn(refresh(writer, load, api, requested));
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
            .retain_with_order(|(name, _), _| *name != agent.name());
    }

    pub(super) fn invalidate_provider(&self, id: &str) {
        self.0
            .lock()
            .unwrap()
            .retain_with_order(|(_, provider), _| provider != id);
    }
}

// Dropping the last reader stops the worker, including during a slow refresh.
async fn refresh<F: Future<Output = ApiResult>>(
    writer: watch::Sender<Option<ApiResult>>,
    load: impl Fn() -> F,
    api: bool,
    requested: Arc<AtomicBool>,
) {
    loop {
        let result = tokio::select! {
            _ = writer.closed() => return,
            result = load() => result,
        };
        let available = result.as_ref().is_ok_and(|Json(data)| {
            data["status"] == "available"
                && data["models"]
                    .as_array()
                    .is_some_and(|v| api || !v.is_empty())
        });
        if available {
            writer.send_replace(Some(result));
        } else if let Err(ApiError(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN, message)) =
            result
        {
            // A gateway credential failure must not invalidate the client's pairing with Core.
            writer.send_replace(Some(Err(ApiError(StatusCode::BAD_GATEWAY, message))));
            return;
        } else if writer.borrow().is_none() {
            // Keep the last list on transient errors, never after access is revoked.
            writer.send_replace(Some(result));
            return;
        }
        tokio::select! {
            _ = writer.closed() => return,
            _ = tokio::time::sleep(REFRESH) => {}
        }
        // Keep frequently used catalogs warm. Once an interval has passed
        // without a reader, stop launching providers until the next visit.
        if !requested.swap(false, Ordering::Relaxed) {
            return;
        }
    }
}

fn prioritize_verified(
    c: &rusqlite::Connection,
    id: &str,
    agent: AgentKind,
    data: &mut serde_json::Value,
) -> anyhow::Result<()> {
    let mut query =
        c.prepare_cached("SELECT model FROM model_successes WHERE connection_id=? AND agent=?")?;
    let successes = query
        .query_map([id, agent.name()], |row| row.get(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    if !successes.is_empty() {
        if let Some(models) = data["models"].as_array_mut() {
            for model in models.iter_mut() {
                if model["id"]
                    .as_str()
                    .is_some_and(|id| successes.contains(id))
                {
                    model["verified"] = true.into();
                }
            }
            models.sort_by_key(|m| m["verified"] != true);
        }
    }
    Ok(())
}

async fn discover(app: &App, provider: AgentKind, id: &str) -> ApiResult {
    let Json(mut catalog) = discover_models(app, provider, id).await?;
    if provider == AgentKind::Codex {
        crate::model_providers::codex::describe_windows(
            &mut catalog,
            crate::model_providers::native(id),
        )
        .await;
    }
    Ok(Json(catalog))
}

async fn discover_models(app: &App, provider: AgentKind, id: &str) -> ApiResult {
    if let Some(s) = crate::subscriptions::pool(id) {
        let catalog = crate::agents::accounts::pool_catalog(app, s).await?;
        return Ok(Json(catalog));
    }
    if !crate::model_providers::native(id) {
        let service = crate::model_providers::Service::load(app, id, provider)?;
        let mut catalog = service.models(&app.db).await.map_err(|e| {
            let status = e
                .downcast_ref::<reqwest::Error>()
                .and_then(|e| e.status())
                .filter(|s| matches!(*s, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN))
                .unwrap_or(StatusCode::BAD_GATEWAY);
            ApiError(status, e.to_string())
        })?;
        // Preserve the exact wire ID, even when a router namespaces the same model.
        for item in catalog["models"].as_array_mut().into_iter().flatten() {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            let key = match provider {
                AgentKind::Codex => id.strip_prefix("openai/").filter(|v| v.starts_with("gpt-")),
                AgentKind::Claude => id
                    .strip_prefix("anthropic/")
                    .filter(|v| v.starts_with("claude-")),
                _ => None,
            };
            if let Some(key) = key {
                item["match_id"] = if provider == AgentKind::Claude {
                    key.replace('.', "-")
                } else {
                    key.to_owned()
                }
                .into();
            }
        }
        return Ok(Json(catalog));
    }
    let env = if let Some((source, account)) = crate::subscriptions::pinned(id) {
        (source.env)(app, account)
    } else {
        Vec::new()
    };
    let catalog = tokio::time::timeout(
        provider.catalog_timeout(),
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

    #[test]
    fn success_is_scoped_and_cannot_restore_a_removed_model() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path()).unwrap();
        let c = db.0.lock().unwrap();
        c.execute_batch("INSERT INTO model_connections VALUES('a','A','openrouter',''),('b','B','openrouter','');
            INSERT INTO model_successes VALUES('a','codex','last'),('a','codex','gone'),('a','claude','second'),('b','codex','first');").unwrap();
        let mut data = json!({"models":[{"id":"first"},{"id":"second"},{"id":"last"}]});
        prioritize_verified(&c, "a", AgentKind::Codex, &mut data).unwrap();
        assert_eq!(
            data["models"],
            json!([{"id":"last","verified":true},{"id":"first"},{"id":"second"}])
        );
    }

    #[tokio::test(start_paused = true)]
    async fn api_refresh_drops_stale_models_on_empty_lists_and_revocation() {
        let cache = ModelCatalogs::default();
        let key = ("codex", "api".to_owned());
        let calls = Arc::new(AtomicUsize::new(0));
        let read = || {
            let calls = calls.clone();
            cache.read(key.clone(), move || {
                let n = calls.fetch_add(1, SeqCst);
                async move {
                    match n {
                        0 | 2 => catalog("one"),
                        1 => Ok(Json(json!({"status":"available","models":[]}))),
                        3 => Err(ApiError(StatusCode::FORBIDDEN, "denied".into())),
                        _ => catalog("two"),
                    }
                }
            })
        };
        for expected in [1, 0, 1] {
            assert_eq!(
                read().await.unwrap().0["models"].as_array().unwrap().len(),
                expected
            );
            tokio::time::advance(REFRESH).await;
            tokio::task::yield_now().await;
        }
        assert_eq!(read().await.unwrap().0["models"][0]["id"], "two");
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

    #[tokio::test(start_paused = true)]
    async fn idle_catalogs_stop_discovery_and_eviction_spares_recent_readers() {
        let cache = ModelCatalogs::default();
        let calls = Arc::new(AtomicUsize::new(0));
        let read = |id: usize| {
            let calls = calls.clone();
            cache.read(("codex", format!("provider-{id}")), move || {
                calls.fetch_add(1, SeqCst);
                async { catalog("first") }
            })
        };
        for i in 0..MAX_CATALOGS {
            let _ = read(i).await.unwrap();
        }
        let _ = read(0).await.unwrap();
        let _ = read(MAX_CATALOGS).await.unwrap();
        {
            let entries = cache.0.lock().unwrap();
            assert_eq!(entries.len(), MAX_CATALOGS);
            assert!(entries.contains_key(&("codex", "provider-0".into())));
            assert!(!entries.contains_key(&("codex", "provider-1".into())));
        }
        tokio::task::yield_now().await;
        for _ in 0..3 {
            tokio::time::advance(REFRESH).await;
            tokio::task::yield_now().await;
            assert_eq!(calls.load(SeqCst), 2 * MAX_CATALOGS + 1);
        }
        let _ = read(0).await.unwrap();
        assert_eq!(calls.load(SeqCst), 2 * MAX_CATALOGS + 2);
    }

    #[tokio::test]
    async fn cold_errors_retry_and_catalogs_are_isolated_by_agent_and_provider() {
        let cache = ModelCatalogs::default();
        let key = ("codex", "native-codex".to_owned());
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
