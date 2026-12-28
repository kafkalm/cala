use super::{record, App, Scanner};
use anyhow::{ensure, Context, Result};
use reqwest::Client;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize)]
struct Window {
    end: i64,
    page: Option<String>,
}
pub(super) struct Source {
    project: String,
    generation: i64,
    pub(super) id: String,
    target: String,
    account: String,
    since: i64,
    window: Window,
}
type Item = (String, String, Option<String>);

pub(super) fn due(
    c: &rusqlite::Connection,
    scanner: Scanner,
    busy: &[&String],
    capacity: usize,
) -> Result<Vec<Source>> {
    let mut q=c.prepare("SELECT s.id,target,account,since,cursor,unixepoch()-15,s.project,COALESCE(r.generation,0)
            FROM radar_sources s LEFT JOIN project_radars r ON r.project=s.project
            WHERE s.kind=?1 AND enabled AND COALESCE(r.running,1) AND next_poll<=unixepoch() AND since<unixepoch()-15
              AND s.id NOT IN (SELECT value FROM json_each(?2))
            ORDER BY next_poll,s.rowid LIMIT ?3")?;
    let rows = q.query_map(
        params![
            scanner.source_kind(),
            serde_json::to_string(busy)?,
            capacity as i64
        ],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        },
    )?;
    let mut list = Vec::new();
    for row in rows {
        let (id, target, account, since, cursor, end, project, generation) = row?;
        list.push(Source {
            project,
            generation,
            id,
            target,
            account,
            since,
            window: match cursor {
                Some(s) => serde_json::from_str(&s)?,
                None => Window { end, page: None },
            },
        });
    }
    Ok(list)
}

pub(super) async fn scan(scanner: Scanner, app: &App, client: &Client, s: Source) -> Result<()> {
    let fetch = fetch(scanner, app, client, &s);
    let result = if scanner == Scanner::Imap {
        // A blocking IMAP read cannot be aborted. Keep this Source in flight
        // until it exits; the generation check below discards stale results.
        fetch.await
    } else {
        let Some(result) = super::during_run(app, &s.project, s.generation, fetch).await? else {
            return Ok(());
        };
        result
    };
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction()?;
    if !super::current(&tx, &s.project, s.generation)?
        || !tx.query_row(
            "SELECT enabled AND since=?2 FROM radar_sources WHERE id=?1",
            params![s.id, s.since],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Ok(());
    }
    match result {
        Ok((items, page)) => {
            for (id, body, url) in items {
                record(&tx, &s.id, &id, &body, url.as_deref())?;
            }
            let more = page.is_some();
            let cursor = if more {
                Some(serde_json::to_string(&Window {
                    end: s.window.end,
                    page,
                })?)
            } else {
                None
            };
            tx.execute("UPDATE radar_sources SET error=NULL,since=?,cursor=?,next_poll=unixepoch()+? WHERE id=?",params![if more{s.since}else{s.window.end},cursor,if more && scanner!=Scanner::Imap{0}else if scanner==Scanner::Github{300}else{60},s.id])?;
        }
        Err(e) => {
            tx.execute(
                    "UPDATE radar_sources SET cursor=CASE WHEN kind IN ('email','github') THEN cursor ELSE NULL END,error=?,next_poll=COALESCE(?,unixepoch()+120) WHERE id=?",
                    params![e.to_string(), e.downcast_ref::<super::github::RateLimit>().map(|r|r.0), s.id],
                )?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .with_context(|| format!("Missing {key} in source response"))
}
async fn fetch(
    scanner: Scanner,
    app: &App,
    c: &Client,
    s: &Source,
) -> Result<(Vec<Item>, Option<String>)> {
    match scanner {
        Scanner::Gmail => {
            super::email::gmail::poll(
                &app.data,
                c,
                &s.account,
                &s.target,
                s.since,
                s.window.end,
                s.window.page.as_deref(),
            )
            .await
        }
        Scanner::Imap => fetch_imap(app, s).await,
        Scanner::X => fetch_x(app, c, s).await,
        Scanner::Github => {
            super::github::poll(
                c,
                &s.target,
                s.since,
                s.window.end,
                s.window.page.as_deref(),
            )
            .await
        }
        Scanner::Reddit => fetch_reddit(c, s).await,
        Scanner::Feishu => fetch_feishu(app, c, s).await,
    }
}

async fn fetch_imap(app: &App, s: &Source) -> Result<(Vec<Item>, Option<String>)> {
    let config = app.data.join("imap.json");
    let (account, folder, cursor) = (s.account.clone(), s.target.clone(), s.window.page.clone());
    tokio::task::spawn_blocking(move || {
        super::email::read(&config, &account, &folder, cursor.as_deref())
    })
    .await?
}

async fn fetch_x(app: &App, c: &Client, s: &Source) -> Result<(Vec<Item>, Option<String>)> {
    let token =
        std::env::var("CALA_X_BEARER_TOKEN").context("Set CALA_X_BEARER_TOKEN on this Core")?;
    let (start,end):(String,String)=app.db.0.lock().unwrap().query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ',max(?1,unixepoch()-604740),'unixepoch'),strftime('%Y-%m-%dT%H:%M:%SZ',?2,'unixepoch')",[s.since,s.window.end],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let mut url = url::Url::parse("https://api.x.com/2/tweets/search/recent")?;
    url.query_pairs_mut().extend_pairs([
        ("query", &*s.target),
        ("start_time", &start),
        ("end_time", &end),
        ("max_results", "100"),
    ]);
    if let Some(page) = &s.window.page {
        url.query_pairs_mut().append_pair("next_token", page);
    }
    let data: Value = c
        .get(url)
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    x_page(&data)
}

async fn fetch_reddit(c: &Client, s: &Source) -> Result<(Vec<Item>, Option<String>)> {
    let token = reddit_token(c).await?;
    let mut url = url::Url::parse(&format!("https://oauth.reddit.com/r/{}/new", s.target))?;
    url.query_pairs_mut()
        .extend_pairs([("limit", "100"), ("raw_json", "1")]);
    if let Some(after) = &s.window.page {
        url.query_pairs_mut().append_pair("after", after);
    }
    let data: Value = c
        .get(url)
        .bearer_auth(token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    reddit_page(&data, s.since, s.window.end)
}

async fn fetch_feishu(app: &App, c: &Client, s: &Source) -> Result<(Vec<Item>, Option<String>)> {
    let connected:bool=app.db.0.lock().unwrap().query_row(
    "SELECT EXISTS(SELECT 1 FROM radar_sources r JOIN space_projects sp ON sp.project_id=r.project JOIN spaces s ON s.id=sp.space_id WHERE r.id=? AND (s.feishu_connections IS NULL OR r.account IN (SELECT value FROM json_each(s.feishu_connections))))",
    [&s.id], |r|r.get(0))?;
    ensure!(connected, "Feishu account is disconnected from this Space");
    if let Some((owner, account)) = s.account.split_once('/') {
        let peer = app.peers.get(owner).context("Feishu host disconnected")?;
        let request = json!({"host":app.db.host_id()?,"project":s.project,"account":account,"target":s.target,"since":s.since,"window":s.window});
        let (status, bytes, _) = app
            .peers
            .forward(
                &peer,
                axum::http::Method::POST,
                "/v1/connectors/feishu/history",
                serde_json::to_vec(&request)?.into(),
                None,
            )
            .await
            .map_err(|_| anyhow::anyhow!("Feishu host unavailable"))?;
        if !status.is_success() {
            let error: Value = serde_json::from_slice(&bytes)?;
            anyhow::bail!(
                "{}",
                error["error"]
                    .as_str()
                    .unwrap_or("Group history unavailable")
            );
        }
        return Ok(serde_json::from_slice(&bytes)?);
    }
    read_group(app, c, &s.account, &s.target, s.since, &s.window).await
}

#[derive(Deserialize)]
pub(crate) struct GroupHistory {
    host: String,
    project: String,
    account: String,
    target: String,
    since: i64,
    window: Window,
}

pub(crate) async fn group_history(app: &App, r: GroupHistory) -> Result<Value> {
    let bound:bool=app.db.0.lock().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM remote_channels c LEFT JOIN spaces s ON s.id=c.space
        WHERE platform='feishu' AND host=? AND project=? AND account=? AND target=?
        AND (s.feishu_connections IS NULL OR account IN (SELECT value FROM json_each(s.feishu_connections))))",
        params![r.host,r.project,r.account,r.target],|row|row.get(0))?;
    ensure!(bound, "Feishu group is no longer bound");
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    Ok(json!(
        read_group(app, &client, &r.account, &r.target, r.since, &r.window).await?
    ))
}

async fn read_group(
    app: &App,
    c: &Client,
    account: &str,
    target: &str,
    since: i64,
    window: &Window,
) -> Result<(Vec<Item>, Option<String>)> {
    let dir = crate::connectors::feishu::Worker::directory(&app.data, account);
    ensure!(
        !dir.join("feishu.disabled").exists(),
        "Feishu account is disabled"
    );
    let file = dir.join("feishu-account.json");
    let credentials: Value = if file.exists() {
        serde_json::from_slice(&std::fs::read(file)?)?
    } else if account == "default" {
        json!({"FEISHU_APP_ID":std::env::var("FEISHU_APP_ID").context("Connect Feishu first")?,"FEISHU_APP_SECRET":std::env::var("FEISHU_APP_SECRET")?})
    } else {
        anyhow::bail!("Connect Feishu account first")
    };
    let origin = if crate::connectors::feishu::brand(account) == "lark" {
        "https://open.larksuite.com"
    } else {
        "https://open.feishu.cn"
    };
    let token:Value=c.post(format!("{origin}/open-apis/auth/v3/tenant_access_token/internal")).json(&json!({"app_id":string(&credentials,"FEISHU_APP_ID")?,"app_secret":string(&credentials,"FEISHU_APP_SECRET")?})).send().await?.error_for_status()?.json().await?;
    let mut url = url::Url::parse(&format!("{origin}/open-apis/im/v1/messages"))?;
    url.query_pairs_mut().extend_pairs([
        ("container_id_type", "chat"),
        ("container_id", target),
        ("sort_type", "ByCreateTimeAsc"),
        ("page_size", "50"),
        ("start_time", &since.to_string()),
        ("end_time", &window.end.to_string()),
    ]);
    if let Some(page) = &window.page {
        url.query_pairs_mut().append_pair("page_token", page);
    }
    let data: Value = c
        .get(url)
        .bearer_auth(string(&token, "tenant_access_token")?)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    feishu_page(&data)
}

async fn reddit_token(c: &Client) -> Result<String> {
    if let Ok(token) = std::env::var("CALA_REDDIT_TOKEN") {
        return Ok(token);
    }
    let id =
        std::env::var("CALA_REDDIT_CLIENT_ID").context("Configure Reddit OAuth on this Core")?;
    let secret = std::env::var("CALA_REDDIT_CLIENT_SECRET")?;
    let v: Value = c
        .post("https://www.reddit.com/api/v1/access_token")
        .basic_auth(id, Some(secret))
        .header("content-type", "application/x-www-form-urlencoded")
        .body("grant_type=client_credentials")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(string(&v, "access_token")?.into())
}

fn x_page(data: &Value) -> Result<(Vec<Item>, Option<String>)> {
    let mut items = Vec::new();
    ensure!(
        data["meta"]["result_count"].is_number() && data.get("errors").is_none(),
        "X search response incomplete"
    );
    if let Some(rows) = data["data"].as_array() {
        for row in rows {
            let id = string(row, "id")?;
            items.push((
                id.into(),
                string(row, "text")?.into(),
                Some(format!("https://x.com/i/web/status/{id}")),
            ));
        }
    }
    Ok((
        items,
        data["meta"]["next_token"].as_str().map(str::to_owned),
    ))
}

fn reddit_page(data: &Value, since: i64, end: i64) -> Result<(Vec<Item>, Option<String>)> {
    let mut items = Vec::new();
    let list = &data["data"];
    let mut older = false;
    for child in list["children"]
        .as_array()
        .context("Invalid Reddit listing")?
    {
        let row = &child["data"];
        let created = row["created_utc"]
            .as_f64()
            .context("Missing Reddit timestamp")? as i64;
        if created < since {
            older = true;
            continue;
        }
        if created >= end {
            continue;
        }
        items.push((
            string(row, "name")?.into(),
            format!(
                "{}\n{}",
                string(row, "title")?,
                row["selftext"].as_str().unwrap_or("")
            ),
            Some(format!(
                "https://www.reddit.com{}",
                string(row, "permalink")?
            )),
        ));
    }
    Ok((
        items,
        if older {
            None
        } else {
            list["after"].as_str().map(str::to_owned)
        },
    ))
}

fn feishu_page(data: &Value) -> Result<(Vec<Item>, Option<String>)> {
    let mut items = Vec::new();
    ensure!(data["code"]==0,"Feishu group history unavailable (code {}), check bot membership and group history permission",data["code"]);
    let data = &data["data"];
    for r in data["items"].as_array().context("Invalid Feishu history")? {
        if r["msg_type"] != "text" || r["deleted"] == true || r["sender"]["sender_type"] == "app" {
            continue;
        }
        let body: Value = serde_json::from_str(string(&r["body"], "content")?)?;
        items.push((
            string(r, "message_id")?.into(),
            string(&body, "text")?.into(),
            None,
        ));
    }
    Ok((
        items,
        if data["has_more"] == true {
            Some(string(data, "page_token")?.into())
        } else {
            None
        },
    ))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_results_keep_original_and_next_page() {
        let page = json!({"meta":{"result_count":1,"next_token":"n"},"data":[{"id":"42","text":"Sign in failed"}]});
        let (items, next) = x_page(&page).unwrap();
        assert_eq!(
            items[0],
            (
                "42".into(),
                "Sign in failed".into(),
                Some("https://x.com/i/web/status/42".into())
            )
        );
        assert_eq!(next.as_deref(), Some("n"));
        assert!(x_page(&json!({"errors":[{}]})).is_err());
    }

    #[test]
    fn reddit_stops_at_lower_boundary_and_defers_future_posts() {
        let post = |time| json!({"data":{"created_utc":time,"name":"t3_id","title":"PDF","selftext":"Please","permalink":"/r/test/1"}});
        let page = json!({"data":{"after":"next","children":[post(20),post(10),post(9)]}});
        let (items, next) = reddit_page(&page, 10, 20).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1, "PDF\nPlease");
        assert_eq!(next, None);
    }

    #[test]
    fn feishu_skips_bot_and_deleted_messages_and_retains_message_ids() {
        let msg =
            json!({"message_id":"om_1","msg_type":"text","body":{"content":"{\"text\":\"失败\"}"}});
        let mut bot = msg.clone();
        bot["sender"] = json!({"sender_type":"app"});
        let mut deleted = msg.clone();
        deleted["deleted"] = json!(true);
        let page = json!({"code":0,"data":{"has_more":true,"page_token":"next","items":[msg,bot,deleted]}});
        let (items, next) = feishu_page(&page).unwrap();
        assert_eq!(items, vec![("om_1".into(), "失败".into(), None)]);
        assert_eq!(next.as_deref(), Some("next"));
    }
}
