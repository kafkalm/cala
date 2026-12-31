//! The discoverable list and the live turn's HTTP permissions use the same routes.
//! Client effects are negotiated with the sending window, outside of the CLI.
use super::*;
use serde::Deserialize;

type Rule = (&'static str, &'static str, &'static str);
const GROUPS:&[(&str,&[Rule])] = &[
    ("workspace",&[
        ("GET","/v1/bot/capabilities","?group=... for details"),
        ("GET","/v1/bot/jobs","Unfinished Bot jobs and their live progress"),
        ("GET","/v1/bot/context","Earlier messages in this chat or topic. Use scope=ambient for the group before the topic, cursor for older pages or attachment=ID to read a listed file."),
        ("GET","/v1/bot/jobs/{id}/wait","Wait for an earlier job: ?until=project|topic|task|file|done. Check ready and objects; pending can be retried."),
        ("GET","/v1/schedules","Core schedules by project, topic or task"),
        ("GET","/v1/schedules/{id}","Schedule, execution and reusable target"),
        ("GET","/v1/schedules/{id}/runs","Past scheduled turns"),
        ("GET","/v1/schedule-runs","Specify project, optional state, from, to and before"),
        ("GET","/v1/schedule-runs/{id}","Run details and final reply"),
        ("POST","/v1/schedules","Create with project, topic or task owner, execution new_session or continue_session, optional target_topic or target_task, name, prompt and time or rule. Edit by id."),
        ("POST","/v1/schedules/{id}/run","Run once at the user's request"),
        ("DELETE","/v1/schedules/{id}","Remove schedule, retain runs"),
        ("GET","/v1/bot/schedules","Find scheduled work by task, topic, archived, q, before, limit"),
        ("GET","/v1/bot/schedules/{id}","Schedule and next run"),
        ("GET","/v1/bot/schedules/{id}/runs","Past runs by before, limit"),
        ("POST","/v1/bot/schedules","Create with name, prompt, zone (IANA), time (HH:MM), days (1=Monday), optional project for independent runs or task for a session turn. Edit by id. Set enabled to pause/resume."),
        ("POST","/v1/bot/schedules/{id}/run","Run once now at the user's request"),
        ("DELETE","/v1/bot/schedules/{id}","Remove the schedule. Retains its runs and deliveries."),
        ("GET","/v1/bot/files","Find delivered files. Filters: q, project, type, series, before, limit"),
        ("GET","/v1/bot/files/{id}","Read a delivered version. Use ?text=true for text"),
        ("POST","/v1/bot/files","Deliver name and text, or name, task and workspace-relative path. Set previous to the prior file ID only when revising it"),
        ("POST","/v1/bot/question","Ask questions with text, options, mode or picker, then end this turn"),
        ("POST","/v1/bot/link","Reference an existing projectId, topicId or taskId and optional requestId"),
        ("POST","/v1/bot/progress","title, step, optional completed, total, next[] for your current job"),
        ("POST","/v1/bot/delegate","title, prompt for an independent part of the current user request"),
        ("POST","/v1/bot/jobs/{id}/forward","Relay this user message once to a running job in the same space and channel"),
        ("POST","/v1/bot/jobs/{id}/stop","Stop a named Bot job only when the user requests it"),
        ("GET","/v1/snapshot","Local projects, topics, tasks and requests"),
        ("GET","/v1/project-sessions","?project_id=... to find native session IDs and working directories"),
        ("GET","/v1/spaces","Space IDs, names and connections"),
        ("POST","/v1/spaces","name, icon?"),
        ("PATCH","/v1/spaces/{space}","name?, icon?, feishu_account?, connections?"),
        ("GET","/v1/spaces/{space}/snapshot","Local board"),
        ("GET","/v1/workspace/spaces/{space}/snapshot","Board across devices. Respect unavailable and hostId"),
        ("GET","/v1/workspace/spaces/{space}/monitor","?from_ms=&to_ms=&project_id=..."),
        ("GET","/v1/workspace/activity","?q=&tab=decisions|following|pending&project=&flow=&before=&limit="),
        ("GET","/v1/bot/operations","?flow=... writes, reasons and HTTP outcomes"),
        ("GET","/v1/operations/{id}","Exact receipt for your own operation, when available"),
        ("GET","/v1/bot/watches","Topic follow-ups and open Bot questions"),
        ("POST","/v1/bot/watches","topic, enabled? (false stops), read?"),
        ("POST","/v1/projects","space_id, name, icon?, default_agent?, default_model?, default_reasoning_effort?, default_service_tier?, default_provider_id?"),
        ("POST","/v1/topics","project_id, title, prompt? (save draft only)"),
        ("POST","/v1/topics/start","project_id, title, prompt?, agent?, model? (create and run once)"),
        ("POST","/v1/topics/{topic}/run","Run saved Topic"),
        ("PATCH","/v1/topics/{topic}","project_id, previous, title"),
        ("POST","/v1/topics/{topic}/archive","Archive Topic"),
        ("DELETE","/v1/topics/{topic}/archive","Restore Topic"),
        ("GET","/v1/topics/{topic}/changes","Topic checkout changes, optional ?path=FILE"),
        ("GET","/v1/topics/{topic}/sources","?offset=..."),
        ("POST","/v1/topics/{topic}/races","Start a Topic race with request_id, instructions and agents. Leave selection to the user"),
        ("GET","/v1/races/{race}","Review candidates; adoption is a user decision"),
    ]),
    ("tasks",&[
        ("GET","/v1/bot/attention","?space=ID&project=optional. Inspect all unresolved requests and issues before triage"),
        ("GET","/v1/topics","List by project_id"),
        ("GET","/v1/tasks","List by topic_id (deleted=true for recoverable sessions) or search goals and replies using q, space, project_id, limit and before"),
        ("GET","/v1/tasks/{task}","Current task and session"),
        ("DELETE","/v1/tasks/{task}","Trash one idle session on request. Preview with GET ?delete_preview=true. Only with explicit approval include descendants and forks via ?cascade=true&expected=REVISION. Keep the Topic and files"),
        ("POST","/v1/tasks/{task}/restore","Restore a manually deleted session before its purge deadline on request"),
        ("GET","/v1/tasks/{task}/result","Latest turn or ?start=EVENT"),
        ("GET","/v1/tasks/{task}/changes","Current worktree changes, optional ?path=FILE for a patch"),
        ("GET","/v1/tasks/{task}/files","Browse ?path=DIR, or search ?mode=name|content&q=TEXT"),
        ("GET","/v1/tasks/{task}/session/context","Session context usage"),
        ("GET","/v1/tasks/{task}/session/history","?after=&limit=1..100"),
        ("GET","/v1/tasks/{task}/requests","Current session questions and approvals"),
        ("POST","/v1/tasks/{task}/requests/{request}/respond",r#"Public questions only. {"response":{"kind":"question","answers":[{"question_id":"q0","option_ids":["o0"]}]}} or text instead of option_ids. All questions required."#),
        ("POST","/v1/tasks","topic_id, title, prompt, agent?, model? (create only)"),
        ("POST","/v1/tasks/{task}/run","Run queued task"),
        ("POST","/v1/tasks/{task}/reply","prompt, expected_idle:true for follow-up"),
        ("POST","/v1/tasks/{task}/steer","prompt, expected_turn_id"),
        ("POST","/v1/tasks/{task}/resume","Only interrupted tasks. Check before repeating work"),
        ("POST","/v1/tasks/{task}/interrupt","Stop only on request"),
        ("POST","/v1/tasks/{task}/session/compact","Compact conversation"),
        ("GET","/v1/tasks/{task}/session/compact","Compaction status"),
        ("GET","/v1/orchestrations","?topic_id=..."),
        ("GET","/v1/orchestrations/{id}","Commander and workers"),
    ]),
    ("memory",&[
        ("GET","/v1/bot/memory","Optional ?project=ID (includes parent Space and global) or ?space=ID (includes global), q, limit, before. Latest revision per key in each scope"),
        ("PUT","/v1/bot/memory","scope: global|space|project, owner: ID (omit for global), kind: preference|fact|decision, key (stable), value, expected: current revision to replace"),
        ("DELETE","/v1/bot/memory/{revision}","Forget this revision. Check forgotten and never delete another scope implicitly"),
    ]),
    ("settings",&[
        ("PATCH","/v1/projects/{project}","default_agent?, default_model?, default_reasoning_effort?, default_service_tier?, default_provider_id?; use null to reset model/provider. Read current values from snapshot"),
        ("GET","/v1/projects/{project}/orchestrator","Commander settings"),
        ("PUT","/v1/projects/{project}/orchestrator","{agent,model?} or null"),
        ("GET","/v1/projects/{project}/account","Project account selection"),
        ("POST","/v1/projects/{project}/account","account, auto_switch"),
        ("POST","/v1/tasks/{task}/account","account, auto_switch"),
        ("GET","/v1/tasks/{task}/session/config","Current and next session settings"),
        ("PATCH","/v1/tasks/{task}/session/config","provider_id?, model?, reasoning_effort?, service_tier? for next turn. null resets to default"),
        ("PUT","/v1/tasks/{task}/session/config","agent, provider_id?, model?, reasoning_effort?, service_tier?, permission_mode (preserve existing permissions)"),
        ("GET","/v1/git/worktrees","Worktree root, fetch and cleanup policy"),
        ("GET","/v1/git/worktrees/usage","Worktree counts and bytes by Topic. Use ?poll=true while scanning"),
        ("GET","/v1/git/worktrees/expiry","Preview local branch expiry with ?days=3, 7, 14 or 30"),
        ("PATCH","/v1/git/worktrees","root? (absolute path, empty to reset), fetch_before_create?, merged_branch_expiry_days? (3, 7, 14, 30 or 0 for never)"),
        ("GET","/v1/card-extensions/defaults","Card defaults"),
        ("PUT","/v1/card-extensions/defaults","Array of installed extension settings"),
        ("GET","/v1/projects/{project}/card-extensions","?include_defaults=true"),
        ("PUT","/v1/projects/{project}/card-extensions","Array of installed extension settings"),
        ("DELETE","/v1/projects/{project}/card-extensions","Use defaults"),
        ("GET","/v1/agents","Installed agents and permissions"),
        ("GET","/v1/agents/registry","Available ACP packages for this executor"),
        ("POST","/v1/agents/registrations","{source:registry,id,version?} (latest by default) or {source:local,name,command,arguments,environment}. Core requires confirmation"),
        ("DELETE","/v1/agents/registrations/{id}","Remove custom ACP registration. Core requires confirmation"),
        ("GET","/v1/agents/installations","Installation status"),
        ("GET","/v1/agents/{agent}/versions","Agent versions"),
        ("PUT","/v1/agents/{agent}/launch","arguments, environment (null values retain saved fields), permission_mode. Core requires confirmation"),
        ("PUT","/v1/agents/{agent}/executable","path. Core requires confirmation"),
        ("POST","/v1/agents/{agent}/install","component? Core requires confirmation"),
        ("POST","/v1/agents/{agent}/update","component? Core requires confirmation"),
        ("GET","/v1/agents/{agent}/models","?provider_id=..."),
        ("GET","/v1/agents/{agent}/defaults","Agent defaults"),
        ("PUT","/v1/agents/{agent}/defaults","provider_id, model?, reasoning_effort?, service_tier?"),
        ("DELETE","/v1/agents/{agent}/defaults","Reset defaults"),
        ("GET","/v1/providers","?agent=..."),
        ("POST","/v1/providers","kind=api, source, name. For custom APIs pass base_url and protocol. Omit api_key for private user input or use reuse_key_from on the same gateway."),
        ("PATCH","/v1/providers/{provider}","name (manage API keys in the original client)"),
        ("DELETE","/v1/providers/{provider}","Remove connection after confirmation"),
        ("POST","/v1/subscriptions/{source}/accounts","name"),
        ("DELETE","/v1/subscriptions/{source}/accounts/{account}","Remove account after confirmation"),
        ("GET","/v1/providers/usage","?source=..."),
        ("GET","/v1/provider-presets","Available sources"),
        ("GET","/v1/subscriptions/{source}/accounts","Account selection"),
        ("PATCH","/v1/subscriptions/{source}/accounts/{account}","name"),
        ("PUT","/v1/subscriptions/{source}/accounts/order","ids in priority order"),
        ("GET","/v1/subscriptions/{source}/policy","Automatic switching"),
        ("PUT","/v1/subscriptions/{source}/policy","auto_switch"),
    ]),
    ("radar",&[
        ("GET","/v1/radar/scanners","Scanner concurrency"),
        ("PATCH","/v1/radar/scanners/{channel}","concurrency"),
        ("GET","/v1/projects/{project}/radar","?include_findings=false for settings only"),
        ("PATCH","/v1/projects/{project}/radar","auto_start"),
        ("GET","/v1/projects/{project}/radar/findings","Review findings"),
        ("POST","/v1/projects/{project}/radar/start","Start monitoring; opening the page is a client action"),
        ("POST","/v1/projects/{project}/radar/stop","Pause monitoring"),
        ("POST","/v1/projects/{project}/radar/restart","Restart analysis without pausing collection"),
        ("GET","/v1/projects/{project}/radar/channels/{kind}","List sources by channel"),
        ("POST","/v1/projects/{project}/radar/sources","Add source via radar github|feishu|email add"),
        ("PATCH","/v1/projects/{project}/radar/sources/{source}","enabled"),
        ("POST","/v1/projects/{project}/radar/channels/{kind}/{target}/remove","Remove one source"),
        ("GET","/v1/projects/{project}/radar/findings/{finding}/evidence","Finding evidence"),
        ("POST","/v1/projects/{project}/radar/findings/{finding}/start","Create a Topic for the finding"),
        ("POST","/v1/projects/{project}/radar/findings/{finding}/archive","Archive finding"),
        ("POST","/v1/projects/{project}/radar/findings/{finding}/restore","Restore finding"),
    ]),
    ("connections",&[
        ("GET","/v1/connection-catalog","Available connections"),
        ("GET","/v1/connectors/installations","Check installed connectors"),
        ("POST","/v1/connectors/feishu/install","Install Feishu/Lark for an explicit connection request"),
        ("GET","/v1/connectors/feishu/accounts","Feishu and Lark account IDs by brand"),
        ("GET","/v1/connectors/feishu/bindings","?account=ID"),
        ("POST","/v1/connectors/feishu/bindings","kind: chat, target, account?, project_id"),
        ("DELETE","/v1/connectors/feishu/bindings/{project}/chat","Remove requested binding"),
        ("GET","/v1/connectors/feishu/setup","?account=ID or ?draft=ID. Only connected means complete"),
        ("POST","/v1/connectors/feishu/setup","For interactive setup use client_connect directly. It starts and verifies authorization inside the conversation."),
        ("GET","/v1/connectors/slack/bindings","Slack project bindings"),
        ("POST","/v1/connectors/slack/bindings","account, project_id, target"),
        ("DELETE","/v1/connectors/slack/bindings/{project}","Remove requested binding"),
    ]),
];

#[derive(Deserialize)]
pub(super) struct QueryGroup {
    group: Option<String>,
}

pub(super) async fn list(Query(q): Query<QueryGroup>) -> ApiResult {
    let Some(group) = q.group else {
        return Ok(Json(
            json!({"groups":GROUPS.iter().map(|(key,_)|key).collect::<Vec<_>>()}),
        ));
    };
    let (_, rules) = GROUPS
        .iter()
        .find(|(key, _)| *key == group)
        .context("Unknown capability group")?;
    Ok(Json(
        json!({"group":group,"routes":rules.iter().map(|(method,path,input)|json!({"method":method,"path":path,"input":input})).collect::<Vec<_>>()}),
    ))
}

fn matches_route(template: &str, path: &str) -> bool {
    let mut parts = path.split('/');
    for part in template.split('/') {
        let Some(value) = parts.next() else {
            return false;
        };
        if part.starts_with('{') {
            if value.is_empty()
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            {
                return false;
            }
        } else if value != part {
            return false;
        }
    }
    parts.next().is_none()
}

pub(in crate::api) fn permitted(method: &Method, path: &str) -> bool {
    GROUPS
        .iter()
        .flat_map(|(_, rules)| rules.iter())
        .any(|(verb, template, _)| method.as_str() == *verb && matches_route(template, path))
}

#[cfg(test)]
#[test]
fn every_advertised_path_is_callable_and_only_in_the_declared_shape() {
    let mut unique = std::collections::HashSet::new();
    for (_, rules) in GROUPS {
        for (verb, path, _) in *rules {
            assert!(unique.insert((verb, path)));
            let example = path
                .split('/')
                .map(|p| if p.starts_with('{') { "cala-1" } else { p })
                .collect::<Vec<_>>()
                .join("/");
            assert!(permitted(&verb.parse().unwrap(), &example), "{verb} {path}");
        }
    }
    for path in [
        "/v1/bot/send",
        "/v1/bot/actions",
        "/v1/bot/client-actions/id",
        "/v1/tasks/t/terminal",
        "/v1/tasks/t%2Fr/run",
        "/v1/peers/ssh",
    ] {
        assert!(!permitted(&Method::POST, path));
    }
}
