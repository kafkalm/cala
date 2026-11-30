use super::{decode, setup, Item};
use anyhow::{ensure, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::Path,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use url::Url;
use uuid::Uuid;

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
const X_TARGET: &str = "@x-notifications";
const X_SENDERS: &str = "{from:(@x.com) from:(@e.x.com) from:(@twitter.com) from:(@e.twitter.com)}";

fn client() -> Result<Client> {
    Ok(Client::builder().timeout(Duration::from_secs(25)).build()?)
}

fn client_id() -> Result<String> {
    std::env::var("CALA_GOOGLE_CLIENT_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .context("Configure the Google desktop OAuth client on this Core")
}
pub(crate) fn configured() -> bool {
    client_id().is_ok()
}

struct Flow {
    redirect: String,
    verifier: String,
    expires: Instant,
}
static FLOWS: LazyLock<Mutex<HashMap<String, Flow>>> = LazyLock::new(Default::default);

fn authorization(client: &str, redirect: &str) -> Result<Value> {
    let uri = Url::parse(redirect)?;
    ensure!(
        uri.scheme() == "http"
            && matches!(uri.host_str(), Some("127.0.0.1" | "[::1]"))
            && uri.port().is_some()
            && uri.username().is_empty()
            && uri.password().is_none()
            && uri.query().is_none()
            && uri.fragment().is_none(),
        "Expected a desktop loopback callback with a port"
    );
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge =
        base64::encode_config(Sha256::digest(verifier.as_bytes()), base64::URL_SAFE_NO_PAD);
    let state = Uuid::new_v4().to_string();
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
        ("state", &state),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ]);
    let mut flows = FLOWS.lock().unwrap();
    flows.retain(|_, v| v.expires > Instant::now());
    flows.insert(
        state.clone(),
        Flow {
            redirect: redirect.into(),
            verifier,
            expires: Instant::now() + Duration::from_secs(600),
        },
    );
    Ok(json!({"authorization_url":url.as_str(),"state":state,"expires_in":600}))
}
pub(crate) fn start(redirect: &str) -> Result<Value> {
    authorization(&client_id()?, redirect)
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    scope: Option<String>,
}
async fn token(c: &Client, params: &[(&str, &str)]) -> Result<Tokens> {
    let id = client_id()?;
    let body = {
        let mut f = url::form_urlencoded::Serializer::new(String::new());
        f.extend_pairs(params.iter().copied())
            .append_pair("client_id", &id);
        if let Ok(secret) = std::env::var("CALA_GOOGLE_CLIENT_SECRET") {
            f.append_pair("client_secret", &secret);
        }
        f.finish()
    };
    let res = c
        .post(TOKEN)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await?;
    ensure!(
        res.status().is_success(),
        "Google authorization failed ({}). Reconnect the account if access was revoked.",
        res.status()
    );
    Ok(res.json().await?)
}
#[derive(Serialize, Deserialize)]
struct Grant {
    refresh_token: String,
}
pub(crate) fn accounts(data: &Path) -> Result<Vec<String>> {
    Ok(setup::load::<Grant>(&data.join("gmail.json"))?
        .into_keys()
        .collect())
}
pub(crate) async fn finish(data: &Path, state: &str, code: &str) -> Result<Value> {
    let flow = FLOWS
        .lock()
        .unwrap()
        .remove(state)
        .filter(|f| f.expires > Instant::now())
        .context("Unknown or expired Google authorization")?;
    let c = client()?;
    let auth = token(
        &c,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &flow.redirect),
            ("code_verifier", &flow.verifier),
        ],
    )
    .await?;
    ensure!(
        auth.scope
            .as_deref()
            .is_none_or(|s| s.split_whitespace().any(|v| v == SCOPE)),
        "Gmail read permission was not granted"
    );
    let profile: Value = c
        .get(format!("{API}/profile"))
        .bearer_auth(&auth.access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let address = profile["emailAddress"]
        .as_str()
        .context("Missing Google email address")?;
    let refresh_token = auth
        .refresh_token
        .context("Google did not grant offline access. Authorize again.")?;
    setup::save(&data.join("gmail.json"), address, Grant { refresh_token })?;
    Ok(json!({"address":address}))
}
async fn access(data: &Path, c: &Client, address: &str) -> Result<String> {
    let grant = setup::load::<Grant>(&data.join("gmail.json"))?
        .remove(address)
        .context("Connect this Google account first")?;
    Ok(token(
        c,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &grant.refresh_token),
        ],
    )
    .await?
    .access_token)
}
pub(crate) async fn labels(data: &Path, address: &str) -> Result<Value> {
    let c = client()?;
    let res = c
        .get(format!("{API}/labels"))
        .bearer_auth(access(data, &c, address).await?)
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    Ok(
        json!({"labels":res["labels"].as_array().context("Missing Gmail labels")?.iter().map(|l|json!({"id":l["id"],"name":l["name"]})).collect::<Vec<_>>() }),
    )
}

#[derive(Deserialize)]
struct Message {
    id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    messages: Vec<Message>,
    next_page_token: Option<String>,
}
async fn page(
    c: &Client,
    api: &str,
    auth: &str,
    target: &str,
    query: &str,
    page: Option<&str>,
    limit: &str,
) -> Result<(Vec<Item>, Option<String>)> {
    let mut url = Url::parse(&format!("{api}/messages"))?;
    {
        let mut args = url.query_pairs_mut();
        args.append_pair("maxResults", limit);
        if target == X_TARGET {
            args.append_pair("q", &format!("{X_SENDERS} {query}"));
        } else {
            args.append_pair("labelIds", target).append_pair("q", query);
        }
        if let Some(p) = page {
            args.append_pair("pageToken", p);
        }
    }
    let listing: Page = c
        .get(url)
        .bearer_auth(auth)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut result = Vec::new();
    for msg in listing.messages {
        let response = c
            .get(format!("{api}/messages/{}?format=raw", msg.id))
            .bearer_auth(auth)
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            continue;
        }
        let mail: Value = response.error_for_status()?.json().await?;
        let raw = base64::decode_config(
            mail["raw"].as_str().context("Missing Gmail message")?,
            base64::URL_SAFE,
        )?;
        result.extend(
            decode(&raw, &msg.id)
                .into_iter()
                .filter(|(_, _, link)| target != X_TARGET || link.is_some()),
        );
    }
    Ok((result, listing.next_page_token))
}
pub(crate) async fn poll(
    data: &Path,
    c: &Client,
    address: &str,
    target: &str,
    since: i64,
    end: i64,
    next: Option<&str>,
) -> Result<(Vec<Item>, Option<String>)> {
    let auth = access(data, c, address).await?;
    page(
        c,
        API,
        &auth,
        target,
        &format!("after:{} before:{end}", since.saturating_sub(1)),
        next,
        "20",
    )
    .await
}
pub(crate) async fn preview(data: &Path, address: &str) -> Result<Value> {
    let c = client()?;
    let auth = access(data, &c, address).await?;
    let (items, _) = page(&c, API, &auth, X_TARGET, "newer_than:30d", None, "10").await?;
    Ok(json!({"sample_url":items.first().and_then(|i|i.2.as_deref())}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn x_preview_and_collection_ignore_unlinked_mail_and_keep_page_token() {
        use axum::{extract::Query, routing::get, Json, Router};
        let app=Router::new().route("/messages",get(|Query(q):Query<HashMap<String,String>>|async move {
            assert!(q["q"].contains("from:(@x.com)"));
            assert_eq!(q["pageToken"],"next");
            Json(json!({"messages":[{"id":"linked"},{"id":"ordinary"}],"nextPageToken":"more"}))
        })).route("/messages/{id}",get(|axum::extract::Path(id):axum::extract::Path<String>|async move {
            let body=if id=="linked" {"Subject: Mention\r\n\r\nhttps://x.com/example/status/42"}else{"Subject: Account update\r\n\r\nHello"};
            Json(json!({"raw":base64::encode_config(body,base64::URL_SAFE_NO_PAD)}))
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (items, next) = page(
            &client().unwrap(),
            &api,
            "fixture",
            X_TARGET,
            "after:12",
            Some("next"),
            "20",
        )
        .await
        .unwrap();
        assert_eq!(next.as_deref(), Some("more"));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].2.as_deref(), Some("https://x.com/i/web/status/42"));
        server.abort();
    }

    #[test]
    fn desktop_flow_binds_pkce_to_loopback_and_state() {
        assert!(authorization("test", "https://example.com/callback").is_err());
        let response = authorization("test", "http://127.0.0.1:3050/callback").unwrap();
        let state = response["state"].as_str().unwrap();
        let flow = FLOWS.lock().unwrap().remove(state).unwrap();
        let url = Url::parse(response["authorization_url"].as_str().unwrap()).unwrap();
        let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(
            params["code_challenge"],
            base64::encode_config(
                Sha256::digest(flow.verifier.as_bytes()),
                base64::URL_SAFE_NO_PAD
            )
        );
        assert_eq!(params["state"], state);
        assert_eq!(params["scope"], SCOPE);
    }
}
