use super::*;
use crate::connectors::feishu::{brand, draft_account, Binding, Worker};
use rusqlite::{params, Connection, OptionalExtension};
#[derive(Deserialize)]
pub(super) struct Filter {
    #[serde(default)]
    radar: bool,
    account: Option<String>,
    draft: Option<String>,
    cursor: Option<String>,
}

fn group_page(response: &Value) -> Result<Value> {
    use anyhow::ensure;
    ensure!(
        response["code"] == 0,
        "Feishu group list unavailable (code {})",
        response["code"]
    );
    let data = &response["data"];
    let groups: Vec<_> = data["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["chat_status"] == "normal" && row["chat_mode"] != "p2p")
        .filter_map(|row| {
            let target = row["chat_id"].as_str()?;
            let avatar = row["avatar"]
                .as_str()
                .filter(|url| url.starts_with("https://"));
            let name = row["name"].as_str().unwrap_or_default().trim();
            Some(json!({"target":target, "name":name, "avatar":avatar}))
        })
        .collect();
    let cursor = (data["has_more"] == true)
        .then(|| data["page_token"].as_str())
        .flatten();
    Ok(json!({"groups":groups,"cursor":cursor}))
}

pub(super) async fn groups(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let cursor = filter.cursor.clone();
    let account = selected(&app, filter)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(anyhow::Error::from)?;
    let mut query = vec![("page_size", "100"), ("sort_type", "ByActiveTimeDesc")];
    if let Some(cursor) = cursor.as_deref() {
        query.push(("page_token", cursor));
    }
    let response =
        crate::connectors::feishu::im_get(&app.data, &client, &account, "chats", &query).await?;
    let page = group_page(&response)?;
    // The worker owns feishu-chats.json and refreshes bound groups only.
    // The picker also covers newly selected and Radar-only groups.
    let dir = Worker::directory(&app.data, &account);
    let path = dir.join("feishu-directory.json");
    let mut directory = read_chats(&path);
    let mut changed = false;
    for row in page["groups"].as_array().unwrap() {
        let id = row["target"].as_str().unwrap();
        let profile = json!({"name":row["name"], "avatar":row["avatar"]});
        if directory.get(id) != Some(&profile) {
            directory.insert(id.to_owned(), profile);
            changed = true;
        }
    }
    if changed {
        if let Ok(file) = tempfile::NamedTempFile::new_in(dir) {
            if serde_json::to_writer(&file, &directory).is_ok() {
                let _ = file.persist(path);
            }
        }
    }
    Ok(Json(page))
}

fn read_chats(path: &std::path::Path) -> serde_json::Map<String, Value> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn chat_cache(data: &std::path::Path, account: &str) -> Value {
    let dir = Worker::directory(data, account);
    let mut chats = Value::Object(read_chats(&dir.join("feishu-directory.json")));
    for (id, row) in read_chats(&dir.join("feishu-chats.json")) {
        if chats[&id].is_string() {
            chats[&id] = json!({"name":chats[&id]});
        }
        for field in ["name", "avatar"] {
            if let Some(text) = row[field].as_str().filter(|v| !v.trim().is_empty()) {
                chats[&id][field] = json!(text);
            }
        }
    }
    chats
}

fn chat_name<'a>(cache: &'a Value, target: &str) -> Option<&'a str> {
    let chat = &cache[target];
    chat["name"]
        .as_str()
        .or_else(|| chat.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

// Read each group cache once per account, regardless of how many projects share a group.
pub(super) fn describe_chats(data: &std::path::Path, rows: &mut [Value]) {
    let mut caches = std::collections::HashMap::new();
    for row in rows {
        if (row["kind"] != "chat" && row["kind"] != "feishu")
            || (!row["platform"].is_null() && row["platform"] != "feishu")
        {
            continue;
        }
        let (Some(account), Some(target)) = (row["account"].as_str(), row["target"].as_str())
        else {
            continue;
        };
        let cache = caches
            .entry(account.to_owned())
            .or_insert_with(|| chat_cache(data, account));
        let avatar = cache[target]["avatar"]
            .as_str()
            .filter(|s| s.starts_with("https://"));
        if let Some(name) = chat_name(cache, target) {
            row["name"] = json!(name);
        }
        if let Some(avatar) = avatar {
            row["avatar"] = json!(avatar);
        }
    }
}

fn group_names(data: &std::path::Path, account: &str, projects: &[Value]) -> Value {
    let cache = chat_cache(data, account);
    let mut names = json!({});
    for id in projects
        .iter()
        .filter_map(|p| p["groups"].as_array())
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(name) = chat_name(&cache, id) {
            names[id] = json!(name);
        }
    }
    names
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let mut result = json!({"bindings":app.db.feishu_bindings(filter.account.as_deref())?});
    describe_chats(&app.data, result["bindings"].as_array_mut().unwrap());
    if let Some(account) = filter.account.as_deref() {
        let db = app.db.0.lock().unwrap();
        result["route"] = routing(&db, account)?;
        let mut q=db.prepare("SELECT r.host,r.project,
            (SELECT json_group_array(target) FROM remote_channels c
             WHERE c.account=r.account AND c.host=r.host AND c.project=r.project AND c.platform='feishu')
            FROM feishu_remote_projects r WHERE r.account=?").map_err(anyhow::Error::from)?;
        let mut rows = q.query([account]).map_err(anyhow::Error::from)?;
        let mut remote = Vec::new();
        while let Some(row) = rows.next().map_err(anyhow::Error::from)? {
            let host: String = row.get(0).map_err(anyhow::Error::from)?;
            let project: String = row.get(1).map_err(anyhow::Error::from)?;
            let groups: String = row.get(2).map_err(anyhow::Error::from)?;
            remote.push(json!({"host":host,"project_id":project,"groups":serde_json::from_str::<Value>(&groups).map_err(anyhow::Error::from)?}));
        }
        result["remote_projects"] = remote.into();
    }
    // Deliver settings refresh requests on the worker's existing local poll.
    let requested = app
        .feishu
        .profile_requested_at
        .load(std::sync::atomic::Ordering::Relaxed);
    if filter.account.is_some() && requested > 0 {
        result["profile_requested_at"] = json!(requested);
    }
    Ok(Json(result))
}
pub(super) async fn bind(State(app): State<Arc<App>>, Json(binding): Json<Binding>) -> ApiResult {
    app.db.bind_feishu(&app.data, &binding)?;
    Ok(Json(json!(binding)))
}
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path((project, kind)): Path<(String, String)>,
) -> ApiResult {
    app.db.unbind_feishu(&project, &kind)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub(super) struct AccountName {
    draft: Option<String>,
    name: String,
}
pub(super) async fn accounts(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(Value::Array(account_rows(&app, None)?)))
}
pub(super) fn account_rows(app: &App, requested: Option<i64>) -> Result<Vec<Value>> {
    let accounts = {
        let c = app.db.0.lock().unwrap();
        let mut q = c.prepare("SELECT id,name FROM feishu_accounts ORDER BY rowid")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    Ok(accounts
        .into_iter()
        .filter(|(id, _)| Worker::configured(&app.data, id))
        .map(|(id, fallback)| {
            let file = Worker::directory(&app.data, &id).join("feishu-profile.json");
            let profile: Value = std::fs::read(file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let name = profile["name"].as_str().unwrap_or(&fallback);
            let mut row = json!({"id":id,"brand":brand(&id),"name":name});
            if let Some(url) = profile["avatar_url"]
                .as_str()
                .filter(|url| url.starts_with("https://"))
            {
                row["avatar_url"] = json!(url);
            }
            if requested
                .is_some_and(|at| at >= profile["refresh_after"].as_i64().unwrap_or_default())
            {
                row["profile_pending"] = json!(true);
            }
            row
        })
        .collect())
}
pub(super) async fn add_account(
    State(app): State<Arc<App>>,
    Json(body): Json<AccountName>,
) -> ApiResult {
    let name = body.name.trim();
    required(name)?;
    // A new scan only becomes a selectable account after Feishu grants credentials.
    let id = match body.draft.as_deref() {
        Some(id) => draft_account(id)?,
        None => uuid::Uuid::new_v4().to_string(),
    };
    if body.draft.is_some() && !crate::connectors::feishu::Worker::configured(&app.data, &id) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Authorization pending".into(),
        ));
    }
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(anyhow::Error::from)?;
    let inserted = tx
        .execute(
            "INSERT OR IGNORE INTO feishu_accounts VALUES (?1,?2)",
            [&id, name],
        )
        .map_err(anyhow::Error::from)?;
    if inserted == 0 {
        tx.execute(
            "UPDATE feishu_accounts SET name=?2 WHERE id=?1",
            [&id, name],
        )
        .map_err(anyhow::Error::from)?;
    } else if id == "lark" && !Worker::configured(&app.data, "default") {
        // Personal is seeded with just the first slot. Preserve custom selections.
        tx.execute("UPDATE spaces SET feishu_connections=json_array('default','lark') WHERE id='personal' AND feishu_connections=json_array('default')",[]).map_err(anyhow::Error::from)?;
    }
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"id":id,"name":name})))
}
fn selected(app: &App, filter: Filter) -> Result<String> {
    if let Some(draft) = filter.draft {
        return draft_account(&draft);
    }
    let id = filter.account.unwrap_or_else(|| "default".into());
    Ok(app.db.0.lock().unwrap().query_row(
        "SELECT id FROM feishu_accounts WHERE id=?",
        [id],
        |r| r.get(0),
    )?)
}
fn setup_status(app: &App, id: &str, bot: bool) -> ApiResult {
    let mut value = app.feishu.status(&app.data, id)?;
    if bot {
        // QR data stays in native client controls, even for raw CLI API calls.
        if let Some(state) = value.as_object_mut() {
            state.retain(|key, _| matches!(key.as_str(), "phase" | "enabled"))
        }
    }
    Ok(Json(value))
}

pub(super) async fn connect(
    State(app): State<Arc<App>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    Query(filter): Query<Filter>,
) -> ApiResult {
    let draft = filter.draft.is_some();
    let history = filter.radar;
    let id = selected(&app, filter)?;
    if brand(&id) == "lark" && !extensions::supports_lark(&app.data) {
        extensions::change(&app, Some("feishu"), ExtensionAction::Update).await?;
    }
    // A retry after the grant was saved resumes the same app.
    if draft && !Worker::configured(&app.data, &id) {
        app.feishu.start_draft(&app.data, &app.token, &id)?;
    } else {
        app.feishu
            .start_with_history(&app.data, &app.token, &id, history)?;
    }
    // The QR is ephemeral. Only GET returns it, never a persisted write receipt.
    let Json(status) = setup_status(&app, &id, bot.is_some())?;
    if status["phase"] == "scan" {
        return Ok(Json(json!({"phase":"starting"})));
    }
    Ok(Json(status))
}
pub(super) async fn status(
    State(app): State<Arc<App>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    Query(filter): Query<Filter>,
) -> ApiResult {
    setup_status(&app, &selected(&app, filter)?, bot.is_some())
}

pub(super) async fn stop(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    if let Some(draft) = filter.draft {
        app.feishu
            .cancel_draft(&app.data, &draft_account(&draft)?)
            .await?;
        return Ok(Json(json!({"phase":"idle"})));
    }
    let id = selected(&app, filter)?;
    app.feishu.stop(&app.data, &id)?;
    Ok(Json(app.feishu.status(&app.data, &id)?))
}

fn routing(db: &Connection, account: &str) -> Result<Value> {
    let mut value = db
        .query_row(
            "SELECT role,visibility,grant_id FROM feishu_routes WHERE account=?",
            [account],
            |r| {
                Ok(json!({"role":r.get::<_,String>(0)?,
            "visibility":r.get::<_,String>(1)?,"grant":r.get::<_,Option<String>>(2)?}))
            },
        )
        .optional()?
        .unwrap_or(json!({"role":"project","visibility":"private","grant":null}));
    let mut q=db.prepare("SELECT project_id FROM feishu_projects WHERE account=?1 UNION ALL SELECT project FROM feishu_remote_projects WHERE account=?1")?;
    let ids = q
        .query_map([account], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    value["project_ids"] = json!(ids);
    Ok(value)
}

pub(super) fn route_status(app: &App, id: &str, detail: bool) -> Result<Value> {
    let mut value = {
        let db = app.db.0.lock().unwrap();
        let mut value = routing(&db, id)?;
        if detail {
            value["projects"] = eligible_projects(&db, id)?.into();
        }
        value
    };
    if value["grant"].is_string() {
        let file = Worker::directory(&app.data, id).join("feishu-user-status.json");
        let status: Value = std::fs::read(file)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        let mut auth = json!({"phase":"starting","canSend":false,"message":null});
        if status["grant"] == value["grant"] {
            auth["phase"] = status["phase"].clone();
            auth["canSend"] = json!(status["canSend"] == true);
            auth["message"] = status["message"].clone();
            if detail && status["phase"] == "scan" {
                for field in ["qr", "size", "expires"] {
                    auth[field] = status[field].clone();
                }
            }
        }
        value["authorization"] = auth;
    }
    Ok(value)
}

pub(super) async fn route(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let id = selected(&app, filter)?;
    let remote = peer_projects(&app, &id).await?;
    let mut status = route_status(&app, &id, true)?;
    let projects = status["projects"].as_array_mut().unwrap();
    for mut p in remote {
        p.as_object_mut().unwrap().remove("host");
        if let Some(existing) = projects.iter_mut().find(|current| current["id"] == p["id"]) {
            p["groups"] = existing["groups"].take();
            *existing = p;
        } else {
            projects.push(p);
        }
    }
    let names = group_names(&app.data, &id, projects);
    if names.as_object().is_some_and(|map| !map.is_empty()) {
        status["group_names"] = names;
    }
    Ok(Json(status))
}

// Project settings can enable a peer project before the first group is added.
async fn peer_projects(app: &App, account: &str) -> Result<Vec<Value>> {
    let mut pending = tokio::task::JoinSet::new();
    for peer in app.peers.all() {
        let peers = app.peers.clone();
        pending.spawn(async move { peers.snapshot(&peer, false, "/v1/snapshot".into()).await });
    }
    let connection = format!("{}/{}", app.db.host_id()?, account);
    let mut projects = Vec::new();
    while let Some(result) = pending.join_next().await {
        let Ok(Some(board)) = result else { continue };
        if let Some(items) = board["snapshot"]["projects"].as_array() {
            for p in items {
                if p["feishu_connections"]
                    .as_array()
                    .is_some_and(|ids| !ids.iter().any(|id| id == &connection))
                {
                    continue;
                }
                // Every Core has its own built-in inspiration project.
                if p["id"] != "inspiration" {
                    projects.push(json!({"id":p["id"],"name":p["name"],"space":p["space_name"],"icon":p["icon"],
                        "groups":[],"host":board["peer"]["host_id"]}));
                }
            }
        }
    }
    Ok(projects)
}

fn eligible_projects(db: &Connection, id: &str) -> Result<Vec<Value>> {
    let mut stmt=db.prepare("SELECT p.id,p.name,p.icon,s.name,
        (SELECT json_group_array(target ORDER BY rowid) FROM feishu_bindings WHERE project_id=p.id AND account=?1)
        FROM projects p JOIN space_projects sp ON sp.project_id=p.id JOIN spaces s ON s.id=sp.space_id
        WHERE s.feishu_connections IS NULL OR ?1 IN (SELECT value FROM json_each(s.feishu_connections))
        UNION ALL SELECT project,name,icon,space_name,
        (SELECT json_group_array(target ORDER BY rowid) FROM remote_channels c
         WHERE c.account=r.account AND c.host=r.host AND c.project=r.project AND platform='feishu')
        FROM feishu_remote_projects r WHERE account=?1 ORDER BY 4,2")?;
    let mut rows = stmt.query([id])?;
    let mut items = Vec::new();
    while let Some(r) = rows.next()? {
        items.push(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,
        "icon":r.get::<_,Option<String>>(2)?,"space":r.get::<_,String>(3)?,"groups":serde_json::from_str::<Value>(&r.get::<_,String>(4)?)?}));
    }
    Ok(items)
}

#[derive(Deserialize)]
pub(super) struct Route {
    role: Option<String>,
    project_ids: Option<Vec<String>>,
    visibility: Option<String>,
    authorize: Option<bool>,
    #[serde(default)]
    replace_personal: bool,
}

fn configure(db: &mut Connection, id: &str, body: Route, remote: &[Value]) -> Result<Value> {
    use anyhow::ensure;
    ensure!(
        body.role.is_some() || body.project_ids.is_some(),
        "Select a role or projects"
    );
    let tx = db.transaction()?;
    if let Some(role) = body.role.as_deref() {
        configure_role(&tx, id, role, &body)?;
    }
    if let Some(projects) = body.project_ids {
        configure_projects(&tx, id, projects, remote)?;
    }
    tx.commit()?;
    Ok(json!({"saved":true}))
}

fn configure_role(tx: &Connection, id: &str, role: &str, body: &Route) -> Result<()> {
    use anyhow::ensure;
    ensure!(
        matches!(role, "personal" | "project"),
        "Unknown Feishu bot role"
    );
    let visibility = body.visibility.as_deref().unwrap_or("private");
    ensure!(
        matches!(visibility, "private" | "original"),
        "Unknown reply visibility"
    );
    if role == "personal" {
        if body.replace_personal {
            tx.execute("UPDATE feishu_routes SET role='project',visibility='private',grant_id=NULL WHERE role='personal' AND account<>?",[id])?;
        } else {
            ensure!(!tx.query_row("SELECT EXISTS(SELECT 1 FROM feishu_routes WHERE role='personal' AND account<>?)",[id],|r|r.get::<_,bool>(0))?,
                "Cala Bot 已关联其他飞书或 Lark 应用");
        }
    }
    let grant = match (role, body.authorize) {
        ("personal", Some(true)) => Some(uuid::Uuid::new_v4().to_string()),
        ("personal", None) => tx
            .query_row(
                "SELECT grant_id FROM feishu_routes WHERE account=?",
                [id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten(),
        _ => None,
    };
    tx.execute("INSERT INTO feishu_routes(account,role,visibility,grant_id) VALUES(?,?,?,?)
        ON CONFLICT(account) DO UPDATE SET role=excluded.role,visibility=excluded.visibility,grant_id=excluded.grant_id",
        params![id,role,visibility,grant])?;
    Ok(())
}

fn configure_projects(
    tx: &Connection,
    id: &str,
    projects: Vec<String>,
    remote: &[Value],
) -> Result<()> {
    let available = eligible_projects(tx, id)?;
    anyhow::ensure!(
        projects
            .iter()
            .all(|project| available.iter().chain(remote).any(|p| p["id"] == *project)),
        "Select an available project"
    );
    // Only removed memberships cascade to their groups.
    let selected = serde_json::to_string(&projects)?;
    tx.execute("DELETE FROM feishu_projects WHERE account=? AND project_id NOT IN (SELECT value FROM json_each(?))",
        params![id,selected])?;
    tx.execute("DELETE FROM feishu_remote_projects WHERE account=? AND project NOT IN (SELECT value FROM json_each(?))",
        params![id,selected])?;
    for project in projects {
        if let Some(p) = remote.iter().find(|p| p["id"] == project) {
            tx.execute(
                "INSERT OR IGNORE INTO feishu_remote_projects VALUES(?,?,?,?,?,?)",
                params![
                    id,
                    p["host"].as_str(),
                    project,
                    p["name"].as_str(),
                    p["space"].as_str(),
                    p["icon"].as_str()
                ],
            )?;
        } else {
            tx.execute(
                "INSERT OR IGNORE INTO feishu_projects SELECT ?1,id FROM projects WHERE id=?2",
                params![id, project],
            )?;
        }
    }
    Ok(())
}

pub(super) async fn save_route(
    State(app): State<Arc<App>>,
    Query(filter): Query<Filter>,
    Json(body): Json<Route>,
) -> ApiResult {
    let id = selected(&app, filter)?;
    let remote = if body.project_ids.as_ref().is_some_and(|ids| !ids.is_empty()) {
        peer_projects(&app, &id).await?
    } else {
        Vec::new()
    };
    let mut db = app.db.0.lock().unwrap();
    Ok(Json(configure(&mut db, &id, body, &remote)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::Db;

    #[test]
    fn joined_group_page_keeps_active_groups_and_pagination() -> Result<()> {
        let response = json!({"code":0,"data":{"has_more":true,"page_token":"more","items":[
          {"chat_id":"oc_one","name":" 项目群 ","chat_status":"normal","chat_mode":"topic","avatar":"https://example.org/a"},
          {"chat_id":"oc_two","name":"项目群","chat_status":"normal","chat_mode":"group"},
          {"chat_id":"oc_dm","chat_status":"normal","chat_mode":"p2p"},
          {"chat_id":"oc_old","chat_status":"dissolved_save"}
        ]}});
        assert_eq!(
            group_page(&response)?,
            json!({"cursor":"more","groups":[
              {"target":"oc_one","name":"项目群","avatar":"https://example.org/a"},
              {"target":"oc_two","name":"项目群","avatar":null}
            ]})
        );
        assert!(group_page(&json!({"code":99991672})).is_err());
        Ok(())
    }

    #[test]
    fn feishu_chat_names_are_scoped_to_bound_targets_and_accounts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path();
        let file = data.join("feishu-chats.json");
        let projects = vec![
            json!({"groups":["oc_a","oc_unknown"]}),
            json!({"groups":["oc_a","oc_blank"]}),
        ];
        assert_eq!(group_names(data, "default", &projects), json!({}));
        std::fs::write(&file, b"{")?;
        assert_eq!(group_names(data, "default", &projects), json!({}));
        std::fs::write(&file,json!({"oc_a":{"name":"设计","updated_at":1},"oc_old":{"name":"已解绑"},"oc_blank":{"name":" "}}).to_string())?;
        std::fs::write(
            data.join("feishu-directory.json"),
            json!({"oc_radar":{"name":"反馈群","avatar":"https://example.org/radar"},"oc_a":{"name":"旧名","avatar":"https://example.org/design"}}).to_string(),
        )?;
        let mut sources = vec![json!({"kind":"feishu","account":"default","target":"oc_radar"})];
        describe_chats(data, &mut sources);
        assert_eq!(sources[0]["name"], "反馈群");
        assert_eq!(sources[0]["avatar"], "https://example.org/radar");
        let lark = Worker::directory(data, "lark");
        std::fs::create_dir_all(&lark)?;
        std::fs::write(
            lark.join("feishu-chats.json"),
            json!({"oc_a":{"name":"Studio"}}).to_string(),
        )?;
        assert_eq!(
            group_names(data, "default", &projects),
            json!({"oc_a":"设计"})
        );
        let mut rows = vec![
            json!({"kind":"chat","account":"default","target":"oc_a"}),
            json!({"kind":"chat","platform":"feishu","account":"lark","target":"oc_a"}),
            json!({"kind":"base","account":"default","target":"oc_a"}),
            json!({"kind":"chat","platform":"slack","account":"default","target":"oc_a"}),
            json!({"kind":"chat","account":"lark","target":"oc_unknown"}),
        ];
        describe_chats(data, &mut rows);
        assert_eq!(rows[0]["name"], "设计");
        assert_eq!(rows[0]["avatar"], "https://example.org/design");
        assert!(rows[1..].iter().all(|row| row.get("avatar").is_none()));
        assert_eq!(rows[1]["name"], "Studio");
        assert!(rows[2..].iter().all(|r| r.get("name").is_none()));
        Ok(())
    }

    #[test]
    fn feishu_routes_are_atomic_and_only_removed_memberships_lose_groups() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        db.0.lock().unwrap().execute_batch(
            "INSERT INTO feishu_accounts VALUES('lark','Lark');
            UPDATE spaces SET feishu_connections=NULL;
            INSERT INTO projects(id,name,workdir,icon) VALUES('p','Mobile','/tmp','phone');
            INSERT INTO space_projects VALUES('p','personal')",
        )?;
        let save = |id: &str, body: Value| {
            configure(
                &mut db.0.lock().unwrap(),
                id,
                serde_json::from_value(body)?,
                &[],
            )
        };
        for id in ["default", "lark"] {
            let slot = Worker::directory(dir.path(), id);
            std::fs::create_dir_all(&slot)?;
            std::fs::write(slot.join("feishu-account.json"), "{}")?;
        }
        let bind = |id: &str, p: &str, chat: &str| {
            db.bind_feishu(
                dir.path(),
                &Binding {
                    project_id: p.into(),
                    account: Some(id.into()),
                    kind: "chat".into(),
                    target: chat.into(),
                },
            )
        };
        for id in ["default", "lark"] {
            for p in ["inspiration", "p"] {
                bind(id, p, "oc_a")?;
                bind(id, p, "oc_b")?;
                bind(id, p, "oc_b")?;
            }
        }
        assert_eq!(db.feishu_bindings(None)?.len(), 8);
        assert!(save(
            "default",
            json!({"role":"project","project_ids":["p","bad"]})
        )
        .is_err());
        assert_eq!(db.feishu_bindings(None)?.len(), 8);
        save("default", json!({"role":"project","project_ids":["p","p"]}))?;
        assert_eq!(db.feishu_bindings(None)?.len(), 6);
        let available = eligible_projects(&db.0.lock().unwrap(), "default")?;
        let project = available.iter().find(|p| p["id"] == "p").unwrap();
        assert_eq!(project["groups"], json!(["oc_a", "oc_b"]));
        assert_eq!(project["icon"], "phone");
        save("default", json!({"role":"personal","authorize":true}))?;
        bind("default", "p", "oc_any")?;
        save(
            "default",
            json!({"role":"personal","project_ids":["p"],"visibility":"original"}),
        )?;
        assert!(save("lark", json!({"role":"personal"})).is_err());
        assert_eq!(db.feishu_bindings(None)?.len(), 7);
        assert!(save(
            "invalid",
            json!({"role":"personal","replace_personal":true})
        )
        .is_err());
        assert!(routing(&db.0.lock().unwrap(), "default")?["grant"].is_string());
        save("lark", json!({"role":"personal","replace_personal":true}))?;
        assert_eq!(
            routing(&db.0.lock().unwrap(), "default")?,
            json!({"role":"project","project_ids":["p"],"grant":null,"visibility":"private"})
        );
        assert_eq!(routing(&db.0.lock().unwrap(), "lark")?["role"], "personal");
        assert_eq!(db.feishu_bindings(None)?.len(), 7);
        save("lark", json!({"role":"personal","project_ids":[]}))?;
        assert_eq!(db.feishu_bindings(None)?.len(), 3);
        Ok(())
    }
}
