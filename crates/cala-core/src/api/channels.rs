use super::*;
use crate::connectors::{feishu::Binding, slack::Worker};
use rusqlite::params;
#[derive(Deserialize)]
pub(super) struct Filter {
    host: Option<String>,
    project: Option<String>,
    platform: Option<String>,
    account: Option<String>,
}
pub(super) async fn remote(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let mut q=c.prepare("SELECT host,project,space,platform,account,target FROM remote_channels c JOIN spaces s ON c.space=s.id WHERE (?1 IS NULL OR host=?1) AND (?2 IS NULL OR project=?2) AND (?3 IS NULL OR platform=?3) AND (?4 IS NULL OR (account=?4 AND (CASE platform WHEN 'feishu' THEN s.feishu_connections ELSE s.slack_connections END IS NULL OR account IN (SELECT value FROM json_each(CASE platform WHEN 'feishu' THEN s.feishu_connections ELSE s.slack_connections END)))))").map_err(anyhow::Error::from)?;
    let rows=q.query_map(params![f.host,f.project,f.platform,f.account],|r|Ok(json!({"host":r.get::<_,String>(0)?,"project_id":r.get::<_,String>(1)?,"space_id":r.get::<_,String>(2)?,"platform":r.get::<_,String>(3)?,"account":r.get::<_,String>(4)?,"target":r.get::<_,String>(5)?,"kind":"chat"}))).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
    Ok(Json(json!(rows)))
}
#[derive(Deserialize)]
pub(super) struct Channel {
    host: String,
    project: String,
    space: String,
    platform: String,
    account: String,
    target: String,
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
                let allowed:bool=tx.query_row("SELECT CASE ?2 WHEN 'feishu' THEN feishu_connections ELSE slack_connections END IS NULL OR ?3 IN (SELECT value FROM json_each(CASE ?2 WHEN 'feishu' THEN feishu_connections ELSE slack_connections END)) FROM spaces JOIN space_projects ON space_projects.space_id=spaces.id WHERE project_id=?1",params![ch.project,ch.platform,ch.account],|r|r.get(0)).map_err(anyhow::Error::from)?;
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
                tx.execute("INSERT INTO external_channels VALUES(?,?,?,?,?) ON CONFLICT(project_id,platform) DO UPDATE SET owner=excluded.owner,account=excluded.account,target=excluded.target",params![ch.project,ch.platform,owner,id,ch.target]).map_err(anyhow::Error::from)?;
                let sql = if ch.platform == "slack" {
                    "DELETE FROM slack_bindings WHERE project_id=?"
                } else {
                    "DELETE FROM feishu_bindings WHERE project_id=? AND kind='chat'"
                };
                tx.execute(sql, [&ch.project])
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
        } else if ch.platform == "feishu" {
            app.db.unbind_feishu(&ch.project, "chat")?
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
    if local && ch.platform == "feishu" {
        app.db.bind_feishu(
            &app.data,
            &Binding {
                project_id: ch.project,
                account: Some(ch.account),
                space_id: None,
                kind: "chat".into(),
                target: ch.target,
            },
        )?;
        return Ok(Json(json!({})));
    }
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
    if ch.platform == "feishu"
        && !crate::connectors::feishu::Worker::configured(&app.data, &ch.account)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Connect this Feishu account first".into(),
        ));
    }
    if ch.platform == "slack" && !Worker::configured(&Worker::directory(&app.data, &ch.account)?) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown Slack connection".into(),
        ));
    }
    let c = app.db.0.lock().unwrap();
    let changed=c.execute("INSERT INTO remote_channels SELECT ?1,?2,id,?4,?5,?6 FROM spaces s WHERE id=?3 AND (?4<>'feishu' OR EXISTS(SELECT 1 FROM feishu_accounts WHERE id=?5)) AND (CASE ?4 WHEN 'feishu' THEN feishu_connections ELSE slack_connections END IS NULL OR ?5 IN (SELECT value FROM json_each(CASE ?4 WHEN 'feishu' THEN feishu_connections ELSE slack_connections END))) ON CONFLICT(host,project,platform) DO UPDATE SET account=excluded.account,target=excluded.target,space=excluded.space",params![ch.host,ch.project,ch.space,ch.platform,ch.account,ch.target]).map_err(anyhow::Error::from)?;
    if changed == 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enable the connection in this Space first".into(),
        ));
    }
    Ok(Json(json!({})))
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
        let status = app.feishu.status(&app.data, id).unwrap_or_default();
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
pub(super) async fn external(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let mut q=conn.prepare("SELECT c.project_id,c.platform,c.owner,c.account,c.target FROM external_channels c JOIN space_projects p ON p.project_id=c.project_id JOIN spaces s ON s.id=p.space_id WHERE (?1 IS NULL OR c.project_id=?1) AND (?2 IS NULL OR (owner=?2 AND (CASE platform WHEN 'feishu' THEN feishu_connections ELSE slack_connections END IS NULL OR owner||'/'||account IN (SELECT value FROM json_each(CASE platform WHEN 'feishu' THEN feishu_connections ELSE slack_connections END))))) AND (?3 IS NULL OR platform=?3) AND (?4 IS NULL OR account=?4)").map_err(anyhow::Error::from)?;
    let rows=q.query_map(params![f.project,f.host,f.platform,f.account],|r|Ok(json!({"project_id":r.get::<_,String>(0)?,"platform":r.get::<_,String>(1)?,"owner":r.get::<_,String>(2)?,"account":r.get::<_,String>(3)?,"target":r.get::<_,String>(4)?,"kind":"chat"}))).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
    Ok(Json(json!(rows)))
}
