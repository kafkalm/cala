use super::*;
use rusqlite::params;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/v1/radar/scanners", get(scanners))
        .route("/v1/connectors/feishu/history", post(feishu_history))
        .route(
            "/v1/radar/scanners/{channel}",
            axum::routing::patch(set_concurrency),
        )
        .route("/v1/projects/{id}/radar", get(show).patch(configure))
        .route("/v1/projects/{id}/radar/findings", get(findings))
        .route("/v1/projects/{id}/radar/start", post(start_radar))
        .route("/v1/projects/{id}/radar/stop", post(stop_radar))
        .route("/v1/projects/{id}/radar/restart", post(restart_analysis))
        .route("/v1/projects/{id}/radar/sources", post(add))
        .route("/v1/projects/{id}/radar/channels/{kind}", get(list_sources))
        .route(
            "/v1/projects/{id}/radar/channels/{kind}/{target}/remove",
            post(remove_source),
        )
        .route(
            "/v1/projects/{id}/radar/sources/{source}/messages",
            post(ingest),
        )
        .route(
            "/v1/projects/{id}/radar/sources/{source}",
            axum::routing::patch(toggle),
        )
        .route(
            "/v1/projects/{id}/radar/findings/{finding}/evidence",
            get(evidence),
        )
        .route(
            "/v1/projects/{id}/radar/findings/{finding}/start",
            post(start),
        )
        .route(
            "/v1/projects/{id}/radar/findings/{finding}/archive",
            post(archive),
        )
        .route(
            "/v1/projects/{id}/radar/findings/{finding}/restore",
            post(restore),
        )
}
async fn scanners(State(app): State<Arc<App>>) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    let mut rows = Vec::new();
    for channel in crate::radar::Scanner::ALL {
        rows.push(json!({"channel": channel, "concurrency": channel.concurrency(&db)?}));
    }
    Ok(Json(json!({"scanners": rows})))
}

#[derive(Deserialize)]
struct ScannerSettings {
    concurrency: std::num::NonZeroU16,
}

async fn set_concurrency(
    State(app): State<Arc<App>>,
    Path(channel): Path<crate::radar::Scanner>,
    Json(input): Json<ScannerSettings>,
) -> ApiResult {
    channel.configure(&app.db.0.lock().unwrap(), input.concurrency)?;
    Ok(Json(
        json!({"channel": channel, "concurrency": input.concurrency}),
    ))
}

fn set_running(app: &App, project: &str, running: bool) -> ApiResult {
    app.db.0.lock().unwrap().execute("INSERT INTO project_radars(project,running,generation) VALUES(?1,?2,NOT ?2) ON CONFLICT(project) DO UPDATE SET running=excluded.running,generation=generation+1 WHERE running!=excluded.running",params![project,running]).map_err(anyhow::Error::from)?;
    Ok(Json(json!({"running":running})))
}
async fn start_radar(State(app): State<Arc<App>>, Path(p): Path<String>) -> ApiResult {
    set_running(&app, &p, true)
}
async fn stop_radar(State(app): State<Arc<App>>, Path(p): Path<String>) -> ApiResult {
    set_running(&app, &p, false)
}

#[derive(Deserialize)]
struct RestartQuery {
    analysis_id: Option<String>,
}

async fn restart_analysis(
    State(app): State<Arc<App>>,
    Path(p): Path<String>,
    Query(query): Query<RestartQuery>,
) -> ApiResult {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let running: bool = tx.query_row(
        "SELECT COALESCE(r.running,1) FROM projects p LEFT JOIN project_radars r ON r.project=p.id WHERE p.id=?",
        [&p], |r| r.get(0),
    ).map_err(anyhow::Error::from)?;
    if !running {
        return Err(ApiError(StatusCode::CONFLICT, "Radar is paused".into()));
    }
    let active = app.radar_analyses.lock().unwrap();
    // A delayed click or retry from another device must not cancel a newer batch.
    if let Some(expected) = query.analysis_id {
        if expected != active.get(&p).map(|a| a.id.to_string()).unwrap_or_default() {
            return Ok(Json(json!({"restarted":false})));
        }
    }
    let restarted = if let Some(batch) = active.get(&p) {
        batch.cancel.abort();
        true
    } else {
        // During backoff there is no Agent to stop. Retry now, keeping split sizes.
        let project = tx.execute(
            "UPDATE project_radars SET analysis_retry_at=0 WHERE project=? AND analysis_retry_at>unixepoch()",
            [&p],
        ).map_err(anyhow::Error::from)?;
        let reports = tx.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch() WHERE analyzed=0 AND retry_at>unixepoch()
             AND source IN (SELECT id FROM radar_sources WHERE project=?)",
            [&p],
        ).map_err(anyhow::Error::from)?;
        project + reports > 0
    };
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"restarted":restarted})))
}

#[derive(Deserialize)]
struct SnapshotQuery {
    #[serde(default = "include_findings")]
    include_findings: bool,
}
fn include_findings() -> bool {
    true
}
async fn show(
    State(app): State<Arc<App>>,
    Path(p): Path<String>,
    Query(query): Query<SnapshotQuery>,
) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let mut snapshot = crate::radar::snapshot_options(&conn, &p, query.include_findings)?;
    if snapshot["running"] == true && snapshot["analysis_pending"] != 0 {
        if let Some(batch) = app.radar_analyses.lock().unwrap().get(&p) {
            snapshot["analysis_id"] = json!(batch.id);
            snapshot["analysis_elapsed_ms"] = json!(batch.started.elapsed().as_millis());
        }
    }
    let groups = bound_groups(&conn, &p, None)?;
    drop(conn);
    if let Some((_, account)) = groups.first() {
        snapshot["project_group_account"] = json!(account);
    }
    snapshot["project_groups"] = groups
        .into_iter()
        .map(|(target, account)| json!({"target":target,"account":account}))
        .collect();
    super::feishu::describe_chats(&app.data, snapshot["sources"].as_array_mut().unwrap());
    Ok(Json(snapshot))
}

async fn findings(
    State(app): State<Arc<App>>,
    Path(p): Path<String>,
    Query(query): Query<crate::radar::browse::PageQuery>,
) -> ApiResult {
    Ok(Json(crate::radar::browse::findings(
        &app.db.0.lock().unwrap(),
        &p,
        &query,
    )?))
}
#[derive(Deserialize)]
struct Settings {
    auto_start: bool,
}
async fn configure(
    State(app): State<Arc<App>>,
    Path(p): Path<String>,
    Json(input): Json<Settings>,
) -> ApiResult {
    app.db.0.lock().unwrap().execute("INSERT INTO project_radars(project,auto_start) VALUES(?,?) ON CONFLICT(project) DO UPDATE SET auto_start=excluded.auto_start",params![p,input.auto_start]).map_err(anyhow::Error::from)?;
    Ok(Json(json!({"auto_start":input.auto_start})))
}
#[derive(Deserialize)]
struct Source {
    account: Option<String>,
    kind: String,
    target: Option<String>,
}
async fn add(
    State(app): State<Arc<App>>,
    Path(p): Path<String>,
    Json(s): Json<Source>,
) -> ApiResult {
    if s.kind == "feishu" && s.target.is_none() {
        let remote = peer_groups(&app, &p, s.account.as_deref()).await?;
        let mut conn = app.db.0.lock().unwrap();
        let tx = conn.transaction().map_err(anyhow::Error::from)?;
        let mut groups = bound_groups(&tx, &p, s.account.as_deref())?;
        // A local binding can outlive its sign-in. Peer credentials stay on their host.
        groups.retain(|(_, id)| crate::connectors::feishu::Worker::configured(&app.data, id));
        for (target, account) in remote {
            if tx.query_row("SELECT feishu_connections IS NULL OR ?1 IN (SELECT value FROM json_each(feishu_connections))
                FROM spaces s JOIN space_projects sp ON sp.space_id=s.id WHERE sp.project_id=?2",
                params![account,p],|r|r.get::<_,bool>(0)).map_err(anyhow::Error::from)? {
                groups.push((target,account));
            }
        }
        if groups.is_empty() {
            return Err(invalid(
                "Bind a Feishu project group first or specify its chat ID",
            ));
        }
        let mut ids = Vec::new();
        for (target, account) in groups {
            if !target.starts_with("oc_") {
                return Err(invalid("Expected Feishu chat ID"));
            }
            ids.push(add_source(&tx, &p, "feishu", &target, &account)?);
        }
        tx.commit().map_err(anyhow::Error::from)?;
        return Ok(Json(json!({"id":ids[0],"ids":ids})));
    }
    let conn = app.db.0.lock().unwrap();
    let requested_account = s.account;
    let target = s.target.unwrap_or_default();
    let target = target.trim();
    required(target)?;
    let mut account = String::new();
    match s.kind.as_str() {
        "feishu" => {
            if !target.starts_with("oc_") {
                return Err(invalid("Expected Feishu chat ID"));
            }
            let mut candidates = conn.prepare("SELECT a.id FROM spaces s JOIN space_projects sp ON sp.space_id=s.id JOIN feishu_accounts a ON (s.feishu_connections IS NULL OR a.id IN (SELECT value FROM json_each(s.feishu_connections))) WHERE sp.project_id=?1 AND (?2 IS NULL OR a.id=?2) ORDER BY (a.id=s.feishu_account) DESC,a.rowid").map_err(anyhow::Error::from)?;
            let mut rows = candidates.query(params![p, requested_account]).map_err(anyhow::Error::from)?;
            account = loop {
                let row = rows.next().map_err(anyhow::Error::from)?
                    .ok_or_else(|| invalid("Select a Feishu account available in this Space"))?;
                let id: String = row.get(0).map_err(anyhow::Error::from)?;
                if crate::connectors::feishu::Worker::configured(&app.data, &id) {
                    break id;
                }
            };
        }
        "reddit"
            if target
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_') => {}
        "gmail" => {
            account=requested_account.unwrap_or_default();
            if !crate::radar::email::gmail::accounts(&app.data)?.contains(&account) {return Err(invalid("Connect this Google account first"));}
        }
        "email" => {
            account = requested_account.unwrap_or_default().trim().to_owned();
            if !account.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty() && !domain.is_empty() && !domain.contains('@')
            }) || account.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err(invalid("Expected an email address"));
            }
            if target.chars().any(char::is_control) { return Err(invalid("Invalid IMAP folder")); }
        }
        "github" | "x" | "push" => {}
        _ => {
            return Err(invalid(
                "Expected GitHub repository, x search query, reddit subreddit name, feishu chat ID, IMAP folder, or push source",
            ))
        }
    }
    let target = if s.kind == "github" {
        crate::radar::github::repository(target)
            .ok_or_else(|| invalid("Expected owner/repo or a GitHub repository URL"))?
    } else if s.kind == "reddit" {
        target.to_ascii_lowercase()
    } else {
        target.into()
    };
    let id = add_source(&conn, &p, &s.kind, &target, &account)?;
    Ok(Json(json!({"id":id})))
}

// The account host keeps the bindings and credentials for a paired executor.
async fn peer_groups(
    app: &App,
    project: &str,
    account: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let mut groups = Vec::new();
    let path = format!(
        "/v1/connectors/feishu/external?host={}&project={}",
        app.db.host_id()?,
        url::form_urlencoded::byte_serialize(project.as_bytes()).collect::<String>()
    );
    for peer in app.peers.all() {
        let info = peer.info();
        let Some(owner) = info["host_id"].as_str() else {
            continue;
        };
        if account.is_some_and(|a| !a.starts_with(owner)) {
            continue;
        }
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
        for [_, id, target] in serde_json::from_slice::<Vec<[String; 3]>>(&bytes)? {
            let key = format!("{owner}/{id}");
            if account.is_none_or(|a| a == key) {
                groups.push((target, key));
            }
        }
    }
    Ok(groups)
}

async fn feishu_history(
    State(app): State<Arc<App>>,
    Json(request): Json<crate::radar::GroupHistory>,
) -> ApiResult {
    Ok(Json(crate::radar::group_history(&app, request).await?))
}

fn bound_groups(
    conn: &rusqlite::Connection,
    project: &str,
    account: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let mut q=conn.prepare("SELECT b.target,b.account FROM feishu_bindings b
        JOIN space_projects sp USING(project_id) JOIN spaces s ON s.id=sp.space_id
        WHERE b.project_id=?1 AND b.kind='chat' AND (?2 IS NULL OR b.account=?2)
        AND (s.feishu_connections IS NULL OR b.account IN (SELECT value FROM json_each(s.feishu_connections)))
        ORDER BY b.rowid")?;
    let rows = q.query_map(params![project, account], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn add_source(
    conn: &rusqlite::Connection,
    p: &str,
    kind: &str,
    target: &str,
    account: &str,
) -> Result<String> {
    Ok(conn.query_row("INSERT INTO radar_sources(id,project,kind,target,account) VALUES(?,?,?,?,?) ON CONFLICT(project,kind,target,account) DO UPDATE SET enabled=1,since=CASE WHEN removed THEN unixepoch() ELSE since END,removed=0 RETURNING id",params![uuid::Uuid::new_v4().to_string(),p,kind,target,account],|r|r.get(0))?)
}
async fn list_sources(
    State(app): State<Arc<App>>,
    Path((project, kind)): Path<(String, String)>,
) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let rows = crate::radar::values(&c, "SELECT json_object('id',id,'target',target,'account',account,'enabled',json(iif(enabled,'true','false')),'error',error) FROM radar_sources WHERE project=? AND kind=? AND removed=0 ORDER BY rowid", [&project,&kind])?;
    Ok(Json(json!({"sources":rows})))
}

async fn remove_source(
    State(app): State<Arc<App>>,
    Path((project, kind, target)): Path<(String, String, String)>,
) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let mut stmt = c.prepare("SELECT id FROM radar_sources WHERE project=? AND kind=? AND (id=?3 OR target=?3) AND removed=0").map_err(anyhow::Error::from)?;
    let ids = stmt
        .query_map([project, kind, target], |r| r.get::<_, String>(0))
        .map_err(anyhow::Error::from)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(anyhow::Error::from)?;
    match ids.as_slice() {
        [] => Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown Radar source".into(),
        )),
        [id] => {
            c.execute("UPDATE radar_sources SET removed=1,enabled=0,cursor=NULL,error=NULL,next_poll=0 WHERE id=?", [id]).map_err(anyhow::Error::from)?;
            Ok(Json(json!({"removed":id})))
        }
        _ => Err(invalid(
            "Multiple accounts monitor this target. Use its source ID.",
        )),
    }
}

fn invalid(msg: &str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}
#[derive(Deserialize)]
struct Toggle {
    enabled: bool,
}
async fn toggle(
    State(app): State<Arc<App>>,
    Path((p, id)): Path<(String, String)>,
    Json(input): Json<Toggle>,
) -> ApiResult {
    let n = app
        .db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE radar_sources SET enabled=? WHERE project=? AND id=? AND removed=0",
            params![input.enabled, p, id],
        )
        .map_err(anyhow::Error::from)?;
    if n == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown source".into()));
    }
    Ok(Json(json!({"enabled":input.enabled})))
}
async fn evidence(
    State(app): State<Arc<App>>,
    Path((p, id)): Path<(String, String)>,
    Query(query): Query<crate::radar::browse::PageQuery>,
) -> ApiResult {
    Ok(Json(crate::radar::browse::evidence(
        &app.db.0.lock().unwrap(),
        &p,
        &id,
        &query,
    )?))
}
async fn start(State(app): State<Arc<App>>, Path((p, id)): Path<(String, String)>) -> ApiResult {
    Ok(Json(crate::commands::start_finding(&app, &p, &id, None)?))
}
fn set_archived(app: &App, p: &str, id: &str, value: bool) -> ApiResult {
    let changed=app.db.0.lock().unwrap().execute("UPDATE radar_findings SET archived=?,auto_start=0,start_error=NULL WHERE project=? AND id=? AND topic_id IS NULL",params![value,p,id]).map_err(anyhow::Error::from)?;
    if changed == 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Expected an unstarted finding in this Project".into(),
        ));
    }
    Ok(Json(json!({"status":if value{"archived"}else{"pending"}})))
}
async fn archive(State(app): State<Arc<App>>, Path((p, id)): Path<(String, String)>) -> ApiResult {
    set_archived(&app, &p, &id, true)
}
async fn restore(State(app): State<Arc<App>>, Path((p, id)): Path<(String, String)>) -> ApiResult {
    set_archived(&app, &p, &id, false)
}

#[derive(Deserialize)]
struct Message {
    external_id: String,
    text: String,
    url: Option<String>,
}

async fn ingest(
    State(app): State<Arc<App>>,
    Path((p, id)): Path<(String, String)>,
    Json(m): Json<Message>,
) -> ApiResult {
    required(&m.external_id)?;
    required(&m.text)?;
    let conn = app.db.0.lock().unwrap();
    let enabled:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM radar_sources WHERE project=? AND id=? AND enabled AND kind='push' AND COALESCE((SELECT running FROM project_radars WHERE project=?1),1))",[&p,&id],|r|r.get(0)).map_err(anyhow::Error::from)?;
    if !enabled {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Expected a running Radar with an enabled push source in this Project".into(),
        ));
    }
    crate::radar::record(&conn, &id, &m.external_id, &m.text, m.url.as_deref())?;
    Ok(Json(json!({"received":true})))
}
