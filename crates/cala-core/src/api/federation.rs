//! Shared one-hop reads and domain reducers. Native peer APIs never recurse into this module.
//! Authenticated desktop and paired clients share these read-only workspace views.
mod board;
pub(super) use board::{direct_snapshot, raw_snapshot, snapshot};
#[cfg(test)]
use board::{merge_snapshot, workspace_revision};

use super::*;
use crate::{agents::ModelApiUsage, queries::board::BoardView};
use axum::{body::Bytes, http::Method};
use std::collections::{BTreeMap, HashSet};
use tokio::task::JoinSet;

#[derive(Clone)]
enum Read {
    Snapshot {
        space: Option<String>,
        local_revision: Option<String>,
        git_focus: Option<String>,
        view: BoardView,
    },
    Catalog,
    Monitor {
        space: String,
        project: Option<String>,
        calendar_zone: Option<String>,
        from: i64,
        to: i64,
    },
    Activity {
        space: String,
        project: Option<String>,
        calendar_zone: Option<String>,
        boundaries: Vec<i64>,
    },
}
impl Read {
    fn route(&self) -> String {
        let (path, params) = match self {
            Self::Snapshot {
                git_focus, space, ..
            } => {
                let mut path = String::from("/v1/snapshot?active=true");
                if let Some(project) = git_focus {
                    path.push_str("&git_focus=");
                    path.push_str(&encode(project));
                    // Peer snapshots span every Space, but focus does not.
                    if let Some(space) = space {
                        path.push_str("&git_space=");
                        path.push_str(&encode(space));
                    }
                }
                return path;
            }
            Self::Catalog => return "/v1/connection-catalog".into(),
            Self::Monitor {
                space,
                project,
                calendar_zone,
                from,
                to,
            } => (
                format!("/v1/spaces/{}/monitor", encode(space)),
                vec![
                    ("from_ms", from.to_string()),
                    ("to_ms", to.to_string()),
                    ("project_id", project.clone().unwrap_or_default()),
                    ("calendar_zone", calendar_zone.clone().unwrap_or_default()),
                ],
            ),
            Self::Activity {
                space,
                project,
                calendar_zone,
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
                    ("calendar_zone", calendar_zone.clone().unwrap_or_default()),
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
    async fn local(self, app: Arc<App>) -> anyhow::Result<Value> {
        Ok(match self {
            Self::Snapshot {
                space,
                local_revision,
                view,
                ..
            } => {
                if let (Some(id), Some(key)) = (&space, local_revision) {
                    if app.board_update(id, Some(&key), None).await?.is_some() {
                        return Ok(json!({"unchanged":true,"revision":key}));
                    }
                }
                app.board_snapshot(space.as_deref(), view).await?
            }
            Self::Catalog => {
                super::channels::catalog(State(app), Query(Default::default()))
                    .await
                    .map_err(|e| anyhow::anyhow!(e.1))?
                    .0
            }
            Self::Monitor {
                space,
                project,
                calendar_zone,
                from,
                to,
            } => {
                report(app, move |db| {
                    db.monitor(
                        &space,
                        project.as_deref(),
                        from,
                        to,
                        calendar_zone.as_deref(),
                    )
                })
                .await?
            }
            Self::Activity {
                space,
                project,
                calendar_zone,
                boundaries,
            } => {
                report(app, move |db| {
                    db.token_activity(
                        &space,
                        project.as_deref(),
                        &boundaries,
                        calendar_zone.as_deref(),
                    )
                })
                .await?
            }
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
    fn result(peer: Value, result: Result<Value, String>) -> Self {
        match result {
            Ok(data) => Self {
                peer,
                data: Some(data),
                stale: false,
                error: None,
            },
            Err(error) => Self {
                peer,
                data: None,
                stale: false,
                error: Some(error),
            },
        }
    }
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
async fn collect(
    app: Arc<App>,
    read: Read,
    owner: Option<&str>,
    actor: Option<axum::Extension<mesh::Actor>>,
) -> anyhow::Result<Vec<HostRead>> {
    let local_id = app.db.host_id()?;
    let mut seen = HashSet::from([local_id.clone()]);
    let mut pending = JoinSet::new();
    // Personal clients must carry their own identity even on a direct hop.
    // Only the owner can use the peer-wide offline snapshot.
    let scoped = actor.as_ref().is_some_and(|a| !a.device.is_empty());
    let mut mesh = if actor.is_some() {
        app.peers.mesh.lock().unwrap().clone()
    } else {
        Default::default()
    };
    for peer in app.peers.all() {
        let info = peer.info();
        let id = info["host_id"].as_str().unwrap_or("");
        if owner.is_some_and(|owner| owner != id) || seen.contains(id) {
            continue;
        }
        if mesh.routes.contains_key(id) {
            continue;
        }
        if scoped {
            let mut info = info;
            info.as_object_mut().unwrap().remove("device_id");
            mesh.targets.push(info);
            continue;
        }
        seen.insert(id.to_owned());
        let app = app.clone();
        let read = read.clone();
        pending.spawn(async move {
            if let Read::Snapshot { local_revision, .. } = &read {
                let cached = app
                    .peers
                    .snapshot(&peer, local_revision.is_some(), read.route())
                    .await;
                return Some(HostRead::snapshot(cached, || peer.info()));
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
            Some(HostRead::result(info, result))
        });
    }
    if let Some(axum::Extension(actor)) = actor {
        use cala_mesh::routing::{plan, should_retry, Outcome};
        for info in mesh.targets {
            let target = info["host_id"].as_str().unwrap().to_owned();
            if owner.is_some_and(|id| id != target) || !seen.insert(target.clone()) {
                continue;
            }
            let hops = mesh
                .routes
                .remove(&target)
                .unwrap_or_else(|| vec![target.clone()]);
            let board = matches!(read, Read::Snapshot { .. });
            let routes = plan(
                &target,
                read.route().trim_start_matches("/v1/"),
                &hops,
                actor.delegated,
            );
            let app = app.clone();
            let subject = actor.subject.clone();
            pending.spawn(async move {
                let mut data = None;
                for route in routes {
                    let Some(peer) = app.peers.get(&route.host) else {
                        continue;
                    };
                    let path = if board && route.host == target {
                        route.path.replacen("/v1/snapshot", "/v1/mesh/board", 1)
                    } else {
                        route.path
                    };
                    match tokio::time::timeout(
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
                            StatusCode::FORBIDDEN
                            | StatusCode::NOT_FOUND
                            | StatusCode::UNAUTHORIZED,
                            _,
                            _,
                        )))
                        | Ok(Err(crate::peers::Failure::Unauthorized)) => return None,
                        Ok(Ok((StatusCode::OK, body, _))) => {
                            data = serde_json::from_slice::<Value>(&body)
                                .ok()
                                .filter(|v| !board || v["device"]["host_id"] == target);
                            break;
                        }
                        Ok(Ok((status, _, _)))
                            if !should_retry("GET", Outcome::Http(status.as_u16())) =>
                        {
                            break
                        }
                        _ => continue,
                    }
                }
                Some(HostRead {
                    peer: info,
                    stale: data.is_none(),
                    data,
                    error: None,
                })
            });
        }
    }
    let mut hosts = Vec::new();
    if owner.is_none_or(|id| id.is_empty() || id == local_id) {
        let mut info = crate::queries::cards::device(local_id);
        info["path"] = json!("local");
        let snapshot = matches!(read, Read::Snapshot { .. });
        let data = read.local(app).await;
        let result = if snapshot {
            // A local read failure must not replace the board with an empty view.
            Ok(data?)
        } else {
            data.map_err(|e| e.to_string())
        };
        hosts.push(HostRead::result(info, result));
    }
    while let Some(row) = pending.join_next().await {
        hosts.extend(row?)
    }
    if hosts.is_empty() {
        anyhow::bail!("Unknown execution host")
    }
    hosts.sort_by(|a, b| b.local().cmp(&a.local()).then_with(|| a.id().cmp(b.id())));
    Ok(hosts)
}
fn rows<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> {
    value[field].as_array().into_iter().flatten()
}
fn token_sum<'a>(readings: impl IntoIterator<Item = &'a Value>) -> Value {
    let mut known = None::<u64>;
    let mut turns = 0;
    let mut idle = false;
    for reading in readings {
        let count = reading["turns"].as_u64().unwrap_or(0);
        turns += count;
        if let Some(n) = reading["total_tokens"].as_u64() {
            // Idle devices cannot supply a measurement for another device's active turns.
            if count == 0 && n == 0 {
                idle = true;
            } else {
                known = Some(known.unwrap_or(0).saturating_add(n));
            }
        }
    }
    json!({"total_tokens":known.or((idle && turns == 0).then_some(0)),"turns":turns})
}
fn merge_monitor(hosts: &[HostRead]) -> Value {
    let mut result = token_sum(hosts.iter().filter_map(|h| h.data.as_ref()));
    let mut groups: BTreeMap<String, (ModelApiUsage, u64)> = BTreeMap::new();
    for host in hosts {
        if let Some(data) = &host.data {
            if let Some(native) = data["output_rate_groups"].as_object() {
                for (basis, g) in native {
                    let (usage, turns) = groups.entry(basis.clone()).or_default();
                    usage.output_tokens += g["output_tokens"].as_u64().unwrap_or(0);
                    usage.duration_ms += g["duration_ms"].as_u64().unwrap_or(0);
                    *turns += g["measured_turns"].as_u64().unwrap_or(0);
                }
            }
        }
    }
    let chosen = groups.values().max_by_key(|(_, turns)| *turns);
    result["output_tokens_per_second"] = json!(chosen.and_then(|(usage, _)| usage.rate()));
    result["output_rate_groups"] = json!(groups
        .iter()
        .map(|(basis, (usage, turns))| (
            basis,
            json!({"output_tokens":usage.output_tokens,"duration_ms":usage.duration_ms,"measured_turns":turns})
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
fn merge_activity(hosts: Vec<HostRead>, boundaries: &[i64], group_by: GroupBy) -> Value {
    let mut days = Vec::new();
    let mut groups: BTreeMap<String, (Value, Vec<Value>)> = BTreeMap::new();
    let zero = json!({"total_tokens":0,"turns":0});
    for (index, window) in boundaries.windows(2).enumerate() {
        let readings = hosts
            .iter()
            .filter_map(|h| h.data.as_ref()?.get("days")?.get(index));
        let mut day = token_sum(readings.clone());
        let mut input = 0u64;
        let mut cached = 0u64;
        let mut cost = None;
        for reading in readings.clone() {
            if reading["turns"] == 0 {
                continue;
            }
            input += reading["cache_input_tokens"].as_u64().unwrap_or(0);
            cached += reading["cached_input_tokens"].as_u64().unwrap_or(0);
            if let Some(usd) = reading["cost_usd"].as_f64() {
                cost = Some(cost.unwrap_or(0.) + usd);
            }
        }
        day["cache_input_tokens"] = json!(input);
        day["cached_input_tokens"] = json!(cached);
        day["cost_usd"] = json!(if day["turns"] == 0 && day["total_tokens"] == 0 {
            Some(0.)
        } else {
            cost
        });
        day["from_ms"] = json!(window[0]);
        day["to_ms"] = json!(window[1]);
        days.push(day);
        if matches!(group_by, GroupBy::None) {
            continue;
        }
        for reading in readings {
            let breakdown = reading["breakdown"]
                .as_array()
                .map_or(std::slice::from_ref(reading), Vec::as_slice);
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
                buckets[index] = token_sum([&buckets[index], value]);
            }
        }
    }
    let groups: Vec<_> = groups
        .into_iter()
        .map(|(id, (label, mut buckets))| {
            for (i, day) in buckets.iter_mut().enumerate() {
                day["from_ms"] = json!(boundaries[i]);
                day["to_ms"] = json!(boundaries[i + 1]);
            }
            let mut group = json!({"id":id,"label":label});
            group["days"] = Value::Array(buckets);
            group
        })
        .collect();
    let devices = hosts
        .into_iter()
        .map(|h| {
            let mut device = json!({"id":h.id(), "name":h.peer["name"], "error":h.error});
            device["report"] = h.data.unwrap_or_default();
            device
        })
        .collect();
    let mut result = json!({});
    result["days"] = Value::Array(days);
    result["groups"] = Value::Array(groups);
    result["devices"] = Value::Array(devices);
    result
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
    calendar_zone: Option<String>,
    from_ms: i64,
    to_ms: i64,
}
#[derive(Deserialize)]
pub(super) struct ActivityQuery {
    #[serde(flatten)]
    scope: Scope,
    calendar_zone: Option<String>,
    boundaries_ms: String,
    #[serde(default)]
    group_by: GroupBy,
}
pub(super) async fn monitor(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(query): Query<MonitorQuery>,
    actor: Option<axum::Extension<mesh::Actor>>,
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
            calendar_zone: query.calendar_zone,
            from: query.from_ms,
            to: query.to_ms,
        },
        owner,
        actor,
    )
    .await?;
    Ok(Json(merge_monitor(&hosts)))
}
pub(super) async fn activity(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(query): Query<ActivityQuery>,
    actor: Option<axum::Extension<mesh::Actor>>,
) -> ApiResult {
    let boundaries = super::workspace::day_boundaries(&query.boundaries_ms)?;
    let owner = query.scope.owner();
    let hosts = collect(
        app,
        Read::Activity {
            space,
            project: query.scope.project_id.clone(),
            calendar_zone: query.calendar_zone,
            boundaries: boundaries.clone(),
        },
        owner,
        actor,
    )
    .await?;
    Ok(Json(merge_activity(hosts, &boundaries, query.group_by)))
}
pub(super) async fn catalog(State(app): State<Arc<App>>) -> ApiResult {
    let hosts = collect(app, Read::Catalog, None, None).await?;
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
    fn activity_combines_cache_pairs_and_keeps_unpriced_usage_unknown() {
        let measured = |id, input, cached, cost| {
            host(
                id,
                true,
                Some(json!({"days":[{
                    "turns":1,"total_tokens":input,"cache_input_tokens":input,
                    "cached_input_tokens":cached,"cost_usd":cost
                }]})),
            )
        };
        let mut hosts = vec![measured("a", 100, 45, 0.125), measured("b", 400, 380, 0.25)];
        let result = merge_activity(hosts.to_vec(), &[0, 1], GroupBy::None);
        let day = &result["days"][0];
        assert_eq!(day["cache_input_tokens"], 500);
        assert_eq!(day["cached_input_tokens"], 425);
        assert_eq!(day["cost_usd"], 0.375);
        let legacy = host(
            "old",
            false,
            Some(json!({"days":[{"turns":1,"total_tokens":10}]})),
        );
        assert!(
            merge_activity(vec![legacy.clone()], &[0, 1], GroupBy::None)["days"][0]["cost_usd"]
                .is_null()
        );
        hosts.push(legacy);
        let result = merge_activity(hosts.to_vec(), &[0, 1], GroupBy::None);
        assert_eq!(result["days"][0]["cost_usd"], 0.375);
        assert_eq!(result["days"][0]["total_tokens"], 510);
        for key in ["complete", "cache_complete", "cost_complete"] {
            assert!(result["days"][0].get(key).is_none());
        }
    }

    #[test]
    fn idle_hosts_do_not_turn_missing_measurements_into_zero() {
        let idle = host(
            "idle",
            true,
            Some(json!({"days":[{"turns":0,"total_tokens":0,"cost_usd":0}]})),
        );
        let active = host(
            "active",
            false,
            Some(json!({"days":[{"turns":1,"total_tokens":null,"cost_usd":null}]})),
        );
        let offline = host("offline", false, None);
        let day = |hosts: &[HostRead]| {
            merge_activity(hosts.to_vec(), &[0, 1], GroupBy::None)["days"][0].clone()
        };
        assert!(day(std::slice::from_ref(&offline))["cost_usd"].is_null());
        assert_eq!(day(&[idle.clone(), offline])["total_tokens"], 0);
        let unknown = day(&[idle, active]);
        assert!(unknown["total_tokens"].is_null());
        assert!(unknown["cost_usd"].is_null());
    }

    #[test]
    fn workspace_cursor_covers_peer_identity_state_and_membership() {
        let local = host("a", true, Some(json!({"revision":"space.1"})));
        let remote = host("b", false, Some(json!({"revision":"peer.1"})));
        let revision = |peer| workspace_revision(&[local.clone(), peer]);
        let key = revision(remote.clone()).unwrap();
        assert!(key.ends_with(".space.1"));
        for (field, value) in [("path", "tunnel"), ("name", "New"), ("host_id", "other")] {
            let mut changed = remote.clone();
            changed.peer[field] = json!(value);
            assert_ne!(revision(changed).unwrap(), key);
        }
        let mut changed = remote.clone();
        changed.data = Some(json!({"revision":"peer.2"}));
        assert_ne!(revision(changed.clone()).unwrap(), key);
        changed.stale = true;
        assert!(revision(changed).is_none());
        assert!(revision(host("b", false, Some(json!({"progress_key":"busy"})))).is_none());
        assert!(revision(host("b", false, None)).is_none());
        assert!(workspace_revision(&[local]).is_none());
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
            vec![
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
                json!({"total_tokens":3,"turns":2,"output_rate_groups":{"model_api":{"output_tokens":100,"duration_ms":1000,"measured_turns":2}}}),
            ),
        );
        let b = host(
            "b",
            false,
            Some(
                json!({"total_tokens":5,"turns":3,"output_rate_groups":{"model_api":{"output_tokens":200,"duration_ms":3000,"measured_turns":3},"observed_active_turn":{"output_tokens":9999,"duration_ms":1,"measured_turns":1}}}),
            ),
        );
        let result = merge_monitor(&[a, b, host("c", false, None)]);
        assert_eq!(result["total_tokens"], 8);
        assert_eq!(result["output_tokens_per_second"], 75.0);
        assert_eq!(
            result["output_rate_groups"]["model_api"],
            json!({"output_tokens":300,"duration_ms":4000,"measured_turns":5})
        );
        let zero = host(
            "z",
            true,
            Some(json!({"output_rate_groups":{"model_api":{
                "output_tokens":12,"duration_ms":0,"measured_turns":1
            }}})),
        );
        assert_eq!(
            merge_monitor(&[zero])["output_tokens_per_second"],
            Value::Null
        );
        assert!(merge_monitor(&[host("a", true, None)])["total_tokens"].is_null());
    }
    #[test]
    fn group_totals_only_include_reporting_hosts() {
        let day = |total, agent: &str, model: &str| json!({"total_tokens":total,"turns":1,"breakdown":[{"agent":agent,"model":model,"total_tokens":total,"turns":1}]});
        let hosts = [
            host("a", true, Some(json!({"days":[day(3,"codex","shared")]}))),
            host("b", false, Some(json!({"days":[day(5,"claude","shared")]}))),
        ];
        let models = merge_activity(hosts.to_vec(), &[0, 1], GroupBy::Model);
        assert_eq!(models["groups"].as_array().unwrap().len(), 1);
        assert_eq!(models["groups"][0]["days"][0]["total_tokens"], 8);
        let agents = merge_activity(hosts.to_vec(), &[0, 1], GroupBy::Agent);
        assert_eq!(agents["groups"].as_array().unwrap().len(), 2);
        let mut offline = hosts.to_vec();
        offline.push(host("offline", false, None));
        let result = merge_activity(offline, &[0, 1], GroupBy::Model);
        assert_eq!(result["days"], models["days"]);
        assert_eq!(result["groups"], models["groups"]);
        assert_eq!(result["devices"][2]["error"], "offline");
        let legacy = merge_activity(
            vec![host(
                "old",
                true,
                Some(json!({"days":[{"total_tokens":null,"turns":1}]})),
            )],
            &[0, 1],
            GroupBy::Model,
        );
        assert!(legacy["groups"][0]["label"].is_null());
        assert!(legacy["groups"][0]["days"][0]["total_tokens"].is_null());
    }
}
