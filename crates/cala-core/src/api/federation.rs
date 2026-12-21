//! Shared one-hop reads and domain reducers. Native peer APIs never recurse into this module.
//! Authenticated desktop and paired clients share these read-only workspace views.
use super::*;
use axum::{body::Bytes, http::Method};
use std::collections::{BTreeMap, HashSet};
use tokio::task::JoinSet;

#[derive(Clone)]
enum Read {
    Snapshot(Option<String>),
    Catalog,
    Monitor {
        space: String,
        project: Option<String>,
        from: i64,
        to: i64,
    },
    Activity {
        space: String,
        project: Option<String>,
        boundaries: Vec<i64>,
    },
}
impl Read {
    fn route(&self) -> String {
        let (path, params) = match self {
            Self::Snapshot(_) => return "/v1/snapshot".into(),
            Self::Catalog => return "/v1/connection-catalog".into(),
            Self::Monitor {
                space,
                project,
                from,
                to,
            } => (
                format!("/v1/spaces/{}/monitor", encode(space)),
                vec![
                    ("from_ms", from.to_string()),
                    ("to_ms", to.to_string()),
                    ("project_id", project.clone().unwrap_or_default()),
                ],
            ),
            Self::Activity {
                space,
                project,
                boundaries,
            } => (
                format!("/v1/spaces/{}/token-activity", encode(space)),
                vec![
                    (
                        "boundaries_ms",
                        boundaries
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                    ("project_id", project.clone().unwrap_or_default()),
                ],
            ),
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in params {
            if !value.is_empty() {
                query.append_pair(key, &value);
            }
        }
        format!("{path}?{}", query.finish())
    }
    async fn local(&self, app: Arc<App>, snapshot: Value) -> anyhow::Result<Value> {
        Ok(match self {
            Self::Snapshot(_) => snapshot,
            Self::Catalog => {
                super::channels::catalog(State(app), Query(Default::default()))
                    .await
                    .map_err(|e| anyhow::anyhow!(e.1))?
                    .0
            }
            Self::Monitor {
                space,
                project,
                from,
                to,
            } => app.db.monitor(space, project.as_deref(), *from, *to)?,
            Self::Activity {
                space,
                project,
                boundaries,
            } => app
                .db
                .token_activity(space, project.as_deref(), boundaries)?,
        })
    }
}
fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}
#[derive(Clone)]
struct HostRead {
    peer: Value,
    data: Option<Value>,
    stale: bool,
    error: Option<String>,
}
impl HostRead {
    fn snapshot(cached: Option<Value>, current: impl FnOnce() -> Value) -> Self {
        // Refresh may have changed the peer state. Move the matching board with it.
        let (peer, data, stale) = match cached {
            Some(mut value) => (
                value["peer"].take(),
                value
                    .get_mut("snapshot")
                    .map(Value::take)
                    .filter(|v| !v.is_null()),
                value["stale"] == true,
            ),
            None => (current(), None, true),
        };
        Self {
            peer,
            data,
            stale,
            error: stale.then(|| "Snapshot unavailable or stale".into()),
        }
    }
    fn id(&self) -> &str {
        self.peer["host_id"].as_str().unwrap_or("")
    }
    fn local(&self) -> bool {
        self.peer["path"] == "local"
    }
    fn complete(&self) -> bool {
        self.data.is_some() && !self.stale
    }
    fn status(&self) -> Value {
        json!({"host_id":self.id(),"name":self.peer["name"],"state":if self.complete(){"online"}else{"unavailable"},"stale":self.stale,"error":self.error,"available":self.complete()})
    }
}
async fn collect(app: Arc<App>, read: Read, owner: Option<&str>) -> anyhow::Result<Vec<HostRead>> {
    let (local, mut info) = if let Read::Snapshot(space) = &read {
        let board = app.board_snapshot(space.as_deref())?;
        let device = board["device"].clone();
        (board, device)
    } else {
        (
            Value::Null,
            crate::queries::cards::device(app.db.host_id()?),
        )
    };
    info["path"] = json!("local");
    let local_id = info["host_id"].as_str().unwrap_or("").to_owned();
    let mut seen = HashSet::from([local_id.clone()]);
    let mut pending = JoinSet::new();
    if owner.is_none_or(|id| id.is_empty() || id == local_id) {
        let app = app.clone();
        let read = read.clone();
        pending.spawn(async move {
            match read.local(app, local).await {
                Ok(data) => HostRead {
                    peer: info,
                    data: Some(data),
                    stale: false,
                    error: None,
                },
                Err(e) => HostRead {
                    peer: info,
                    data: None,
                    stale: false,
                    error: Some(e.to_string()),
                },
            }
        });
    }
    for peer in app.peers.all() {
        let info = peer.info();
        let id = info["host_id"].as_str().unwrap_or("");
        if !seen.insert(id.to_owned()) || owner.is_some_and(|owner| owner != id) {
            continue;
        }
        let app = app.clone();
        let read = read.clone();
        pending.spawn(async move {
            if matches!(read, Read::Snapshot(_)) {
                let fresh = if let Ok(guard) = peer.refresh.clone().try_lock_owned() {
                    let app = app.clone();
                    let peer = peer.clone();
                    tokio::time::timeout(
                        std::time::Duration::from_millis(750),
                        tokio::spawn(async move {
                            let _guard = guard;
                            app.peers.snapshot(&peer).await
                        }),
                    )
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .and_then(|r| r.ok())
                } else {
                    None
                };
                let cached = fresh.or_else(|| app.peers.cached_snapshot(&peer, true).ok());
                return HostRead::snapshot(cached, || peer.info());
            }
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(8),
                app.peers
                    .forward(&peer, Method::GET, &read.route(), Bytes::new(), None),
            )
            .await;
            let result = match result {
                Ok(Ok((status, bytes, _))) if status.is_success() => {
                    serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string())
                }
                Ok(Ok((status, _, _))) => Err(format!("HTTP {status}")),
                _ => Err("Device unavailable".into()),
            };
            match result {
                Ok(data) => HostRead {
                    peer: info,
                    data: Some(data),
                    stale: false,
                    error: None,
                },
                Err(error) => HostRead {
                    peer: info,
                    data: None,
                    stale: false,
                    error: Some(error),
                },
            }
        });
    }
    let mut hosts = Vec::new();
    while let Some(host) = pending.join_next().await {
        hosts.push(host?)
    }
    if hosts.is_empty() {
        anyhow::bail!("Unknown execution host")
    }
    hosts.sort_by(|a, b| b.local().cmp(&a.local()).then_with(|| a.id().cmp(b.id())));
    Ok(hosts)
}
fn key(host: &str, id: &Value) -> Value {
    if host.is_empty() {
        id.clone()
    } else {
        json!(json!([host, id]).to_string())
    }
}
fn rows<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> {
    value[field].as_array().into_iter().flatten()
}
fn merge_snapshot(hosts: &[HostRead], space: &str) -> Value {
    let mut result = json!({"projects":[],"topics":[],"tasks":[],"requests":[],"unavailable":[],"devices":hosts.iter().map(HostRead::status).collect::<Vec<_>>(),"snapshot_at":0});
    for host in hosts {
        if !host.complete() {
            result["unavailable"]
                .as_array_mut()
                .unwrap()
                .push(host.status());
        }
        let Some(data) = &host.data else { continue };
        let owner = if host.local() { "" } else { host.id() };
        let mut projects = HashSet::new();
        let mut topics = HashSet::new();
        let mut tasks = HashSet::new();
        for p in rows(data, "projects").filter(|p| p["space_id"] == space) {
            projects.insert(p["id"].to_string());
            let mut p = p.clone();
            p["id"] = key(owner, &p["id"]);
            p["hostId"] = json!(owner);
            p["deviceName"] = host.peer["name"].clone();
            result["projects"].as_array_mut().unwrap().push(p);
        }
        for t in rows(data, "topics").filter(|t| projects.contains(&t["project_id"].to_string())) {
            topics.insert(t["id"].to_string());
            let mut t = t.clone();
            t["id"] = key(owner, &t["id"]);
            t["project_id"] = key(owner, &t["project_id"]);
            t["hostId"] = json!(owner);
            t["snapshot_at"] = data["snapshot_at"].clone();
            let mut device = host.peer.clone();
            device["kind"] = data["device"]["kind"].clone();
            device["stale"] = json!(host.stale);
            t["device"] = device;
            result["topics"].as_array_mut().unwrap().push(t);
        }
        for t in rows(data, "tasks").filter(|t| topics.contains(&t["topic_id"].to_string())) {
            tasks.insert(t["id"].to_string());
            let mut t = t.clone();
            t["id"] = key(owner, &t["id"]);
            t["topic_id"] = key(owner, &t["topic_id"]);
            result["tasks"].as_array_mut().unwrap().push(t);
        }
        for r in rows(data, "requests").filter(|r| tasks.contains(&r["task_id"].to_string())) {
            let mut r = r.clone();
            r["task_id"] = key(owner, &r["task_id"]);
            result["requests"].as_array_mut().unwrap().push(r);
        }
        if host.local() {
            result["snapshot_at"] = data["snapshot_at"].clone();
        }
    }
    result
}
fn token_sum<'a>(readings: impl IntoIterator<Item = Option<&'a Value>>) -> Value {
    let mut known = None::<u64>;
    let mut complete = true;
    let mut turns = 0;
    let mut count = 0;
    for value in readings {
        count += 1;
        match value {
            Some(v) => {
                if let Some(n) = v["total_tokens"].as_u64() {
                    known = Some(known.unwrap_or(0).saturating_add(n));
                }
                complete &= v["complete"] == true;
                turns += v["turns"].as_u64().unwrap_or(0);
            }
            None => complete = false,
        }
    }
    json!({"total_tokens":known,"complete":complete&&count>0,"turns":turns})
}
fn merge_monitor(hosts: &[HostRead]) -> Value {
    let mut result = token_sum(hosts.iter().map(|h| h.data.as_ref()));
    let mut groups: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for host in hosts {
        if let Some(data) = &host.data {
            if let Some(native) = data["output_rate_groups"].as_object() {
                for (basis, g) in native {
                    let sum = groups.entry(basis.clone()).or_default();
                    sum.0 += g["output_tokens"].as_u64().unwrap_or(0);
                    sum.1 += g["duration_ms"].as_u64().unwrap_or(0);
                    sum.2 += g["measured_turns"].as_u64().unwrap_or(0);
                }
            }
        }
    }
    let chosen = groups.iter().max_by_key(|(_, g)| g.2);
    result["output_tokens_per_second"] =
        json!(chosen.and_then(|(_, g)| (g.1 > 0).then(|| g.0 as f64 * 1000.0 / g.1 as f64)));
    result["output_rate_groups"] = json!(groups
        .iter()
        .map(|(basis, g)| (
            basis,
            json!({"output_tokens":g.0,"duration_ms":g.1,"measured_turns":g.2})
        ))
        .collect::<BTreeMap<_, _>>());
    result["devices"] = json!(hosts.iter().map(HostRead::status).collect::<Vec<_>>());
    result
}
#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum GroupBy {
    #[default]
    None,
    Agent,
    Model,
}
fn merge_activity(hosts: &[HostRead], boundaries: &[i64], group_by: GroupBy) -> Value {
    let mut days = Vec::new();
    let mut groups: BTreeMap<String, (Value, Vec<Value>)> = BTreeMap::new();
    let zero = json!({"total_tokens":0,"complete":true,"turns":0});
    for (index, window) in boundaries.windows(2).enumerate() {
        let mut day = token_sum(
            hosts
                .iter()
                .map(|h| h.data.as_ref().and_then(|r| r["days"].get(index))),
        );
        day["from_ms"] = json!(window[0]);
        day["to_ms"] = json!(window[1]);
        days.push(day);
        if matches!(group_by, GroupBy::None) {
            continue;
        }
        for host in hosts {
            let Some(reading) = host.data.as_ref().and_then(|r| r["days"].get(index)) else {
                continue;
            };
            let breakdown = reading["breakdown"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![reading.clone()]);
            for value in breakdown {
                let label = value[if matches!(group_by, GroupBy::Agent) {
                    "agent"
                } else {
                    "model"
                }]
                .clone();
                let id = label.to_string();
                let (_, buckets) = groups
                    .entry(id)
                    .or_insert_with(|| (label, vec![zero.clone(); boundaries.len() - 1]));
                let previous = if buckets[index]["turns"] == 0 {
                    None
                } else {
                    Some(&buckets[index])
                };
                buckets[index] = token_sum(previous.into_iter().map(Some).chain([Some(&value)]));
            }
        }
    }
    let partial = hosts.iter().any(|h| !h.complete());
    let groups: Vec<_> = groups
        .into_iter()
        .map(|(id, (label, mut buckets))| {
            for (i, day) in buckets.iter_mut().enumerate() {
                day["from_ms"] = json!(boundaries[i]);
                day["to_ms"] = json!(boundaries[i + 1]);
                if partial {
                    day["complete"] = json!(false)
                }
            }
            json!({"id":id,"label":label,"days":buckets})
        })
        .collect();
    json!({"days":days,"groups":groups,"devices":hosts.iter().map(|h|json!({"id":h.id(),"name":h.peer["name"],"report":h.data,"error":h.error})).collect::<Vec<_>>()})
}
#[derive(Default, Deserialize)]
pub(super) struct Scope {
    project_id: Option<String>,
    host_id: Option<String>,
}
impl Scope {
    fn owner(&self) -> Option<&str> {
        self.host_id
            .as_deref()
            .or_else(|| self.project_id.as_ref().map(|_| ""))
    }
}
#[derive(Deserialize)]
pub(super) struct MonitorQuery {
    #[serde(flatten)]
    scope: Scope,
    from_ms: i64,
    to_ms: i64,
}
#[derive(Deserialize)]
pub(super) struct ActivityQuery {
    #[serde(flatten)]
    scope: Scope,
    boundaries_ms: String,
    #[serde(default)]
    group_by: GroupBy,
}
// Keep the original workspace keys when an introduced phone bypasses its entry.
pub(super) async fn direct_snapshot(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
) -> ApiResult {
    let board = app.board_snapshot(Some(&space))?;
    let mut peer = board["device"].clone();
    peer["path"] = json!("direct");
    let at = board["snapshot_at"].clone();
    let mut result = merge_snapshot(
        &[HostRead {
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

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    guest: Option<axum::Extension<mesh::Guest>>,
    actor: Option<axum::Extension<mesh::Actor>>,
) -> ApiResult {
    let local = app.db.host_id().map_err(pairing::db_error)?;
    // A personal client's remote reads must carry its own subject, including
    // after the target revoked just this phone. The admin cache has wider scope.
    let scoped = actor.as_ref().is_some_and(|a| !a.device.is_empty());
    let owner = (guest.is_some() || scoped).then_some(local.as_str());
    let mut hosts = collect(app.clone(), Read::Snapshot(Some(space.clone())), owner).await?;
    if let Some(axum::Extension(actor)) = actor {
        let mut via = app.peers.via.lock().unwrap().clone();
        if scoped {
            for peer in app.peers.all() {
                let mut info = peer.info();
                info.as_object_mut().unwrap().remove("device_id");
                via.insert(info["host_id"].as_str().unwrap().to_owned(), info);
            }
        }
        let mut reads = JoinSet::new();
        for (target, info) in via {
            if hosts.iter().any(|h| h.id() == target) {
                continue;
            }
            let relay = info["via"].as_str();
            let Some(peer) = app.peers.get(relay.unwrap_or(&target)) else {
                continue;
            };
            let path = if relay.is_some() {
                format!("/v1/workspace/v2/hosts/{target}/snapshot")
            } else {
                "/v1/mesh/board".into()
            };
            let app = app.clone();
            let subject = actor.subject.clone();
            reads.spawn(async move {
                let data = match tokio::time::timeout(
                    std::time::Duration::from_millis(750),
                    app.peers.forward_as(
                        &peer,
                        Method::GET,
                        &path,
                        Bytes::new(),
                        None,
                        Some(&subject),
                    ),
                )
                .await
                {
                    Ok(Ok((
                        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::UNAUTHORIZED,
                        _,
                        _,
                    ))) => return None,
                    Ok(Ok((StatusCode::OK, body, _))) => serde_json::from_slice::<Value>(&body)
                        .ok()
                        .filter(|v| v["device"]["host_id"] == target),
                    _ => None,
                };
                Some(HostRead {
                    peer: info,
                    stale: data.is_none(),
                    data,
                    error: None,
                })
            });
        }
        while let Some(row) = reads.join_next().await {
            hosts.extend(row.map_err(anyhow::Error::from)?)
        }
        hosts.sort_by(|a, b| b.local().cmp(&a.local()).then_with(|| a.id().cmp(b.id())));
    }
    Ok(Json(merge_snapshot(&hosts, &space)))
}
pub(super) async fn raw_snapshot(State(app): State<Arc<App>>) -> ApiResult {
    let hosts = collect(app, Read::Snapshot(None), None).await?;
    Ok(Json(
        json!({"hosts":hosts.iter().map(|h|json!({"peer":h.peer,"snapshot":h.data,"stale":h.stale})).collect::<Vec<_>>()}),
    ))
}
pub(super) async fn monitor(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(query): Query<MonitorQuery>,
) -> ApiResult {
    if query.from_ms >= query.to_ms {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "from_ms must precede to_ms".into(),
        ));
    }
    let owner = query.scope.owner();
    let hosts = collect(
        app,
        Read::Monitor {
            space,
            project: query.scope.project_id.clone(),
            from: query.from_ms,
            to: query.to_ms,
        },
        owner,
    )
    .await?;
    Ok(Json(merge_monitor(&hosts)))
}
pub(super) async fn activity(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(query): Query<ActivityQuery>,
) -> ApiResult {
    let boundaries = super::workspace::day_boundaries(&query.boundaries_ms)?;
    let owner = query.scope.owner();
    let hosts = collect(
        app,
        Read::Activity {
            space,
            project: query.scope.project_id.clone(),
            boundaries: boundaries.clone(),
        },
        owner,
    )
    .await?;
    Ok(Json(merge_activity(&hosts, &boundaries, query.group_by)))
}
pub(super) async fn catalog(State(app): State<Arc<App>>) -> ApiResult {
    let hosts = collect(app, Read::Catalog, None).await?;
    let mut result = json!({"feishu":[],"slack":[],"devices":hosts.iter().map(HostRead::status).collect::<Vec<_>>()});
    for host in &hosts {
        if let Some(data) = &host.data {
            for service in ["feishu", "slack"] {
                for row in rows(data, service) {
                    let mut row = row.clone();
                    let owner = if host.local() { "" } else { host.id() };
                    row["key"] = if owner.is_empty() {
                        row["id"].clone()
                    } else {
                        json!(format!("{owner}/{}", row["id"].as_str().unwrap_or("")))
                    };
                    row["hostId"] = json!(owner);
                    row["deviceName"] = host.peer["name"].clone();
                    result[service].as_array_mut().unwrap().push(row);
                }
            }
        }
    }
    Ok(Json(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn host(id: &str, local: bool, data: Option<Value>) -> HostRead {
        HostRead {
            peer: json!({"host_id":id,"name":id,"path":if local{"local"}else{"lan"}}),
            error: data.is_none().then(|| "offline".into()),
            stale: false,
            data,
        }
    }
    #[test]
    fn refreshed_peer_and_board_always_travel_together() {
        for state in ["online", "offline", "connecting"] {
            for stale in [false, true] {
                for data in [Value::Null, json!({"topics":[]})] {
                    let peer = json!({"host_id":"b","state":state});
                    let cached = json!({"peer":peer,"snapshot":data,"stale":stale});
                    let read = HostRead::snapshot(Some(cached), || panic!("discarded refresh"));
                    assert_eq!(read.peer, peer);
                    assert_eq!(read.complete(), !stale && !data.is_null());
                    assert_eq!(read.data, (!data.is_null()).then_some(data));
                    assert_eq!(read.error.is_some(), stale);
                }
            }
        }
        let missing = HostRead::snapshot(None, || json!({"state":"offline"}));
        assert_eq!(missing.peer["state"], "offline");
        assert!(missing.stale && missing.data.is_none());
    }

    #[test]
    fn snapshots_qualify_ids_filter_scope_and_preserve_stale_status() {
        let data = json!({"projects":[{"id":"p","space_id":"s"},{"id":"hidden","space_id":"other"}],"topics":[{"id":"t","project_id":"p"}],"tasks":[{"id":"task","topic_id":"t"}],"requests":[{"id":"r","task_id":"task"}],"snapshot_at":123});
        let mut remote = host("b", false, Some(data.clone()));
        remote.stale = true;
        let result = merge_snapshot(
            &[
                host("a", true, Some(data)),
                remote,
                host("missing", false, None),
            ],
            "s",
        );
        assert_eq!(result["projects"].as_array().unwrap().len(), 2);
        assert_eq!(result["tasks"][0]["id"], "task");
        assert_eq!(result["tasks"][1]["id"], "[\"b\",\"task\"]");
        assert_eq!(result["requests"][1]["task_id"], result["tasks"][1]["id"]);
        assert_eq!(result["topics"][1]["device"]["stale"], true);
        assert_eq!(result["unavailable"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn native_rate_bases_are_weighted_separately() {
        let a = host(
            "a",
            true,
            Some(
                json!({"total_tokens":3,"turns":2,"complete":true,"output_rate_groups":{"model_api":{"output_tokens":100,"duration_ms":1000,"measured_turns":2}}}),
            ),
        );
        let b = host(
            "b",
            false,
            Some(
                json!({"total_tokens":5,"turns":3,"complete":true,"output_rate_groups":{"model_api":{"output_tokens":200,"duration_ms":3000,"measured_turns":3},"observed_active_turn":{"output_tokens":9999,"duration_ms":1,"measured_turns":1}}}),
            ),
        );
        let result = merge_monitor(&[a, b, host("c", false, None)]);
        assert_eq!(result["total_tokens"], 8);
        assert_eq!(result["complete"], false);
        assert_eq!(result["output_tokens_per_second"], 75.0);
        assert!(merge_monitor(&[host("a", true, None)])["total_tokens"].is_null());
    }
    #[test]
    fn group_totals_add_across_hosts_and_missing_hosts_are_partial() {
        let day = |total, agent: &str, model: &str| json!({"total_tokens":total,"complete":true,"turns":1,"breakdown":[{"agent":agent,"model":model,"total_tokens":total,"complete":true,"turns":1}]});
        let hosts = [
            host("a", true, Some(json!({"days":[day(3,"codex","shared")]}))),
            host("b", false, Some(json!({"days":[day(5,"claude","shared")]}))),
        ];
        let models = merge_activity(&hosts, &[0, 1], GroupBy::Model);
        assert_eq!(models["groups"].as_array().unwrap().len(), 1);
        assert_eq!(models["groups"][0]["days"][0]["total_tokens"], 8);
        let agents = merge_activity(&hosts, &[0, 1], GroupBy::Agent);
        assert_eq!(agents["groups"].as_array().unwrap().len(), 2);
        let mut offline = hosts.to_vec();
        offline.push(host("offline", false, None));
        let partial = merge_activity(&offline, &[0, 1], GroupBy::Model);
        assert_eq!(partial["days"][0]["total_tokens"], 8);
        assert_eq!(partial["groups"][0]["days"][0]["complete"], false);
        let legacy = merge_activity(
            &[host(
                "old",
                true,
                Some(json!({"days":[{"total_tokens":null,"complete":false,"turns":1}]})),
            )],
            &[0, 1],
            GroupBy::Model,
        );
        assert!(legacy["groups"][0]["label"].is_null());
        assert!(legacy["groups"][0]["days"][0]["total_tokens"].is_null());
    }
}
