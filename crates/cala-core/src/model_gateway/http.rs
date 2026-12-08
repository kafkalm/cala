use super::*;
pub(super) struct Http {
    url: String,
    key: String,
}
impl Http {
    pub(super) fn new(service: &Service, path: &str) -> Self {
        Self {
            url: format!("{}{path}", service.base.trim_end_matches('/')),
            key: service.key.clone(),
        }
    }
}
impl Provider for Http {
    fn request<'a>(
        &'a self,
        client: &'a reqwest::Client,
        headers: HeaderMap,
        body: Bytes,
    ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>> {
        Box::pin(async move {
            let mut req = client
                .post(&self.url)
                .bearer_auth(&self.key)
                .header("content-type", "application/json")
                .body(body);
            for name in ["accept", "content-encoding"] {
                if let Some(value) = headers.get(name) {
                    req = req.header(name, value);
                }
            }
            Ok(req.send().await?)
        })
    }
}

impl Gateway {
    pub async fn api(
        app: &App,
        service: &Service,
        id: &str,
        kind: AgentKind,
        model: Option<&str>,
    ) -> Result<Self> {
        let catalog = service.models(kind, &app.data, id).await?;
        let preset = preset(&service.adapter).context("Unsupported gateway adapter")?;
        let (api, path) = (preset.api, preset.path);
        let provider = (preset.transport)(service, path);
        Self::bind(kind, provider, api, path, catalog, model).await
    }
}

pub(super) fn bearer(service: &Service, path: &str) -> Box<dyn Provider> {
    Box::new(Http::new(service, path))
}
pub(super) fn models<'a>(
    service: &'a Service,
    agent: AgentKind,
    dir: &'a std::path::Path,
    id: &'a str,
) -> futures_util::future::BoxFuture<'a, Result<Value>> {
    Box::pin(service.http_models(agent, dir, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn claude_tool_turn_uses_local_key_and_returns_messages_json() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let url = format!("http://{}/responses", listener.local_addr().unwrap());
        let router=Router::new().route("/responses", post(|headers:HeaderMap,axum::Json(request):axum::Json<Value>| async move{
            assert_eq!(headers["authorization"],"Bearer upstream");
            assert_eq!(request["model"],"gpt-test");
            assert_eq!(request["input"][0]["content"][0]["text"],"read a");
            let frames=[
                json!({"type":"response.created","response":{"id":"r1"}}),
                json!({"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","call_id":"call-a","name":"read"}}),
                json!({"type":"response.function_call_arguments.delta","output_index":0,"delta":"{\"file\":"}),
                json!({"type":"response.function_call_arguments.delta","output_index":0,"delta":"\"a\"}"}),
                json!({"type":"response.output_item.done","output_index":0}),
                json!({"type":"response.completed","response":{"usage":{"input_tokens":15,"output_tokens":8}}}),
            ];
            ([("content-type","text/event-stream")],frames.iter().map(|v|format!("data: {v}\r\n\r\n")).collect::<String>())
        }));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let gw = Gateway::bind(
            AgentKind::Claude,
            Box::new(Http {
                url,
                key: "upstream".into(),
            }),
            "openai-responses",
            "/responses",
            json!({"models":[{"id":"gpt-test","name":"GPT"}]}),
            None,
        )
        .await
        .unwrap();
        let env: std::collections::HashMap<_, _> = gw.env.iter().cloned().collect();
        let url = format!("{}/v1/messages", env["ANTHROPIC_BASE_URL"]);
        let client = reqwest::Client::new();
        assert_eq!(
            client.post(&url).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let body = json!({"model":"background-alias","messages":[{"role":"user","content":"read a"}],"tools":[{"name":"read","input_schema":{"type":"object"}}],"max_tokens":512});
        let response = client
            .post(url)
            .bearer_auth(&env["ANTHROPIC_AUTH_TOKEN"])
            .json(&body)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(response["stop_reason"], "tool_use");
        assert_eq!(
            response["content"][0],
            json!({"type":"tool_use","id":"call-a","name":"read","input":{"file":"a"}})
        );
        assert_eq!(response["usage"]["output_tokens"], 8);
        server.abort();
    }
}
