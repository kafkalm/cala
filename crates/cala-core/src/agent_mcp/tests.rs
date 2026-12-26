use super::*;

fn register(hub: &Arc<Hub>, name: &str) -> Bridge {
    Bridge::register(
        hub,
        Server {
            instructions: Default::default(),
            app: Weak::new(),
            target: Target::Preview(name.into()),
            schemas: vec![json!({"name":name})],
            desktop: None,
        },
    )
}

#[tokio::test]
async fn concurrent_agents_share_one_endpoint_but_only_see_their_own_tools() {
    let hub = Hub::start().await.unwrap();
    let a = register(&hub, "first");
    let b = register(&hub, "second");
    let url = a.codex()["url"].as_str().unwrap().to_owned();
    assert_eq!(url, b.claude()["url"]);
    assert_eq!(url, b.acp(true).await.unwrap()["url"]);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let list = || {
        client
            .post(&url)
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
    };
    let fetch = |key: String| {
        let request = list().header(KEY, key);
        async move {
            let response = request.send().await.unwrap().error_for_status().unwrap();
            response.json::<Value>().await.unwrap()["result"]["tools"].clone()
        }
    };
    let (first, second) = tokio::join!(fetch(a.key.clone()), fetch(b.key.clone()));
    assert_eq!(first, json!([{"name":"first"}]));
    assert_eq!(second, json!([{"name":"second"}]));
    assert_eq!(
        list().send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        list()
            .header(KEY, &a.key)
            .header(header::ORIGIN, "https://example.com")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let stale = list().header(KEY, &a.key);
    drop(a);
    let resumed = register(&hub, "first");
    assert_eq!(
        stale.send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(fetch(resumed.key.clone()).await, first);
    assert_eq!(fetch(b.key.clone()).await, second);
    let notification = client
        .post(&url)
        .header(KEY, &b.key)
        .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await
        .unwrap();
    assert_eq!(notification.status(), StatusCode::ACCEPTED);
    assert!(notification.bytes().await.unwrap().is_empty());
    assert_eq!(
        client.get(&url).send().await.unwrap().status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
}
