//! Account rotation happens before a successful response is exposed to an Agent.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
pub(super) struct Account {
    pub id: String,
    pub models: Vec<String>,
    pub provider: Box<dyn Provider>,
}
pub(super) struct Pool {
    pub accounts: Vec<Account>,
    pub current: tokio::sync::Mutex<usize>,
    pub auto_switch: Box<dyn Fn() -> Result<bool> + Send + Sync>,
    pub waiting: Arc<AtomicBool>,
    pub observe: Box<dyn Fn(Value) -> Result<()> + Send + Sync>,
}
struct Waiting<'a>(&'a AtomicBool);
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}
impl Provider for Pool {
    fn request<'a>(
        &'a self,
        client: &'a reqwest::Client,
        headers: HeaderMap,
        body: Bytes,
    ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>> {
        Box::pin(async move {
            let mut current = self.current.lock().await;
            let model = serde_json::from_slice::<Value>(&body)?["model"]
                .as_str()
                .unwrap_or_default()
                .to_owned();

            loop {
                let count = if (self.auto_switch)()? {
                    self.accounts.len()
                } else {
                    1
                };
                let mut retry_after = None::<std::time::Duration>;
                let mut rejected = None;
                for offset in 0..count {
                    if offset > 0 && !(self.auto_switch)()? {
                        break;
                    }
                    let index = (*current + offset) % self.accounts.len();
                    let account = &self.accounts[index];
                    if !account.models.iter().any(|m| m == &model) {
                        continue;
                    }
                    let response = account
                        .provider
                        .request(client, headers.clone(), body.clone())
                        .await?;
                    if response.status() != StatusCode::TOO_MANY_REQUESTS {
                        if index != *current && response.status().is_success() {
                            (self.observe)(
                                json!({"account":account.id,"previous_account":self.accounts[*current].id,"reason":"rate_limit"}),
                            )?;
                            *current = index;
                        }
                        return Ok(response);
                    }
                    if let Some(seconds) = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok())
                    {
                        let delay = std::time::Duration::from_secs(seconds.max(1));
                        retry_after = Some(retry_after.map_or(delay, |old| old.min(delay)));
                    }
                    rejected = Some(response);
                }
                if let Some(delay) = retry_after {
                    if !(self.auto_switch)()? {
                        return rejected.context("No compatible account has available quota");
                    }
                    (self.observe)(
                        json!({"retry_at":chrono::Utc::now().timestamp()+delay.as_secs() as i64}),
                    )?;
                    self.waiting.store(true, Ordering::Relaxed);
                    let guard = Waiting(&self.waiting);
                    let wake = tokio::time::Instant::now() + delay;
                    loop {
                        tokio::time::sleep_until(wake.min(
                            tokio::time::Instant::now() + std::time::Duration::from_millis(250),
                        ))
                        .await;
                        if !(self.auto_switch)()? {
                            return rejected.context("Automatic account switching disabled");
                        }
                        if tokio::time::Instant::now() >= wake {
                            break;
                        }
                    }
                    drop(guard);
                    (self.observe)(json!({"resumed":true}))?;
                } else {
                    return rejected.context("No compatible account has available quota");
                }
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Mock {
        status: u16,
        calls: Arc<std::sync::Mutex<Vec<String>>>,
        id: String,
    }
    impl Provider for Mock {
        fn request<'a>(
            &'a self,
            _: &'a reqwest::Client,
            _: HeaderMap,
            _: Bytes,
        ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push(self.id.clone());
                Ok(axum::http::Response::builder()
                    .status(self.status)
                    .body("response")
                    .unwrap()
                    .into())
            })
        }
    }
    struct Limited;
    impl Provider for Limited {
        fn request<'a>(
            &'a self,
            _: &'a reqwest::Client,
            _: HeaderMap,
            _: Bytes,
        ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>> {
            Box::pin(async {
                Ok(axum::http::Response::builder()
                    .status(429)
                    .header("retry-after", "1")
                    .body("limited")
                    .unwrap()
                    .into())
            })
        }
    }
    #[tokio::test]
    async fn cancelling_quota_wait_clears_runtime_wait_flag() {
        let waiting = Arc::new(AtomicBool::new(false));
        let pool = Pool {
            accounts: vec![Account {
                id: "a".into(),
                models: vec!["m".into()],
                provider: Box::new(Limited),
            }],
            current: tokio::sync::Mutex::new(0),
            auto_switch: Box::new(|| Ok(true)),
            waiting: waiting.clone(),
            observe: Box::new(|_| Ok(())),
        };
        let client = reqwest::Client::new();
        let request = pool.request(
            &client,
            HeaderMap::new(),
            Bytes::from_static(b"{\"model\":\"m\"}"),
        );
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), request)
                .await
                .is_err()
        );
        assert!(!waiting.load(Ordering::Relaxed));
    }
    #[tokio::test]
    async fn rotates_only_on_rejection_preserves_model_and_sticks_to_successful_account() {
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let make = |id: &str, status, models: Vec<&str>| Account {
            id: id.into(),
            models: models.into_iter().map(String::from).collect(),
            provider: Box::new(Mock {
                status,
                calls: calls.clone(),
                id: id.into(),
            }),
        };
        let pool = Pool {
            accounts: vec![
                make("first", 429, vec!["m"]),
                make("incompatible", 200, vec!["other"]),
                make("backup", 200, vec!["m"]),
            ],
            current: tokio::sync::Mutex::new(0),
            auto_switch: Box::new(|| Ok(true)),
            waiting: Arc::new(AtomicBool::new(false)),
            observe: Box::new(|_| Ok(())),
        };
        let client = reqwest::Client::new();
        for _ in 0..2 {
            assert_eq!(
                pool.request(
                    &client,
                    HeaderMap::new(),
                    Bytes::from_static(b"{\"model\":\"m\"}")
                )
                .await
                .unwrap()
                .status(),
                200
            );
        }
        assert_eq!(*calls.lock().unwrap(), ["first", "backup", "backup"]);
    }
    #[tokio::test]
    async fn disabling_policy_stops_an_existing_quota_wait() {
        let enabled = Arc::new(AtomicBool::new(true));
        let check = enabled.clone();
        let waiting = Arc::new(AtomicBool::new(false));
        let pool = Pool {
            accounts: vec![Account {
                id: "a".into(),
                models: vec!["m".into()],
                provider: Box::new(Limited),
            }],
            current: tokio::sync::Mutex::new(0),
            auto_switch: Box::new(move || Ok(check.load(Ordering::Relaxed))),
            waiting: waiting.clone(),
            observe: Box::new(|_| Ok(())),
        };
        let disable = async {
            while !waiting.load(Ordering::Relaxed) {
                tokio::task::yield_now().await;
            }
            enabled.store(false, Ordering::Relaxed);
        };
        let client = reqwest::Client::new();
        let (response, _) = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            tokio::join!(
                pool.request(
                    &client,
                    HeaderMap::new(),
                    Bytes::from_static(b"{\"model\":\"m\"}")
                ),
                disable
            )
        })
        .await
        .unwrap();
        assert_eq!(response.unwrap().status(), 429);
        assert!(!waiting.load(Ordering::Relaxed));
    }
    #[tokio::test]
    async fn fixed_account_and_non_quota_errors_do_not_switch() {
        for (status, automatic) in [(429, false), (401, true), (500, true), (200, true)] {
            let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
            let pool = Pool {
                accounts: ["first", "backup"]
                    .into_iter()
                    .map(|id| Account {
                        id: id.into(),
                        models: vec!["m".into()],
                        provider: Box::new(Mock {
                            status,
                            calls: calls.clone(),
                            id: id.into(),
                        }),
                    })
                    .collect(),
                current: tokio::sync::Mutex::new(0),
                auto_switch: Box::new(move || Ok(automatic)),
                waiting: Arc::new(AtomicBool::new(false)),
                observe: Box::new(|_| Ok(())),
            };
            assert_eq!(
                pool.request(
                    &reqwest::Client::new(),
                    HeaderMap::new(),
                    Bytes::from_static(b"{\"model\":\"m\"}")
                )
                .await
                .unwrap()
                .status()
                .as_u16(),
                status
            );
            assert_eq!(*calls.lock().unwrap(), ["first"]);
        }
    }
}
