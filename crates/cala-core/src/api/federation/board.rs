//! Active boards, conditional refresh and host-qualified IDs.
use super::*;

// Keep the original workspace keys when an introduced phone bypasses its entry.
pub(in crate::api) async fn direct_snapshot(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(refresh): Query<Refresh>,
) -> ApiResult {
    if let Some(project) = refresh.git_focus.as_deref() {
        app.git_focus(Some(&space), project);
    }
    let board = app.board_snapshot(Some(&space), BoardView::Active).await?;
    let mut peer = board["device"].clone();
    peer["path"] = json!("direct");
    peer["name"] = json!(pair_code::device_name());
    let at = board["snapshot_at"].clone();
    let mut result = merge_snapshot(
        vec![HostRead {
            peer,
            data: Some(board),
            stale: false,
            error: None,
        }],
        &space,
    );
    result["snapshot_at"] = at;
    Ok(Json(result))
}

#[derive(Default, Deserialize)]
pub(in crate::api) struct Refresh {
    #[serde(default)]
    cards: bool,
    #[serde(default)]
    initial: bool,
    #[serde(default)]
    local: bool,
    revision: Option<String>,
    progress_key: Option<String>,
    git_focus: Option<String>,
}
pub(in crate::api) async fn snapshot(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(refresh): Query<Refresh>,
    guest: Option<axum::Extension<mesh::Guest>>,
    actor: Option<axum::Extension<mesh::Actor>>,
) -> Result<(Option<axum::Extension<compression::FullBoard>>, Json<Value>), ApiError> {
    if let Some(project) = refresh.git_focus.as_deref() {
        app.git_focus(Some(&space), project);
    }
    if (refresh.revision.is_some() || refresh.progress_key.is_some())
        && app.peers.all().is_empty()
        && app.peers.mesh.lock().unwrap().routes.is_empty()
    {
        let update = app
            .board_update(
                &space,
                refresh.revision.as_deref(),
                refresh.progress_key.as_deref(),
            )
            .await?;
        if let Some(data) = update {
            return Ok((None, Json(data)));
        }
    }
    // A phone with several independent pairings reads each executor once.
    let local = (guest.is_some() || refresh.local)
        .then(|| app.db.host_id())
        .transpose()
        .map_err(pairing::db_error)?;
    let owner = local.as_deref();
    // Only direct, owner-authorized reads have a matching offline copy.
    // Scoped reads and relayed devices must re-check their own permissions.
    let direct = owner.is_none()
        && actor.as_ref().is_none_or(|a| a.device.is_empty())
        && app.peers.mesh.lock().unwrap().routes.is_empty();
    let previous = refresh.revision.as_deref().filter(|_| direct);
    let local_revision = previous
        .and_then(|key| key.strip_prefix("peers."))
        .and_then(|key| key.split_once('.'))
        .map(|(_, local)| local.to_owned());
    let deferred = local_revision.is_some();
    // A local startup can display the complete set of actionable rows before
    // calculating usage and elapsed time. Federated snapshots retain their
    // normal host/permission and offline semantics.
    let initial = refresh.cards
        && refresh.initial
        && refresh.revision.is_none()
        && refresh.progress_key.is_none()
        && app.peers.all().is_empty()
        && app.peers.mesh.lock().unwrap().routes.is_empty();
    let view = if initial {
        BoardView::Initial
    } else if refresh.cards {
        BoardView::Cards
    } else {
        BoardView::Active
    };
    let read = Read::Snapshot {
        view,
        space: Some(space.clone()),
        local_revision,
        git_focus: refresh.git_focus,
    };
    let mut hosts = collect(app.clone(), read, owner, actor).await?;
    if deferred {
        if workspace_revision(&hosts).as_deref() == previous {
            return Ok((None, Json(json!({"unchanged":true}))));
        }
        // Another client may have advanced the shared peer cache since
        // this client last polled. Expand only the deferred hosts.
        for host in &mut hosts {
            if !host.data.as_ref().is_some_and(|v| v["unchanged"] == true) {
                continue;
            }
            if host.local() {
                host.data = Some(app.board_snapshot(Some(&space), view).await?);
            } else {
                let cached = match app.peers.get(host.id()) {
                    Some(peer) => app.peers.cached_snapshot(peer, false).await,
                    None => None,
                };
                *host = HostRead::snapshot(cached, || host.peer.clone());
            }
        }
    }
    let revision = direct.then(|| workspace_revision(&hosts)).flatten();
    if refresh.cards {
        // Peers cache full prompts for offline use. Narrow only the outgoing copy.
        for host in hosts.iter_mut().filter(|h| !h.local() && !h.stale) {
            if let Some(data) = host.data.as_mut() {
                card_prompts(data);
            }
        }
    }
    let mut result = merge_snapshot(hosts, &space);
    if initial {
        result["initial"] = Value::Bool(true);
    }
    if let Some(key) = revision {
        result["revision"] = Value::String(key);
    }
    Ok((
        refresh
            .cards
            .then_some(axum::Extension(compression::FullBoard)),
        Json(result),
    ))
}
pub(in crate::api) async fn raw_snapshot(State(app): State<Arc<App>>) -> ApiResult {
    let hosts = collect(
        app,
        Read::Snapshot {
            space: None,
            local_revision: None,
            git_focus: None,
            view: BoardView::Active,
        },
        None,
        None,
    )
    .await?;
    Ok(Json(json!({"hosts":hosts.into_iter().map(|h|{
            let mut row = json!({"peer":h.peer,"stale":h.stale});
            row["snapshot"] = h.data.unwrap_or_default();
            row
        }).collect::<Vec<_>>()})))
}
fn key(host: &str, id: &Value) -> Value {
    if host.is_empty() {
        id.clone()
    } else {
        json!(json!([host, id]).to_string())
    }
}
fn take_rows(data: &mut Value, field: &str) -> Vec<Value> {
    match data[field].take() {
        Value::Array(rows) => rows,
        _ => Vec::new(),
    }
}

// A fixed-length digest of the ordered peer identities, connection states
// and their own idle revisions keeps the cursor small even on large fleets.
// A missing, stale, active or legacy host always forces a complete response.
pub(super) fn workspace_revision(hosts: &[HostRead]) -> Option<String> {
    use sha2::{Digest, Sha256};
    let (local, others) = hosts.split_first()?;
    if !local.local() || others.is_empty() || !hosts.iter().all(HostRead::complete) {
        return None;
    }
    let local_key = local.data.as_ref()?["revision"].as_str()?;
    let mut digest = Sha256::new();
    for host in others {
        let key = host.data.as_ref()?["revision"].as_str()?;
        digest.update(serde_json::to_vec(&(&host.peer, key)).ok()?);
    }
    Some(format!("peers.{:x}.{local_key}", digest.finalize()))
}

pub(super) fn merge_snapshot(hosts: Vec<HostRead>, space: &str) -> Value {
    let mut result = json!({"projects":[],"topics":[],"tasks":[],"requests":[],
        "unavailable":hosts.iter().filter(|h| !h.complete()).map(HostRead::status).collect::<Vec<_>>(),
        "devices":hosts.iter().map(HostRead::status).collect::<Vec<_>>(),"snapshot_at":0});
    let single = hosts.len() == 1;
    for mut host in hosts {
        let Some(mut data) = host.data.take() else {
            continue;
        };
        let local = host.local();
        let owner = if local { "" } else { host.id() };
        let mut device = host.peer.clone();
        device["kind"] = data["device"]["kind"].take();
        device["stale"] = json!(host.stale);
        let mut projects = HashSet::new();
        let mut topics = HashSet::new();
        let mut tasks = HashSet::new();
        for mut p in take_rows(&mut data, "projects") {
            if p["space_id"] != space {
                continue;
            }
            if !local {
                projects.insert(p["id"].as_str().unwrap_or_default().to_owned());
                p["id"] = key(owner, &p["id"]);
            }
            p["hostId"] = json!(owner);
            p["deviceName"] = host.peer["name"].clone();
            result["projects"].as_array_mut().unwrap().push(p);
        }
        for mut t in take_rows(&mut data, "topics") {
            // Older peers and their offline snapshots can contain archived rows.
            if !local {
                if t["status"] == "archived"
                    || !projects.contains(t["project_id"].as_str().unwrap_or_default())
                {
                    continue;
                }
                topics.insert(t["id"].as_str().unwrap_or_default().to_owned());
                t["id"] = key(owner, &t["id"]);
                t["project_id"] = key(owner, &t["project_id"]);
            }
            t["hostId"] = json!(owner);
            t["snapshot_at"] = data["snapshot_at"].clone();
            t["device"] = device.clone();
            result["topics"].as_array_mut().unwrap().push(t);
        }
        if local {
            if single {
                for field in ["revision", "progress_key"] {
                    if data[field].is_string() {
                        result[field] = data[field].take();
                    }
                }
            }
            result["snapshot_at"] = data["snapshot_at"].take();
            result["tasks"] = data["tasks"].take();
            result["requests"] = data["requests"].take();
            continue;
        }
        for mut t in take_rows(&mut data, "tasks") {
            if !topics.contains(t["topic_id"].as_str().unwrap_or_default()) {
                continue;
            }
            tasks.insert(t["id"].as_str().unwrap_or_default().to_owned());
            t["id"] = key(owner, &t["id"]);
            t["topic_id"] = key(owner, &t["topic_id"]);
            result["tasks"].as_array_mut().unwrap().push(t);
        }
        for mut r in take_rows(&mut data, "requests") {
            if !tasks.contains(r["task_id"].as_str().unwrap_or_default()) {
                continue;
            }
            r["task_id"] = key(owner, &r["task_id"]);
            result["requests"].as_array_mut().unwrap().push(r);
        }
    }
    result
}

fn card_prompts(data: &mut Value) {
    let mut tasks = take_rows(data, "tasks");
    if let Some(topics) = data["topics"].as_array_mut() {
        tasks
            .iter_mut()
            .for_each(BoardView::Cards.project_prompts(topics));
    }
    data["tasks"] = Value::Array(tasks);
}

#[test]
fn card_text_preserves_drafts_and_distinct_race_prompts() {
    let text = format!("  {}\n{}", "🦀".repeat(70), "context".repeat(100));
    let mut data = json!({
        "tasks":[
            {"id":"one","prompt":text,"status":"completed"},
            {"id":"two","prompt":text,"status":"queued"},
            {"id":"three","prompt":text,"status":"running"},
            {"id":"four","prompt":"small","status":"completed"}
        ],
        "topics":[
            {"entry_task_id":"one","prompt":text},
            {"entry_task_id":"two","prompt":text},
            {"entry_task_id":"three","prompt":"不同的竞赛提示词"},
            {"prompt":text}
        ]
    });
    card_prompts(&mut data);
    let tasks = &data["tasks"];
    assert_eq!(tasks[0]["prompt_heading"], "🦀".repeat(64));
    assert!(tasks[0].get("prompt").is_none());
    assert_eq!(tasks[1]["prompt"], text);
    assert_eq!(tasks[3]["prompt"], "small");
    let topics = &data["topics"];
    assert_eq!(topics[0]["prompt_from_entry"], true);
    assert!(topics[0].get("prompt").is_none());
    assert_eq!(topics[1]["prompt"], text);
    assert_eq!(topics[2]["prompt"], "不同的竞赛提示词");
    assert_eq!(topics[3]["prompt"], text);
}
