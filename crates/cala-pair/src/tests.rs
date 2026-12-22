use super::*;
use axum::body::to_bytes;

fn invitation(expires_at: u64) -> Value {
    json!({
        "name": "  书房 Mac  ",
        "expires_at": expires_at,
        "owner": "f".repeat(32),
        "qr_payload": {
            "version": 2, "host_id": "mac", "code": "one-use",
            "local_url": "http://mac.local", "mesh": true,
            "relay": {"origin":"https://relay.example", "route":"0".repeat(64)}
        }
    })
}

async fn body(response: Response, status: StatusCode) -> Value {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    serde_json::from_slice(&to_bytes(response.into_body(), 12288).await.unwrap()).unwrap()
}

#[tokio::test]
async fn retries_preserve_the_invitation_and_owner_stays_private() {
    let mut registry = Registry::default();
    let input = invitation(400);
    let receipt = body(registry.register(input.clone(), 100), StatusCode::CREATED).await;
    let retry = body(registry.register(invitation(401), 101), StatusCode::OK).await;
    assert_eq!(receipt, retry);
    let code = receipt["code"].as_str().unwrap();
    assert_eq!(receipt, json!({"code":code, "expires_at":400}));
    let wrong = registry.cancel(code, &json!("another owner"));
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN);
    for now in [101, 399] {
        let offer = body(registry.resolve(code, now), StatusCode::OK).await;
        assert_eq!(
            offer,
            json!({
                "qr_payload": input["qr_payload"], "name":"书房 Mac", "expires_at":400
            })
        );
    }
    assert_eq!(registry.resolve(code, 400).status(), StatusCode::NOT_FOUND);
    registry.register(invitation(700), 400);
    assert_eq!(registry.codes.len(), 1);
    registry.expire(700);
    assert!(registry.codes.is_empty() && registry.owners.is_empty());
}

#[test]
fn invalid_registrations_do_not_reserve_an_owner() {
    let mut registry = Registry::default();
    let mut oversized = invitation(200);
    oversized["qr_payload"]["text"] = json!("x".repeat(8192));
    for input in [json!([]), invitation(100), invitation(401), oversized] {
        assert_eq!(
            registry.register(input, 100).status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert!(registry.codes.is_empty() && registry.owners.is_empty());
}

#[test]
fn only_the_configured_proxy_can_supply_the_rate_limit_address() {
    let pair = Pair {
        registry: Mutex::default(),
        proxy_secret: Some("proxy".into()),
    };
    let peer = IpAddr::from([127, 0, 0, 1]);
    let mut headers = HeaderMap::new();
    headers.insert("x-pair-client", "192.0.2.1".parse().unwrap());
    assert_eq!(pair.client_ip(peer, &headers), peer);
    headers.insert("x-pair-proxy", "proxy".parse().unwrap());
    let ip = pair.client_ip(peer, &headers);
    assert_eq!(ip, IpAddr::from([192, 0, 2, 1]));
    let mut registry = pair.registry.into_inner().unwrap();
    for _ in 0..30 {
        assert!(registry.allow(ip, 100));
    }
    assert!(!registry.allow(ip, 159));
    assert!(registry.allow(peer, 159));
    assert!(registry.allow(ip, 160));
    registry.expire(220);
    assert!(registry.attempts.is_empty());
}
