//! Per-executor display probes. Task execution and authentication never consult these snapshots.
use super::AgentKind;
use anyhow::Result;
use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;

#[derive(PartialEq, Eq, Hash)]
pub(crate) enum Probe {
    Installation,
    Versions,
    Account(String),
}
type Entry = Arc<tokio::sync::Mutex<Option<(Instant, Value)>>>;
#[derive(Default)]
pub(crate) struct Probes(Mutex<HashMap<(&'static str, Probe), Entry>>);

impl Probes {
    pub(crate) fn invalidate(&self, agent: AgentKind) {
        self.0
            .lock()
            .unwrap()
            .retain(|(name, _), _| *name != agent.name());
    }
    pub(crate) fn remove(&self, agent: AgentKind, probe: Probe) {
        self.0.lock().unwrap().remove(&(agent.name(), probe));
    }
    pub(crate) async fn read(
        &self,
        agent: AgentKind,
        probe: Probe,
        cached: bool,
        load: impl Future<Output = Result<Value>>,
    ) -> Result<Value> {
        let ttl = match probe {
            Probe::Installation => 60,
            Probe::Account(_) => 30,
            Probe::Versions => 1800,
        };
        let installation = probe == Probe::Installation;
        let account = matches!(probe, Probe::Account(_));
        let entry = self
            .0
            .lock()
            .unwrap()
            .entry((agent.name(), probe))
            .or_default()
            .clone();
        let mut snapshot = entry.lock().await;
        if let Some((_, row)) = snapshot
            .as_ref()
            .filter(|(at, _)| cached && at.elapsed() < Duration::from_secs(ttl))
        {
            return Ok(row.clone());
        }
        let value = match load.await {
            Ok(value) => value,
            Err(error) if account => {
                // Keep the display only. Never refresh its age or infer a login
                // from a failed probe. A successful logout replaces it below.
                let Some((_, saved)) = snapshot.as_ref() else {
                    return Err(error);
                };
                let mut cached = saved.clone();
                cached["stale"] = Value::Bool(true);
                return Ok(cached);
            }
            Err(error) => return Err(error),
        };
        if installation && snapshot.as_ref().is_some_and(|(_, old)| *old != value) {
            self.remove(agent, Probe::Versions);
        }
        if value["error"].is_null() && value["operation"]["status"] != "running" {
            *snapshot = Some((Instant::now(), value.clone()));
        } else {
            *snapshot = None;
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use AgentKind::Codex;

    #[tokio::test(start_paused = true)]
    async fn concurrent_readers_share_a_probe_and_refresh_replaces_it() -> Result<()> {
        let cache = Probes::default();
        let read = |cached, n| {
            cache.read(Codex, Probe::Installation, cached, async move {
                tokio::task::yield_now().await;
                Ok(json!(n))
            })
        };
        let (a, b) = tokio::join!(biased; read(true, 1), read(true, 2));
        assert_eq!(a?, b?);
        assert_eq!(read(false, 3).await?, 3);
        assert_eq!(read(true, 4).await?, 3);
        tokio::time::advance(Duration::from_secs(60)).await;
        assert_eq!(read(true, 5).await?, 5);
        cache.invalidate(Codex);
        assert_eq!(read(true, 6).await?, 6);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn accounts_are_independent_and_changed_installations_expire_versions() -> Result<()> {
        let cache = Probes::default();
        let read = |probe, n| cache.read(Codex, probe, true, async move { Ok(json!(n)) });
        let account = || Probe::Account("work".into());
        read(account(), 1).await?;
        read(Probe::Installation, 1).await?;
        read(Probe::Versions, 1).await?;
        assert_eq!(read(Probe::Account("home".into()), 2).await?, 2);
        tokio::time::advance(Duration::from_secs(30)).await;
        assert_eq!(read(account(), 3).await?, 3);
        assert_eq!(read(Probe::Installation, 3).await?, 1);
        tokio::time::advance(Duration::from_secs(30)).await;
        assert_eq!(read(Probe::Versions, 3).await?, 1);
        assert_eq!(read(Probe::Installation, 4).await?, 4);
        assert_eq!(read(Probe::Versions, 4).await?, 4);
        tokio::time::advance(Duration::from_secs(1800)).await;
        assert_eq!(read(Probe::Versions, 5).await?, 5);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn account_timeouts_keep_the_display_until_a_confirmed_logout() -> Result<()> {
        let cache = Probes::default();
        let read = |value| {
            cache.read(
                Codex,
                Probe::Account("work".into()),
                true,
                async move { value },
            )
        };
        let fail = || Err(anyhow::anyhow!("timeout"));
        assert!(read(fail()).await.is_err());
        let signed_in = json!({"ready":true,"plan":"Plus"});
        assert_eq!(read(Ok(signed_in.clone())).await?, signed_in);
        tokio::time::advance(Duration::from_secs(31)).await;
        for _ in 0..2 {
            assert_eq!(
                read(fail()).await?,
                json!({"ready":true,"plan":"Plus","stale":true})
            );
        }
        assert_eq!(
            read(Ok(json!({"ready":false}))).await?,
            json!({"ready":false})
        );
        cache.invalidate(Codex);
        assert!(read(fail()).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn errors_and_live_jobs_are_never_reused() -> Result<()> {
        let cache = Probes::default();
        for row in [
            json!({"error":"timeout"}),
            json!({"operation":{"status":"running"}}),
            json!({"installed":true}),
        ] {
            let result = cache
                .read(Codex, Probe::Installation, true, async { Ok(row.clone()) })
                .await?;
            assert_eq!(result, row);
        }
        Ok(())
    }
}
