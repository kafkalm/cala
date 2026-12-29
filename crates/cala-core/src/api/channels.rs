use super::*;
use crate::connectors::{feishu::Binding, slack::Worker};
use rusqlite::params;
#[derive(Deserialize)]
pub(super) struct Filter {
    host: Option<String>,
    project: Option<String>,
    platform: Option<String>,
    account: Option<String>,
    names: Option<bool>,
}
pub(super) async fn remote(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    let mut rows = {
        let c = app.db.0.lock().unwrap();
        let mut q=c.prepare("SELECT host,project,space,platform,account,target FROM remote_channels c JOIN spaces s ON c.space=s.id WHERE (?1 IS NULL OR host=?1) AND (?2 IS NULL OR project=?2) AND (?3 IS NULL OR platform=?3) AND (?4 IS NULL OR (account=?4 AND (CASE platform WHEN 'feishu' THEN s.feishu_connections ELSE s.slack_connections END IS NULL OR account IN (SELECT value FROM json_each(CASE platform WHEN 'feishu' THEN s.feishu_connections ELSE s.slack_connections END)))))").map_err(anyhow::Error::from)?;
        let rows=q.query_map(params![f.host,f.project,f.platform,f.account],|r|Ok(json!({"host":r.get::<_,String>(0)?,"project_id":r.get::<_,String>(1)?,"space_id":r.get::<_,String>(2)?,"platform":r.get::<_,String>(3)?,"account":r.get::<_,String>(4)?,"target":r.get::<_,String>(5)?,"kind":"chat"}))).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
        rows
    };
    super::feishu::describe_chats(&app.data, &mut rows);
    Ok(Json(Value::Array(rows)))
}
#[derive(Deserialize)]
pub(super) struct Channel {
    host: String,
    project: String,
    space: String,
    platform: String,
    account: String,
    target: String,
    action: Option<String>,
}
pub(super) async fn save(State(app): State<Arc<App>>, Json(ch): Json<Channel>) -> ApiResult {
    if !matches!(ch.platform.as_str(), "feishu" | "slack") {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown channel platform".into(),
        ));
    }
    let local = ch.host.is_empty();
    if !local && app.peers.get(&ch.host).is_none() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Pair the execution host first".into(),
        ));
    }
    if ch.platform == "feishu" {
        save_feishu(&app, &ch).await?;
        return Ok(Json(json!({})));
    }
    if local {
        if let Some((owner, id)) = ch.account.split_once('/') {
            if !ch.target.is_empty() {
                if ch.platform == "feishu" {
                    let Json(catalog) =
                        topic_sources::forward(&app, owner, "/v1/connection-catalog").await?;
                    if !catalog["feishu"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["id"] == id))
                    {
                        return Err(ApiError(
                            StatusCode::BAD_REQUEST,
                            "Connect this Feishu account first".into(),
                        ));
                    }
                } else if app.peers.get(owner).is_none() {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Unknown connection host".into(),
                    ));
                }
            }
            let mut c = app.db.0.lock().unwrap();
            let tx = c.transaction().map_err(anyhow::Error::from)?;
            if ch.target.is_empty() {
                tx.execute(
                    "DELETE FROM external_channels WHERE project_id=? AND platform=?",
                    params![ch.project, ch.platform],
                )
                .map_err(anyhow::Error::from)?;
            } else {
                let allowed:bool=tx.query_row("SELECT slack_connections IS NULL OR ?2 IN (SELECT value FROM json_each(slack_connections)) FROM spaces JOIN space_projects ON space_projects.space_id=spaces.id WHERE project_id=?1",params![ch.project,ch.account],|r|r.get(0)).map_err(anyhow::Error::from)?;
                if !allowed {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Enable the connection in this Space first".into(),
                    ));
                }
                let in_use: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM external_channels WHERE owner=? AND platform=? AND account=? AND target=? AND project_id<>?)",
                    params![owner,ch.platform,id,ch.target,ch.project], |r| r.get(0),
                ).map_err(anyhow::Error::from)?;
                if in_use {
                    return Err(ApiError(
                        StatusCode::CONFLICT,
                        "Channel is already bound to another Project".into(),
                    ));
                }
                tx.execute("INSERT INTO external_channels(project_id,platform,owner,account,target) VALUES(?,?,?,?,?) ON CONFLICT(project_id,platform) WHERE platform='slack' DO UPDATE SET owner=excluded.owner,account=excluded.account,target=excluded.target",params![ch.project,ch.platform,owner,id,ch.target]).map_err(anyhow::Error::from)?;
                tx.execute(
                    "DELETE FROM slack_bindings WHERE project_id=?",
                    [&ch.project],
                )
                .map_err(anyhow::Error::from)?;
            }
            tx.commit().map_err(anyhow::Error::from)?;
            return Ok(Json(json!({})));
        }
    }
    if ch.target.is_empty() {
        if !local {
            app.db
                .0
                .lock()
                .unwrap()
                .execute(
                    "DELETE FROM remote_channels WHERE host=? AND project=? AND platform=?",
                    params![ch.host, ch.project, ch.platform],
                )
                .map_err(anyhow::Error::from)?;
        } else {
            app.db
                .0
                .lock()
                .unwrap()
                .execute(
                    "DELETE FROM slack_bindings WHERE project_id=?",
                    [ch.project],
                )
                .map_err(anyhow::Error::from)?;
        }
        return Ok(Json(json!({})));
    }
    required(&ch.target)?;
    if local {
        return super::slack_bindings::bind(
            State(app),
            Json(super::slack_bindings::Binding {
                project_id: ch.project,
                account: ch.account,
                target: ch.target,
            }),
        )
        .await;
    }
    if !Worker::configured(&Worker::directory(&app.data, &ch.account)?) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown Slack connection".into(),
        ));
    }
    let c = app.db.0.lock().unwrap();
    let changed=c.execute("INSERT INTO remote_channels SELECT ?1,?2,id,?4,?5,?6 FROM spaces s WHERE id=?3 AND (slack_connections IS NULL OR ?5 IN (SELECT value FROM json_each(slack_connections))) ON CONFLICT(host,project,platform) WHERE platform='slack' DO UPDATE SET account=excluded.account,target=excluded.target,space=excluded.space",params![ch.host,ch.project,ch.space,ch.platform,ch.account,ch.target]).map_err(anyhow::Error::from)?;
    if changed == 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enable the connection in this Space first".into(),
        ));
    }
    Ok(Json(json!({})))
}

async fn save_feishu(app: &App, ch: &Channel) -> Result<()> {
    use anyhow::{ensure, Context};
    let remove = match ch.action.as_deref() {
        Some("add") => false,
        Some("remove") => true,
        None => ch.target.is_empty(),
        _ => anyhow::bail!("Expected add or remove"),
    };
    if !remove || ch.action.is_some() {
        required(&ch.target)?;
    }
    if !ch.host.is_empty() {
        if !remove {
            ensure!(
                crate::connectors::feishu::Worker::configured(&app.data, &ch.account),
                "Connect this Feishu account first"
            );
        }
        let metadata = if remove {
            Value::Null
        } else {
            let peer = app.peers.get(&ch.host).context("Unknown execution host")?;
            let (status, bytes, _) = app
                .peers
                .forward(
                    &peer,
                    axum::http::Method::GET,
                    "/v1/snapshot",
                    Default::default(),
                    None,
                )
                .await
                .map_err(|_| anyhow::anyhow!("Execution host unavailable"))?;
            ensure!(status.is_success(), "Execution host unavailable");
            let snapshot: Value = serde_json::from_slice(&bytes)?;
            snapshot["projects"]
                .as_array()
                .and_then(|ps| ps.iter().find(|p| p["id"] == ch.project))
                .cloned()
                .context("Unknown remote project")?
        };
        return remote_feishu(app, ch, &metadata, remove);
    }
    if let Some((owner, id)) = ch.account.split_once('/') {
        let peer = app.peers.get(owner).context("Unknown connection host")?;
        if !remove {
            let Json(catalog) = topic_sources::forward(app, owner, "/v1/connection-catalog")
                .await
                .map_err(|e| anyhow::anyhow!(e.1))?;
            ensure!(
                catalog["feishu"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|row| row["id"] == id)),
                "Connect this Feishu account first"
            );
        }
        let metadata=app.db.0.lock().unwrap().query_row(
            "SELECT p.name,s.name,p.icon FROM projects p JOIN space_projects sp ON sp.project_id=p.id JOIN spaces s ON s.id=sp.space_id
             WHERE p.id=?1 AND (?2 OR s.feishu_connections IS NULL OR ?3 IN (SELECT value FROM json_each(s.feishu_connections)))",
            params![ch.project,remove,ch.account],|r|Ok(json!({"name":r.get::<_,String>(0)?,"space_name":r.get::<_,String>(1)?,"icon":r.get::<_,Option<String>>(2)?}))
        ).context("Enable the connection in this Space first")?;
        let input = json!({"host":app.db.host_id()?,"project":ch.project,"space":"","platform":"feishu","account":id,
            "target":ch.target,"metadata":metadata,"remove":remove});
        let (status, bytes, _) = app
            .peers
            .forward(
                &peer,
                axum::http::Method::POST,
                "/v1/connectors/feishu/external",
                serde_json::to_vec(&input)?.into(),
                None,
            )
            .await
            .map_err(|_| anyhow::anyhow!("Connection host unavailable"))?;
        let result: Value = serde_json::from_slice(&bytes)?;
        ensure!(
            status.is_success(),
            "{}",
            result["error"]
                .as_str()
                .unwrap_or("Connection host unavailable")
        );
        let db = app.db.0.lock().unwrap();
        if remove {
            db.execute("DELETE FROM external_channels WHERE project_id=?1 AND platform='feishu' AND owner=?2 AND account=?3 AND (?4='' OR target=?4)",
                params![ch.project,owner,id,ch.target])?;
        } else {
            db.execute("INSERT INTO external_channels(project_id,platform,owner,account,target) VALUES(?,'feishu',?,?,?) ON CONFLICT DO UPDATE SET legacy=0",params![ch.project,owner,id,ch.target])?;
        }
    } else if remove {
        app.db.0.lock().unwrap().execute("DELETE FROM feishu_bindings WHERE project_id=?1 AND kind='chat' AND account=?2 AND (?3='' OR target=?3)",
            params![ch.project,ch.account,ch.target])?;
    } else {
        app.db.bind_feishu(
            &app.data,
            &Binding {
                project_id: ch.project.clone(),
                account: Some(ch.account.clone()),
                kind: "chat".into(),
                target: ch.target.clone(),
            },
        )?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct External {
    #[serde(flatten)]
    channel: Channel,
    metadata: Value,
    remove: bool,
}

pub(super) async fn register_external(
    State(app): State<Arc<App>>,
    Json(input): Json<External>,
) -> ApiResult {
    remote_feishu(&app, &input.channel, &input.metadata, input.remove)?;
    Ok(Json(json!({})))
}

fn remote_feishu(app: &App, ch: &Channel, metadata: &Value, remove: bool) -> Result<()> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    if remove {
        tx.execute("DELETE FROM remote_channels WHERE host=?1 AND project=?2 AND platform='feishu' AND account=?3 AND (?4='' OR target=?4)",
            params![ch.host,ch.project,ch.account,ch.target])?;
    } else {
        let space = (!ch.space.is_empty()).then_some(&ch.space);
        if let Some(space) = space {
            anyhow::ensure!(tx.query_row("SELECT EXISTS(SELECT 1 FROM spaces WHERE id=? AND (feishu_connections IS NULL OR ? IN (SELECT value FROM json_each(feishu_connections))))",
                params![space,ch.account],|r|r.get::<_,bool>(0))?,"Enable the connection in this Space first");
        }
        tx.execute("INSERT INTO feishu_remote_projects VALUES(?,?,?,?,?,?) ON CONFLICT(account,host,project) DO UPDATE SET name=excluded.name,space_name=excluded.space_name,icon=excluded.icon",
            params![ch.account,ch.host,ch.project,metadata["name"].as_str(),metadata["space_name"].as_str(),metadata["icon"].as_str()])?;
        tx.execute(
            "INSERT OR IGNORE INTO remote_channels VALUES(?,?,?,'feishu',?,?)",
            params![ch.host, ch.project, space, ch.account, ch.target],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[derive(Default, Deserialize)]
pub(super) struct CatalogQuery {
    #[serde(default)]
    profiles: bool,
}
pub(super) async fn catalog(
    State(app): State<Arc<App>>,
    Query(query): Query<CatalogQuery>,
) -> ApiResult {
    let requested = query
        .profiles
        .then(|| jiff::Timestamp::now().as_millisecond());
    if let Some(at) = requested {
        app.feishu
            .profile_requested_at
            .store(at, std::sync::atomic::Ordering::Relaxed);
    }
    let mut f = super::feishu::account_rows(&app, requested)?;
    // Only publish connection status to the catalog, never the authorization QR.
    for row in &mut f {
        let id = row["id"].as_str().unwrap();
        let route = super::feishu::route_status(&app, id, false)?;
        let status = app.feishu.status(&app.data, id).unwrap_or_default();
        row["route"] = route;
        if status["profiles"] != true {
            row.as_object_mut().unwrap().remove("profile_pending");
        }
        if !status.is_null() {
            row["phase"] = status["phase"].clone();
            row["enabled"] = status["enabled"].clone();
        }
    }
    let Json(s) = super::slack_accounts(State(app.clone())).await?;
    let owner: String = app.db.host_id().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"host_id":owner,"feishu":f,"slack":s})))
}
fn external_rows(app: &App, f: &Filter) -> Result<Vec<Value>> {
    let conn = app.db.0.lock().unwrap();
    let mut q=conn.prepare("SELECT c.project_id,c.platform,c.owner,c.account,c.target,c.legacy FROM external_channels c JOIN space_projects p ON p.project_id=c.project_id JOIN spaces s ON s.id=p.space_id WHERE (?1 IS NULL OR c.project_id=?1) AND (?2 IS NULL OR (owner=?2 AND (CASE platform WHEN 'feishu' THEN feishu_connections ELSE slack_connections END IS NULL OR owner||'/'||account IN (SELECT value FROM json_each(CASE platform WHEN 'feishu' THEN feishu_connections ELSE slack_connections END))))) AND (?3 IS NULL OR platform=?3) AND (?4 IS NULL OR account=?4)").map_err(anyhow::Error::from)?;
    let rows=q.query_map(params![f.project,f.host,f.platform,f.account],|r|Ok(json!({"project_id":r.get::<_,String>(0)?,"platform":r.get::<_,String>(1)?,"owner":r.get::<_,String>(2)?,"account":r.get::<_,String>(3)?,"target":r.get::<_,String>(4)?,"kind":"chat","legacy":r.get::<_,bool>(5)?}))).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
    Ok(rows)
}
// The account host is authoritative. Reconcile an executor's local copy on
// reads, including the first read after an offline role or membership change.
pub(super) async fn registered(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    let mut rows = {
        let db = app.db.0.lock().unwrap();
        let mut q=db.prepare("SELECT project,account,target FROM remote_channels c LEFT JOIN spaces s ON c.space=s.id
            WHERE platform='feishu' AND host=?1 AND ((?2 IS NULL AND space IS NULL) OR
            (project=?2 AND (s.feishu_connections IS NULL OR account IN (SELECT value FROM json_each(s.feishu_connections)))))").map_err(anyhow::Error::from)?;
        let rows = q
            .query_map(params![f.host, f.project], |r| {
                Ok(
                    json!({"project_id":r.get::<_,String>(0)?,"account":r.get::<_,String>(1)?,
                "target":r.get::<_,String>(2)?,"kind":"chat"}),
                )
            })
            .map_err(anyhow::Error::from)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(anyhow::Error::from)?;
        rows
    };
    if f.names == Some(true) {
        super::feishu::describe_chats(&app.data, &mut rows);
        return Ok(Json(Value::Array(rows)));
    }
    // Radar and earlier peers consume the original triples.
    let rows = rows
        .iter()
        .map(|row| json!([row["project_id"], row["account"], row["target"]]))
        .collect::<Vec<_>>();
    Ok(Json(json!(rows)))
}

pub(super) async fn external(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    let mut rows = external_rows(&app, &f)?;
    let mut owners = std::collections::HashSet::new();
    for row in &rows {
        if row["platform"] != "feishu" {
            continue;
        }
        let owner = row["owner"].as_str().unwrap();
        if row["legacy"] == true {
            let ch = Channel {
                host: String::new(),
                space: String::new(),
                project: row["project_id"].as_str().unwrap().into(),
                platform: "feishu".into(),
                account: format!("{owner}/{}", row["account"].as_str().unwrap()),
                target: row["target"].as_str().unwrap().into(),
                action: Some("add".into()),
            };
            if save_feishu(&app, &ch).await.is_err() {
                continue;
            }
        }
        if f.host.is_none() || f.names != Some(false) {
            owners.insert(owner.to_owned());
        }
    }
    for owner in owners {
        let Some(peer) = app.peers.get(&owner) else {
            continue;
        };
        let path = format!(
            "/v1/connectors/feishu/external?host={}&names=true",
            app.db.host_id().map_err(anyhow::Error::from)?
        );
        let Ok((StatusCode::OK, bytes, _)) = app
            .peers
            .forward(
                &peer,
                axum::http::Method::GET,
                &path,
                Default::default(),
                None,
            )
            .await
        else {
            continue;
        };
        let Ok(groups) = serde_json::from_slice::<Vec<Value>>(&bytes) else {
            continue;
        };
        let db = app.db.0.lock().unwrap();
        for row in &mut rows {
            if row["platform"] != "feishu" || row["owner"] != owner {
                continue;
            }
            let found = groups.iter().find(|group| {
                if group.is_array() {
                    group[0] == row["project_id"]
                        && group[1] == row["account"]
                        && group[2] == row["target"]
                } else {
                    group["project_id"] == row["project_id"]
                        && group["account"] == row["account"]
                        && group["target"] == row["target"]
                }
            });
            if let Some(group) = found {
                for field in ["name", "avatar"] {
                    if let Some(value) = group.get(field) {
                        row[field] = value.clone();
                    }
                }
            } else if f.host.is_none() {
                db.execute("DELETE FROM external_channels WHERE platform='feishu' AND project_id=? AND owner=? AND account=? AND target=?",
                    params![row["project_id"].as_str(),owner,row["account"].as_str(),row["target"].as_str()]).map_err(anyhow::Error::from)?;
                *row = Value::Null;
            }
        }
    }
    rows.retain(|row| !row.is_null());
    for row in &mut rows {
        row.as_object_mut().unwrap().remove("legacy");
    }
    Ok(Json(json!(rows)))
}
