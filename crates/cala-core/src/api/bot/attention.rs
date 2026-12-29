//! Compact projection of the same pending requests the workspace displays.
use super::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

fn rows<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(in crate::api) fn public_question(form: &Value) -> bool {
    let questions = rows(form, "questions");
    form["kind"] == "question"
        && !questions.is_empty()
        && questions.iter().all(|q| q["secret"] == false)
}

#[derive(Deserialize)]
pub(super) struct Filter {
    space: String,
    project: Option<String>,
}

pub(super) async fn list(
    state: State<Arc<App>>,
    Query(f): Query<Filter>,
    actor: Option<axum::Extension<crate::api::mesh::Actor>>,
) -> ApiResult {
    let (_, Json(board)) = super::super::federation::snapshot(
        state,
        axum::extract::Path(f.space),
        Query(Default::default()),
        None,
        actor,
    )
    .await?;
    Ok(Json(project(&board, f.project.as_deref())))
}

fn project(board: &Value, filter: Option<&str>) -> Value {
    let projects: HashMap<_, _> = rows(board, "projects")
        .iter()
        .filter(|p| filter.is_none_or(|id| p["id"] == id))
        .map(|p| (&p["id"], p))
        .collect();
    let topics: HashMap<_, _> = rows(board, "topics")
        .iter()
        .filter(|o| o["status"] != "archived" && projects.contains_key(&o["project_id"]))
        .map(|o| (&o["id"], o))
        .collect();
    let mut requests: HashMap<&Value, Vec<&Value>> = HashMap::new();
    let mut seen = HashSet::new();
    for r in rows(board, "requests") {
        if r["status"] == "pending" && seen.insert((&r["task_id"], &r["id"])) {
            requests.entry(&r["task_id"]).or_default().push(r);
        }
    }
    let mut items = vec![];
    let mut live = HashSet::new();
    for t in rows(board, "tasks") {
        let Some(&topic) = topics.get(&t["topic_id"]) else {
            continue;
        };
        if t["race_state"] == "inactive" {
            continue;
        }
        let p = projects[&topic["project_id"]];
        let local = p["hostId"] == "" && topic["device"]["stale"] != true;
        let base = json!({"project":p["id"],"project_name":p["name"],"host":p["hostId"],
            "topic":topic["id"],"topic_title":topic["title"],"task":t["id"],"title":t["title"],"status":t["status"]});
        if matches!(
            t["status"].as_str(),
            Some("running" | "queued" | "waiting_for_approval" | "needs_input")
        ) {
            live.insert(&t["topic_id"]);
        }
        if let Some(pending) = requests.get(&t["id"]) {
            for r in pending {
                let form = &r["interaction"];
                let mut item = base.clone();
                item["request"] = r["id"].clone();
                let public = public_question(form);
                let kind = if public {
                    "question"
                } else if form["kind"] == "approval" {
                    "approval"
                } else {
                    "private"
                };
                item["kind"] = kind.into();
                item["action"] = if public && local {
                    "review_answer"
                } else {
                    "user"
                }
                .into();
                if public {
                    item["interaction"] = form.clone()
                }
                items.push(item);
            }
        } else if matches!(t["attention"]["kind"].as_str(), Some("reply" | "unknown"))
            && t["attention"]["dismissed"] != true
        {
            let mut item = base;
            item["kind"] = t["attention"]["kind"].clone();
            item["action"] = "user".into();
            item["turn"] = t["attention"]["turn"].clone();
            item["reason"] = t["attention"]["title"].clone();
            items.push(item);
        } else if matches!(
            t["status"].as_str(),
            Some("failed" | "interrupted" | "waiting_for_approval" | "needs_input")
        ) && t["attention"]["dismissed"] != true
        {
            let mut item = base;
            item["kind"] = t["status"].clone();
            item["action"] = match (local, t["status"].as_str()) {
                (true, Some("interrupted")) => "review_resume",
                (true, Some("failed")) => "investigate",
                _ => "user",
            }
            .into();
            items.push(item);
        }
    }
    for o in rows(board, "topics") {
        if o["status"] != "needs_you" || !topics.contains_key(&o["id"]) {
            continue;
        }
        for race in rows(o, "races").iter().filter(|r| {
            // Older peers only report the Topic status.
            r["needs_decision"].as_bool().unwrap_or_else(|| {
                r["decision"].is_null() && r["commander"].is_null() && !live.contains(&o["id"])
            })
        }) {
            items.push(
                json!({"kind":"race","action":"user","topic":o["id"],"topic_title":o["title"],
                "project":o["project_id"],"host":o["hostId"],"race":race["id"]}),
            );
        }
    }
    let user = items.iter().filter(|item| item["action"] == "user").count();
    json!({"total":items.len(),"requires_user":user,"items":items,"unavailable":board["unavailable"]})
}

#[cfg(test)]
#[test]
fn attention_keeps_request_identity_and_omits_private_content() {
    let board = json!({"projects":[{"id":"p","hostId":""},{"id":"remote","hostId":"peer"}],
        "topics":[{"id":"a","project_id":"p"},{"id":"old","project_id":"p","status":"archived"},{"id":"b","project_id":"remote"}],
        "tasks":[{"id":"1","topic_id":"a","status":"needs_input"},{"id":"2","topic_id":"a","status":"interrupted"},
            {"id":"3","topic_id":"old","status":"failed"},{"id":"4","topic_id":"b","status":"interrupted"},
            {"id":"5","topic_id":"a","status":"failed","race_state":"inactive"},
            {"id":"6","topic_id":"a","status":"failed","attention":{"kind":"issue","dismissed":true}}],
        "requests":[{"id":"old","task_id":"2","status":"answered"},{"id":"x","task_id":"1","status":"pending","interaction":{"kind":"question","questions":[{"secret":false}]}},
            {"id":"x","task_id":"1","status":"pending"},{"id":"y","task_id":"1","status":"pending","interaction":{"kind":"question","questions":[{"secret":false},{"secret":true,"text":"never expose"}]}}],
        "unavailable":["offline"]});
    let result = project(&board, None);
    assert_eq!(result["total"], 4);
    assert_eq!(result["requires_user"], 2);
    assert_eq!(result["items"][0]["action"], "review_answer");
    assert_eq!(result["items"][2]["action"], "review_resume");
    assert_eq!(result["items"][3]["action"], "user");
    assert!(!result.to_string().contains("never expose"));
    assert_eq!(project(&board, Some("p"))["total"], 3);
    assert_eq!(result["unavailable"][0], "offline");
}
