use super::*;
use std::path::{Path, PathBuf};
const API: &str = "https://api.openai.com/v1";
struct Chatgpt {
    path: PathBuf,
}
impl Chatgpt {
    fn new(app: &App, account: &str) -> Self {
        Self {
            path: app.data.join("chatgpt").join(format!("{account}.json")),
        }
    }
    async fn token(&self, client: &reqwest::Client) -> Result<String> {
        static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _lock = LOCK.lock().await;
        let mut record: Value = serde_json::from_slice(
            &tokio::fs::read(&self.path)
                .await
                .context("Authorize Cala using scripts/chatgpt-login.mjs on this executor")?,
        )?;
        let now = chrono::Utc::now().timestamp();
        if record["expires_at"].as_i64().unwrap_or(0) <= now + 60 {
            let client_id = record["client_id"]
                .as_str()
                .context("Missing client identity")?;
            let refresh = record["refresh_token"]
                .as_str()
                .context("Missing refresh token")?;
            let body = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs([
                    ("grant_type", "refresh_token"),
                    ("client_id", client_id),
                    ("refresh_token", refresh),
                    ("resource", API),
                ])
                .finish();
            let renewed: Value = client
                .post("https://auth.openai.com/api/accounts/oauth/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            ensure!(renewed["access_token"].is_string(), "Missing renewed token");
            if let Some(scopes) = renewed["scope"].as_str() {
                ensure!(
                    scopes
                        .split_whitespace()
                        .any(|s| s == "chatgpt.tokens.use.direct"),
                    "ChatGPT plan permission missing"
                );
            }
            record["expires_at"] = json!(
                now + renewed["expires_in"]
                    .as_i64()
                    .context("Missing token expiry")?
            );
            for k in ["access_token", "refresh_token", "scope", "id_token"] {
                if renewed[k].is_string() {
                    record[k] = renewed[k].clone();
                }
            }
            save(&self.path, &record)?;
        }
        Ok(record["access_token"]
            .as_str()
            .context("Missing access token")?
            .into())
    }
    async fn models(&self, kind: AgentKind) -> Result<Value> {
        let client = reqwest::Client::new();
        let catalog: Value = client
            .get(format!("{API}/models"))
            .bearer_auth(self.token(&client).await?)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let models:Vec<_>=catalog["models"].as_array().context("Missing ChatGPT catalog")?.iter().filter(|m|m["visibility"]=="list" && m["slug"].is_string()).map(|m|json!({"id":m["slug"],"name":m["display_name"],"reasoning_efforts":m["supported_reasoning_levels"].as_array().into_iter().flatten().filter_map(|e|e["effort"].as_str()).collect::<Vec<_>>()})).collect();
        Ok(json!({"agent":kind.name(),"status":"available","models":models}))
    }
}
fn save(path: &Path, v: &Value) -> Result<()> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().context("Missing account directory")?)?;
    serde_json::to_writer(&mut file, v)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
impl Provider for Chatgpt {
    fn request<'a>(
        &'a self,
        client: &'a reqwest::Client,
        _headers: HeaderMap,
        body: Bytes,
    ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>> {
        Box::pin(async move {
            let mut value: Value = serde_json::from_slice(&body)?;
            let m = value
                .as_object_mut()
                .context("Expected a Responses request")?;
            for k in [
                "background",
                "conversation",
                "max_output_tokens",
                "max_tool_calls",
                "metadata",
                "moderation",
                "multi_agent",
                "prompt",
                "prompt_cache_retention",
                "safety_identifier",
                "temperature",
                "top_logprobs",
                "top_p",
                "truncation",
                "user",
                "previous_response_id",
            ] {
                m.remove(k);
            }
            m.insert("store".into(), json!(false));
            m.insert("stream".into(), json!(true));
            let tools = m.remove("tools");
            let input = m
                .get_mut("input")
                .and_then(Value::as_array_mut)
                .context("Expected conversation input")?;
            for item in input.iter_mut() {
                if item["role"] == "system" {
                    item["role"] = json!("developer");
                }
            }
            if let Some(tools) = tools
                .and_then(|t| t.as_array().cloned())
                .filter(|t| !t.is_empty())
            {
                input.insert(0, json!({"type":"additional_tools","tools":tools}));
            }
            send(
                client,
                &format!("{API}/responses"),
                &self.token(client).await?,
                Bytes::from(serde_json::to_vec(&value)?),
            )
            .await
        })
    }
}
async fn send(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    body: Bytes,
) -> Result<reqwest::Response> {
    Ok(client
        .post(url)
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await?)
}
impl Gateway {
    pub async fn subscription_models(app: &App, account: &str, kind: AgentKind) -> Result<Value> {
        Chatgpt::new(app, account).models(kind).await
    }
    pub async fn start(
        app: Arc<App>,
        account: &str,
        kind: AgentKind,
        model: Option<&str>,
    ) -> Result<Self> {
        let provider = Chatgpt::new(&app, account);
        let catalog = provider.models(kind).await?;
        Self::bind(
            kind,
            Box::new(provider),
            "openai-responses",
            "/responses",
            catalog,
            model,
        )
        .await
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{stream, StreamExt};
    use std::{convert::Infallible, time::Duration};

    #[test]
    fn reopened_pool_prefers_saved_account_then_configured_order() -> Result<()> {
        let db = rusqlite::Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE task_accounts(task_id TEXT, account TEXT); INSERT INTO task_accounts VALUES('task','B')")?;
        let mut accounts = ["A", "B", "C"].map(String::from);
        prefer_task_account(&db, "task", &mut accounts)?;
        assert_eq!(accounts, ["B", "A", "C"]);
        let mut available = ["A", "C"].map(String::from);
        prefer_task_account(&db, "task", &mut available)?;
        assert_eq!(available, ["A", "C"]);
        Ok(())
    }

    #[tokio::test]
    async fn transport_replaces_identity_preserves_stream_and_cancels() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let url = format!("http://{}/responses", listener.local_addr().unwrap());
        let router = Router::new().route(
            "/responses",
            post(|headers: HeaderMap, body: Bytes| async move {
                assert_eq!(headers["authorization"], "Bearer upstream-access");
                assert!(!headers.contains_key("chatgpt-account-id"));

                assert!(!headers.contains_key("cookie"));
                assert_eq!(&body[..], b"compressed request bytes");
                let chunks = stream::once(async {
                    Ok::<_, Infallible>(Bytes::from_static(b"data: first\n\n"))
                })
                .chain(stream::pending());
                Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(chunks))
                    .unwrap()
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("authorization", "Bearer local-capability"),
            ("chatgpt-account-id", "cala"),
            ("content-encoding", "zstd"),
            ("session-id", "session-a"),
            ("cookie", "never-forward"),
        ] {
            headers.insert(
                axum::http::HeaderName::from_static(name),
                value.parse().unwrap(),
            );
        }
        let upstream = send(
            &reqwest::Client::new(),
            &url,
            "upstream-access",
            Bytes::from_static(b"compressed request bytes"),
        )
        .await
        .unwrap();
        let (lifetime, receiver) = tokio::sync::watch::channel(());
        let response = stream_response(upstream, receiver).unwrap();
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        let mut body = response.into_body().into_data_stream();
        let first = tokio::time::timeout(Duration::from_secs(2), body.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(&first[..], b"data: first\n\n");
        drop(lifetime);
        assert!(tokio::time::timeout(Duration::from_secs(2), body.next())
            .await
            .unwrap()
            .is_none());
        server.abort();
    }

    #[tokio::test]
    async fn transport_preserves_upstream_errors_and_retry_after() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let url = format!("http://{}/responses", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route(
                    "/responses",
                    post(|| async {
                        (
                            StatusCode::TOO_MANY_REQUESTS,
                            [("retry-after", "30")],
                            "quota exceeded",
                        )
                    }),
                ),
            )
            .await
            .unwrap();
        });
        let upstream = send(&reqwest::Client::new(), &url, "access", Bytes::new())
            .await
            .unwrap();
        let (_lifetime, receiver) = tokio::sync::watch::channel(());
        let response = stream_response(upstream, receiver).unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()["retry-after"], "30");
        assert_eq!(
            &axum::body::to_bytes(response.into_body(), 100)
                .await
                .unwrap()[..],
            b"quota exceeded"
        );
        server.abort();
    }
}

fn prefer_task_account(
    db: &rusqlite::Connection,
    task: &str,
    accounts: &mut [String],
) -> Result<()> {
    let saved: String = db.query_row(
        "SELECT account FROM task_accounts WHERE task_id=?",
        [task],
        |r| r.get(0),
    )?;
    if let Some(index) = accounts.iter().position(|id| id == &saved) {
        accounts[..=index].rotate_right(1);
    }
    Ok(())
}

fn accounts(app: &App) -> Result<Vec<String>> {
    let c = app.db.0.lock().unwrap();
    let mut q = c.prepare(
        "SELECT id FROM subscription_accounts WHERE source='chatgpt' ORDER BY priority,id",
    )?;
    let rows = q
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter(|id| {
            app.data
                .join("chatgpt")
                .join(format!("{id}.json"))
                .is_file()
        })
        .collect())
}
impl Gateway {
    pub async fn pool_models(app: &App, kind: AgentKind) -> Result<Value> {
        let mut error = anyhow::anyhow!("Authorize a ChatGPT account on this device");
        for account in accounts(app)? {
            match Chatgpt::new(app, &account).models(kind).await {
                Ok(c) => return Ok(c),
                Err(e) => error = e,
            }
        }
        Err(error)
    }
    pub async fn pool(
        app: Arc<App>,
        task: &str,
        kind: AgentKind,
        model: Option<&str>,
    ) -> Result<Self> {
        let waiting = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut slots = Vec::new();
        let mut catalog = None;
        let mut error = anyhow::anyhow!("Authorize a compatible ChatGPT account on this device");
        let dsh = model
            .and_then(|m| serde_json::from_str::<[String; 2]>(m).ok())
            .filter(|v| v[0] == "cala");
        let selected = dsh
            .as_ref()
            .map(|v| v[1].as_str())
            .or(model)
            .map(|m| m.strip_prefix("cala/").unwrap_or(m));
        let mut ordered = accounts(&app)?;
        prefer_task_account(&app.db.0.lock().unwrap(), task, &mut ordered)?;
        for id in ordered {
            let provider = Chatgpt::new(&app, &id);
            let models = match provider.models(kind).await {
                Ok(c) => c,
                Err(e) => {
                    error = e;
                    continue;
                }
            };
            let ids: Vec<String> = models["models"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|m| m["id"].as_str().map(String::from))
                .collect();
            if ids.is_empty() || selected.is_some_and(|m| !ids.iter().any(|id| id == m)) {
                continue;
            }
            if catalog.is_none() {
                catalog = Some(models);
            }
            slots.push(super::pool::Account {
                id,
                models: ids,
                provider: Box::new(provider),
            });
        }
        let catalog = catalog.ok_or(error)?;
        app.db.0.lock().unwrap().execute(
            "UPDATE task_accounts SET account=? WHERE task_id=?",
            [&slots[0].id, task],
        )?;
        let task = task.to_owned();
        let policy_app = app.clone();
        let policy_task = task.clone();
        let provider = super::pool::Pool {
            accounts: slots,
            current: tokio::sync::Mutex::new(0),
            auto_switch: Box::new(move || {
                Ok(policy_app.db.0.lock().unwrap().query_row(
                    "SELECT auto_switch FROM task_accounts WHERE task_id=?",
                    [&policy_task],
                    |r| r.get::<_, bool>(0),
                )?)
            }),
            waiting: waiting.clone(),
            observe: Box::new(move |mut payload| {
                if let Some(account) = payload["account"].as_str() {
                    let c = app.db.0.lock().unwrap();
                    c.execute(
                        "UPDATE task_accounts SET account=? WHERE task_id=?",
                        [account, task.as_str()],
                    )?;
                    let name: String = c.query_row(
                        "SELECT name FROM subscription_accounts WHERE id=?",
                        [account],
                        |r| r.get(0),
                    )?;
                    payload["account_name"] = json!(name);
                }
                app.db.tasks().event(
                    &task,
                    if payload["account"].is_string() {
                        "provider.account_switched"
                    } else if payload["resumed"] == true {
                        "provider.quota_resumed"
                    } else {
                        "provider.quota_wait"
                    },
                    payload,
                )?;
                Ok(())
            }),
        };
        let mut gateway = Self::bind(
            kind,
            Box::new(provider),
            "openai-responses",
            "/responses",
            catalog,
            model,
        )
        .await?;
        gateway.quota_wait = Some(waiting);
        Ok(gateway)
    }
}
