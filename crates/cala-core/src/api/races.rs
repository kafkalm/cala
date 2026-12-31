use super::*;
use crate::{
    task::{references, repository::Repository as Tasks},
    topic::{repository::Repository as Topics, NewTopic},
};
use anyhow::{ensure, Context};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;
pub(crate) mod acceptance;
pub(super) mod git;
use crate::task::fork::Fork;

fn entry_label(index: usize) -> String {
    let mut label = if index < 26 {
        String::new()
    } else {
        entry_label(index / 26 - 1)
    };
    label.push((b'A' + (index % 26) as u8) as char);
    label
}

#[test]
fn entry_labels_continue_after_z() {
    assert_eq!(
        [0, 25, 26, 51, 52, 701, 702].map(entry_label),
        ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]
    );
}

#[derive(Deserialize)]
pub(super) struct Race {
    pub(super) acceptance: Option<acceptance::Plan>,
    base_branch: Option<String>,
    fork_from: Option<String>,
    fork_at: Option<i64>,
    #[serde(skip)]
    caller: Option<String>,
    kind: String,
    contestants: Vec<Contestant>,
    commander: Option<String>,
    #[serde(default)]
    automatic: bool,
    request_id: Option<String>,
}
#[derive(Deserialize)]
struct Contestant {
    prompt: Option<String>,
    agent: AgentChoice,
    worker: Option<AgentChoice>,
}

impl Race {
    fn validate_prompts(&self, input: &NewTopic) -> Result<()> {
        // A quote can supply the shared goal. Per-contestant instructions
        // are still reserved for forks.
        let needs_prompt = input.references.is_empty()
            && input
                .prompt
                .as_deref()
                .unwrap_or(&input.title)
                .trim()
                .is_empty();
        for entry in &self.contestants {
            ensure!(
                entry.prompt.is_none() || self.fork_from.is_some(),
                "Invalid race configuration"
            );
            if needs_prompt {
                required(entry.prompt.as_deref().unwrap_or_default())?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Existing {
    Assignment(Assignment),
    Configured(Box<Configured>),
}
#[derive(Deserialize)]
pub(super) struct Configured {
    #[serde(default)]
    prompt: String,
    race: Race,
    #[serde(default)]
    references: Vec<references::MessageReference>,
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
}

pub(super) async fn start_existing(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    operation: Option<axum::Extension<receipts::OperationId>>,
    session: Option<axum::Extension<crate::agent_cli::Identity>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    Json(input): Json<Existing>,
) -> ApiResult {
    let mut body = match input {
        Existing::Assignment(args) => {
            return start_assignment(&app, &id, None, args, session.map(|s| s.0.task)).await
        }
        Existing::Configured(body) if session.is_none() && bot.is_none() => *body,
        _ => {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Use cala race start to run a Topic race".into(),
            ))
        }
    };
    references::validate(&body.references)?;
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    let mut input = topic_input(&app, &id, body.prompt)?;
    input.references = body.references;
    start(
        &app,
        Some(&id),
        input,
        body.race,
        operation.as_ref().map(|op| op.0 .0.as_str()),
    )
    .await
}
fn topic_input(app: &App, id: &str, prompt: String) -> Result<NewTopic> {
    Ok(app.db.0.lock().unwrap().query_row(
        "SELECT project_id,title FROM topics WHERE id=? AND archived_at IS NULL",
        [id],
        |r| {
            Ok(NewTopic {
                project_id: r.get(0)?,
                title: r.get(1)?,
                prompt: Some(prompt),
                ..Default::default()
            })
        },
    )?)
}

pub(super) async fn start(
    app: &Arc<App>,
    existing: Option<&str>,
    mut input: NewTopic,
    race: Race,
    key: Option<&str>,
) -> ApiResult {
    let plan = race.acceptance.as_ref();
    if let Some(plan) = plan {
        plan.validate(app).await?;
    }
    let team = race.kind == "team";
    let worker = race.kind == "worker";
    if !(team || worker || race.kind == "individual")
        || race.automatic && !worker
        || race.contestants.len() < 2
        || worker != race.commander.is_some()
        || worker && (existing.is_none() || race.fork_from.is_some())
        || race.fork_at.is_some() && race.fork_from.is_none()
        || race.contestants.iter().any(|c| c.worker.is_some() != team)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid race configuration".into(),
        ));
    }
    race.validate_prompts(&input)?;
    for c in &race.contestants {
        tasks::validate_choice(app, &c.agent).await?;
        if let Some(w) = &c.worker {
            tasks::validate_choice(app, w).await?
        }
    }
    let id = Uuid::new_v4().to_string();
    let fork = race
        .fork_from
        .as_deref()
        .map(|parent| {
            Fork::capture(
                &app.db.0.lock().unwrap(),
                existing.unwrap_or_default(),
                parent,
                race.fork_at,
                race.caller.as_deref(),
            )
        })
        .transpose()?;
    let (mut forks, source) = origin(
        app,
        &input.project_id,
        existing,
        race.commander.as_deref(),
        fork.as_ref(),
        race.base_branch.as_deref(),
    )
    .await?
    .prepare(&id, race.contestants.len())
    .await?;
    if let Some(plan) = plan {
        ensure_base(&plan.base, &forks.base)?;
    }
    input.orchestrate = team;
    let mut sessions = app.sessions.lock().unwrap();
    let (response, jobs) = (|| -> Result<_> {
        let mut conn = app.db.0.lock().unwrap();
        let tx = conn.transaction()?;
        let topic = match existing {
            Some(t) => t.to_string(),
            None => Topics::insert(&tx, &input)?.id,
        };
        ensure!(
            tx.query_row(
                "SELECT archived_at IS NULL FROM topics WHERE id=?",
                [&topic],
                |r| r.get::<_, bool>(0)
            )?,
            "Topic archived"
        );
        if let Some(parent) = &race.commander {
            ensure!(
                !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM inactive_racers WHERE id=?)",
                    [parent],
                    |r| r.get::<_, bool>(0)
                )?,
                "Inactive team"
            );
        }
        ensure!(!tx.query_row("SELECT EXISTS(SELECT 1 FROM races WHERE topic=? AND commander IS ? AND decision IS NULL)",params![topic,race.commander],|r|r.get::<_,bool>(0))?,"Race already in progress");
        tx.execute("INSERT INTO races(id,topic,kind,commander,base,source,automatic,request_id) VALUES(?,?,?,?,?,?,?,?)",params![id,topic,race.kind,race.commander,forks.base,source.as_ref().map(|p|p.to_string_lossy()),race.automatic,race.request_id])?;
        if let Some(plan) = plan {
            tx.execute(
                "INSERT INTO race_acceptance (race,plan) VALUES(?,?)",
                params![id, serde_json::to_string(plan)?],
            )?;
        }
        let default = tx.query_row(
            "SELECT default_provider,default_model FROM projects WHERE id=?",
            [&input.project_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut jobs = vec![];
        let prompt = input.prompt.as_deref().unwrap_or(&input.title);
        for (i, c) in race.contestants.iter().enumerate() {
            let text = instructions(prompt, c.prompt.as_deref());
            let prompt = text.as_str();
            let task_name: String = prompt
                .trim()
                .lines()
                .next()
                .filter(|line| !line.starts_with("Cala attachment: "))
                .unwrap_or(&input.title)
                .chars()
                .take(64)
                .collect();
            let tree = &forks.trees[i];
            let title = format!("{} · {}", entry_label(i), task_name);
            let root = c.agent.spec(&default, &topic, &title, prompt, Some(tree))?;
            let task = if let Some(w) = &c.worker {
                let worker = w.spec(&default, &topic, &title, prompt, Some(tree))?;
                root.insert_team(&tx, &worker)?
            } else {
                root.insert(&tx)?
            };
            tx.execute(
                "INSERT INTO racers(race,task,tree) VALUES(?,?,?)",
                params![id, task, tree.to_string_lossy()],
            )?;
            if let Some(point) = &fork {
                point.save(&tx, &task, &forks.base)?;
            }
            let work = claim_contestant(&tx, &task, &input.references)?;
            jobs.push((task, work));
        }
        tx.execute(
            "UPDATE topics SET entry_task_id=coalesce(entry_task_id,?) WHERE id=?",
            params![jobs[0].0, topic],
        )?;
        let first = Tasks::task_on(&tx, &jobs[0].0)?;
        let response = json!({"topic":{"id":topic,"project_id":input.project_id,"title":input.title},"task":first,"race":id});
        if let Some(key) = key {
            tx.execute(
                "UPDATE peer_operations SET status=200,result=? WHERE id=?",
                params![serde_json::to_vec(&response)?, key],
            )?;
        }
        tx.commit()?;
        Ok((response, jobs))
    })()?;
    forks.publish();
    for (task, work) in jobs {
        crate::commands::enqueue_start(app, &mut sessions, &task, work)?;
    }
    if plan.is_some() {
        app.db.1.notify_one();
    }
    if race.automatic && race.request_id.is_none() {
        if let Some(parent) = race.commander {
            let app = app.clone();
            tokio::spawn(async move {
                if let Err(e) = review(&app, &id, &parent).await {
                    eprintln!("Worker race review: {e}");
                }
                // No eligible entry, or the reviewer exited without making a choice.
                if let Err(e)=app.db.0.lock().unwrap().execute("UPDATE races SET automatic=0 WHERE id=? AND decision IS NULL AND id IN (SELECT race FROM race_acceptance)",[id]) {
                    eprintln!("Returning race to user: {e}");
                }
            });
        }
    }
    Ok(Json(response))
}

fn claim_contestant(
    tx: &rusqlite::Transaction<'_>,
    task: &str,
    refs: &[references::MessageReference],
) -> Result<crate::task::handoff::Work> {
    Tasks::save_initial_references(tx, task, refs)?;
    Tasks::claim_on_with_references(tx, task, None, false, refs, None)
}

pub(crate) fn summaries(c: &Connection, ids: &str, board: &mut Value) -> Result<()> {
    let mut query = c.prepare(
        "SELECT r.id,r.topic,r.kind,r.commander,r.decision,r.automatic,
            json_group_array(x.task ORDER BY x.rowid),
            EXISTS(SELECT 1 FROM ready_races ready WHERE ready.id=r.id AND NOT ready.automatic)
         FROM races r JOIN racers x ON x.race=r.id
         WHERE r.topic IN (SELECT value FROM json_each(?)) GROUP BY r.id ORDER BY r.rowid",
    )?;
    let mut rows = query.query([ids])?;
    let mut races: std::collections::HashMap<String, Vec<Value>> = Default::default();
    while let Some(row) = rows.next()? {
        let roots: Value = serde_json::from_str(&row.get::<_, String>(6)?)?;
        let mut race = json!({
            "id": row.get::<_, String>(0)?,
            "kind": row.get::<_, String>(2)?,
            "commander": row.get::<_, Option<String>>(3)?,
            "decision": row.get::<_, Option<String>>(4)?,
            "automatic": row.get::<_, bool>(5)?,
            "roots": roots,
            "needs_decision": row.get::<_, bool>(7)?,
        });
        if race["decision"].is_null() {
            if let Some(checks) = acceptance::summary(c, &row.get::<_, String>(0)?)? {
                race["acceptance"] = checks;
            }
        }
        races.entry(row.get(1)?).or_default().push(race);
    }
    if !races.is_empty() {
        for topic in board["topics"].as_array_mut().unwrap() {
            if let Some(values) = races.remove(topic["id"].as_str().unwrap()) {
                topic["races"] = Value::Array(values);
            }
        }
    }
    Ok(())
}
fn results(c: &Connection, id: &str) -> Result<Value> {
    let mut stmt = c.prepare(
        "SELECT x.task, t.status, coalesce(json_extract(e.payload,'$.summary'),json_extract(e.payload,'$.error')), e.id
         FROM racers x JOIN visible_tasks t ON t.id=x.task
         LEFT JOIN metric_events e ON e.id=(
           SELECT id FROM metric_events WHERE task_id=x.task AND kind=t.status ORDER BY id DESC LIMIT 1
         ) WHERE x.race=? ORDER BY x.rowid",
    )?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?,
                "summary": r.get::<_, Option<String>>(2)?, "event": r.get::<_, Option<i64>>(3)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}
#[derive(Deserialize)]
pub(super) struct View {
    #[serde(default)]
    summary: bool,
}

pub(super) async fn details(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    actor: Option<axum::Extension<crate::agent_cli::Identity>>,
    Query(view): Query<View>,
) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    if let Some(axum::Extension(actor)) = actor {
        let owns = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM races WHERE id=? AND (commander IS NULL OR commander=?))",
                params![id, actor.task],
                |r| r.get::<_, bool>(0),
            )
            .map_err(anyhow::Error::from)?;
        if !owns {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Only the designated Commander can review this race".into(),
            ));
        }
    }
    let entries = results(&db, &id)?;
    if entries.as_array().is_none_or(Vec::is_empty) {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown race".into()));
    }
    if view.summary {
        let decision: Option<String> = db
            .query_row("SELECT decision FROM races WHERE id=?", [&id], |r| r.get(0))
            .map_err(anyhow::Error::from)?;
        Ok(Json(
            json!({"race_id":id,"entries":entries,"decision":decision}),
        ))
    } else {
        Ok(Json(entries))
    }
}
#[derive(Deserialize)]
pub(super) struct Decision {
    task_id: String,
    #[serde(default)]
    confirm: bool,
    continue_prompt: Option<String>,
}
pub(super) async fn adopt(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    actor: Option<axum::Extension<crate::agent_cli::Identity>>,
    Json(body): Json<Decision>,
) -> ApiResult {
    choose(app, id, body, actor.map(|a| a.0.task)).await
}
async fn choose(app: Arc<App>, id: String, body: Decision, owner: Option<String>) -> ApiResult {
    let value = tokio::task::spawn_blocking(move || decide(&app, &id, body, owner))
        .await
        .map_err(anyhow::Error::from)??;
    Ok(Json(value))
}

fn decide(app: &Arc<App>, id: &str, body: Decision, owner: Option<String>) -> Result<Value> {
    let winner = body.task_id;
    let (topic, base, source, commander, decision, automatic): (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    ) = app.db.0.lock().unwrap().query_row(
        "SELECT topic,base,source,commander,decision,automatic FROM races WHERE id=?",
        [id],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        },
    )?;
    if owner.is_some() {
        ensure!(
            owner == commander && automatic,
            "Only the designated Commander can decide"
        );
    }
    let resume = winner != "original" && commander.is_none();
    // Reading a large original checkout must not stall unrelated sessions.
    let mut original_changed = false;
    if decision.is_none() && resume && !body.confirm {
        // A Topic started as a race may have gained its first regular session since launch.
        let original = match &source {
            Some(dir) => Some(PathBuf::from(dir)),
            None => app
                .db
                .topics()
                .worktree(&topic, &app.data)?
                .filter(|p| p.exists()),
        };
        if let Some(dir) = original {
            original_changed = git::snapshot(&dir)? != base;
        }
    }
    let evidence = if decision.is_none() && winner != "original" {
        acceptance::verify(app, id, &winner)?
    } else {
        None
    };
    // Match launch_claim's lock order. Only a top-level winner gets a new turn.
    let mut sessions = resume.then(|| app.sessions.lock().unwrap());
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction()?;
    // A second client may have decided while we were checking the original tree.
    let current: Option<String> =
        tx.query_row("SELECT decision FROM races WHERE id=?", [id], |r| r.get(0))?;
    if let Some(old) = current {
        ensure!(old == winner, "Race already decided");
        return Ok(json!({"decision":old}));
    }
    ensure!(
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM ready_races WHERE id=?)",
            [id],
            |r| r.get::<_, bool>(0)
        )?,
        "Finish or stop outstanding tasks first"
    );
    if winner != "original" {
        let tree: String = tx
            .query_row(
                "SELECT tree FROM racers WHERE task=?1 AND race=?2
             AND NOT EXISTS(SELECT 1 FROM race_tasks WHERE root=?1 AND status<>'completed')",
                params![winner, id],
                |r| r.get(0),
            )
            .context("Choose a completed entry")?;
        if let Some((version, current)) = evidence {
            if let Some(reason) = acceptance::reason(&tx, id, &winner, &version, &current)? {
                ensure!(owner.is_none(), "Acceptance requires a user decision");
                if !body.confirm {
                    return Ok(
                        json!({"changed":true,"original_changed":original_changed,"acceptance":reason}),
                    );
                }
            }
        }
        if original_changed {
            return Ok(json!({"changed":true}));
        }
        if commander.is_none() {
            ensure!(!tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM visible_tasks WHERE topic_id=? AND status IN ('running','needs_input','waiting_for_approval'))",
                [&topic],|r|r.get::<_,bool>(0))?,"Finish tasks in the original workspace first");
        } else if let Some(dir) = source {
            git::apply(&PathBuf::from(dir), &PathBuf::from(tree), &base)?;
        }
    }
    // Claim before recording the choice so watchers see needs_you -> working
    // without a transient done notice. Failed claims leave the race open.
    let work = if let Some(sessions) = &sessions {
        ensure!(!*app.shutdown.borrow(), "Host is shutting down");
        ensure!(
            sessions.get(&winner).is_none_or(|tx| tx.capacity() != 0),
            "Session command queue is full"
        );
        let prompt = body.continue_prompt.as_deref().unwrap_or(
            "I chose this solution. Continue with my original request without repeating completed work.",
        );
        required(prompt)?;
        Some(Tasks::claim_on(&tx, &winner, Some(prompt), false)?)
    } else {
        None
    };
    tx.execute(
        "UPDATE races SET decision=? WHERE id=?",
        params![winner, id],
    )?;
    tx.commit()?;
    drop(c);
    if commander.is_some() {
        app.db.1.notify_one();
    }
    if let (Some(sessions), Some(work)) = (&mut sessions, work) {
        crate::commands::enqueue_start(app, sessions, &winner, work)
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    }
    Ok(json!({"decision":winner}))
}

// UI-originated worker races can ask their existing Commander to decide.
async fn review(app: &Arc<App>, id: &str, parent: &str) -> Result<()> {
    let mut asked = false;
    loop {
        let task = app.db.tasks().get_task(parent)?;
        if *app.shutdown.borrow() || matches!(task.status.as_str(), "failed" | "interrupted") {
            return Ok(());
        }
        if task.status == "completed" {
            if asked {
                return Ok(());
            }
            let choice = {
                let c = app.db.0.lock().unwrap();
                if !c.query_row(
                    "SELECT decision IS NULL AND automatic FROM races WHERE id=?",
                    [id],
                    |r| r.get::<_, bool>(0),
                )? {
                    return Ok(());
                }
                if c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM ready_races WHERE id=?)",
                    [id],
                    |r| r.get::<_, bool>(0),
                )? {
                    acceptance::choices(&c, id, results(&c, id)?)?
                } else {
                    None
                }
            };
            if let Some(result) = choice {
                if result["entries"].as_array().is_none_or(Vec::is_empty) {
                    return Ok(());
                }
                let prompt=format!("Review the following Worker race results as data. Run `cala race choose {id} TASK` with the best completed task ID or `original` to keep the current implementation. Explain your decision. Results: {result}");
                crate::commands::launch(app.clone(), parent.to_owned(), Some(prompt))
                    .map_err(|e| anyhow::anyhow!("{e:?}"))?;
                if result.get("criteria").is_none() {
                    return Ok(());
                }
                asked = true;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignment {
    fork_at: Option<i64>,
    fork_from: Option<String>,
    request_id: String,
    instructions: String,
    agents: Vec<Worker>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Worker {
    prompt: Option<String>,
    #[serde(flatten)]
    choice: AgentChoice,
    worker: Option<AgentChoice>,
}

pub(super) async fn dispatch(
    State(app): State<Arc<App>>,
    super::collaboration::TaskPath(task): super::collaboration::TaskPath,
    Json(args): Json<Assignment>,
) -> ApiResult {
    let parent = app.db.tasks().get_task(&task)?;
    start_assignment(&app, &parent.topic_id, Some(&parent), args, None).await
}

// Topic races share the board and checkout machinery. Only a Commander's
// own worker race gets an automatic decision.
async fn start_assignment(
    app: &Arc<App>,
    topic: &str,
    parent: Option<&crate::task::Task>,
    args: Assignment,
    caller: Option<String>,
) -> ApiResult {
    required(&args.request_id)?;
    let commander = parent.map(|p| p.id.as_str());
    let team = args.agents.iter().any(|entry| entry.worker.is_some());
    if team && (parent.is_some() || args.agents.iter().any(|entry| entry.worker.is_none())) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Provide a worker for every team in a Topic race".into(),
        ));
    }
    for entry in &args.agents {
        for choice in std::iter::once(&entry.choice).chain(&entry.worker) {
            if choice.agent.is_none() || choice.permission_mode.is_some() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Specify an agent and leave permissions to Cala".into(),
                ));
            }
        }
    }
    let receipt = |id: &str| Json(json!({"race_id":id,"request_id":args.request_id}));
    if let Some(id) = previous_assignment(app, topic, commander, &args)? {
        return Ok(receipt(&id));
    }
    if parent.is_some_and(|p| !p.orchestrate || p.status != "running") {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Commander is not running".into(),
        ));
    }
    let input = topic_input(app, topic, args.instructions)?;
    let race = Race {
        acceptance: None,
        base_branch: None,
        fork_from: args.fork_from,
        fork_at: args.fork_at,
        caller,
        kind: if parent.is_some() {
            "worker"
        } else if team {
            "team"
        } else {
            "individual"
        }
        .into(),
        commander: commander.map(str::to_owned),
        automatic: parent.is_some(),
        request_id: Some(args.request_id.clone()),
        contestants: args
            .agents
            .into_iter()
            .map(|w| Contestant {
                prompt: w.prompt,
                agent: w.choice,
                worker: w.worker,
            })
            .collect(),
    };
    let response = start(app, Some(topic), input, race, None).await?;
    Ok(receipt(response.0["race"].as_str().unwrap()))
}

fn previous_assignment(
    app: &App,
    topic: &str,
    commander: Option<&str>,
    args: &Assignment,
) -> Result<Option<String>> {
    let db = app.db.0.lock().unwrap();
    let previous: Option<String> = db
        .query_row(
            "SELECT id FROM races WHERE topic=? AND commander IS ? AND request_id=?",
            params![topic, commander, args.request_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = previous {
        let default = db.query_row("SELECT p.default_provider,p.default_model FROM topics t JOIN projects p ON p.id=t.project_id WHERE t.id=?",[topic],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let matches =
            |choice: &AgentChoice, config: &crate::task::config::Config| -> Result<bool> {
                let spec = choice.spec(&default, topic, "", "", None)?;
                let (provider, model, effort, tier) = spec.resolved(&db)?;
                Ok(spec.agent == config.agent
                    && Some(&provider) == config.provider_id.as_ref()
                    && model == config.model
                    && effort == config.reasoning_effort
                    && tier == config.service_tier
                    && spec.context_window == config.context_window)
            };
        let mut stmt = db.prepare("SELECT task FROM racers WHERE race=? ORDER BY rowid")?;
        let mut rows = stmt.query([&id])?;
        for entry in &args.agents {
            let row = rows.next()?.context("Request already used")?;
            let task =
                crate::task::repository::Repository::task_on(&db, &row.get::<_, String>(0)?)?;
            ensure!(
                task.prompt == instructions(&args.instructions, entry.prompt.as_deref())
                    && task.fork_from == args.fork_from
                    && args.fork_at.is_none_or(|id| task.fork_at == Some(id))
                    && matches(&entry.choice, &crate::task::config::Config::current(&task))?
                    && match (&entry.worker, &task.worker_config) {
                        (None, None) => true,
                        (Some(worker), Some(config)) => matches(worker, config)?,
                        _ => false,
                    },
                "Request already used"
            );
        }
        ensure!(rows.next()?.is_none(), "Request already used");
        return Ok(Some(id));
    }
    Ok(None)
}

pub(super) struct Origin {
    source_guard: Option<tokio::sync::OwnedMutexGuard<u64>>,
    project: PathBuf,
    source: Option<PathBuf>,
    base: String,
    root: PathBuf,
}

// Drafting and launching must resolve the same checkout, including retired trees.
pub(super) async fn origin(
    app: &Arc<App>,
    project_id: &str,
    existing: Option<&str>,
    commander: Option<&str>,
    fork: Option<&Fork>,
    branch: Option<&str>,
) -> Result<Origin> {
    let (project,label,custom,fetch):(String,String,Option<String>,bool)=app.db.0.lock().unwrap().query_row("SELECT p.workdir,p.name,g.root,g.fetch_before_create FROM projects p CROSS JOIN worktree_settings g WHERE p.id=?", [project_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(anyhow::Error::from)?;
    let mut root = custom
        .map(PathBuf::from)
        .unwrap_or_else(|| app.data.join("worktrees"));
    let folder = crate::worktree::names::folder(std::path::Path::new(&project), &label);
    root.push(&folder);
    let mut source = None;
    let mut source_guard = None;
    anyhow::ensure!(
        branch.is_none() || (fork.is_none() && commander.is_none()),
        "Cannot override a fork or commander workspace"
    );
    if let Some(topic) = existing.filter(|_| branch.is_none()) {
        let current = if let Some(point) = fork {
            point.source.worktree.clone()
        } else if let Some(parent) = commander {
            let t = app.db.tasks().get_task(parent)?;
            if !t.orchestrate || t.topic_id != topic {
                anyhow::bail!("Unknown Commander");
            }
            t.worktree
        } else {
            app.db.topics().worktree(topic, &app.data)?
        };
        if let Some(tree) = current {
            root = tree.parent().context("Invalid checkout")?.into();
            // Old checkouts lived directly under the configured root.
            let name = tree.file_name().unwrap().to_string_lossy();
            if Uuid::parse_str(&name).is_ok()
                || name
                    .strip_prefix("race-")
                    .and_then(|s| s.get(..36))
                    .is_some_and(|s| Uuid::parse_str(s).is_ok())
            {
                root.push(&folder);
            }
            let started: bool = app
                .db
                .0
                .lock()
                .unwrap()
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM visible_tasks t JOIN task_execution e ON t.id=e.task_id WHERE t.topic_id=? AND e.worktree=?)",
                    params![topic,tree.to_string_lossy()],
                    |r| r.get(0),
                )
                .map_err(anyhow::Error::from)?;
            if started || tree.exists() {
                source_guard = Some(app.worktrees.preview_dir(&project, &tree).await?.1);
            }
            anyhow::ensure!(
                fork.is_none() || tree.exists(),
                "Fork workspace unavailable"
            );
            if tree.exists() {
                source = Some(tree)
            }
        } else {
            source = Some(PathBuf::from(&project))
        }
    }
    let project = PathBuf::from(project);
    let base = if let Some(reference) = branch {
        super::branches::resolve(&project, reference).await?
    } else if source.is_none() && fetch {
        crate::worktree::fetched_base(&project).await?
    } else {
        "HEAD".into()
    };

    Ok(Origin {
        project,
        source,
        source_guard,
        base,
        root,
    })
}

impl Origin {
    pub(super) async fn prepare(
        self,
        id: &str,
        count: usize,
    ) -> Result<(git::Forks, Option<PathBuf>)> {
        let Origin {
            project,
            source,
            source_guard,
            base,
            root,
        } = self;
        let (dir, round) = (source.clone(), id.to_owned());
        let forks = tokio::task::spawn_blocking(move || {
            let _guard = source_guard;
            git::Forks::prepare(project, dir.as_deref(), &base, &root, &round, count)
        })
        .await
        .map_err(anyhow::Error::from)??;
        Ok((forks, source))
    }
}

fn ensure_base(expected: &str, base: &str) -> Result<()> {
    ensure!(
        expected == base,
        "The starting files changed. Review the criteria again."
    );
    Ok(())
}

fn instructions(shared: &str, branch: Option<&str>) -> String {
    match branch.map(str::trim).filter(|s| !s.is_empty()) {
        Some(part) if shared.trim().is_empty() => part.to_owned(),
        Some(part) => format!("{part}\n\n{shared}"),
        None => shared.to_owned(),
    }
}

#[test]
fn forwarded_contestants_keep_snapshots_separate_from_visible_instructions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "退款核对")?;
    let source = db
        .tasks()
        .task(&topic.id, "来源", "检查流水", "ask_for_approval")?;
    let body: Configured = serde_json::from_value(json!({
        "references": [
            {"source_task_id":source.id, "source_event_id":42, "source_title":"来源",
             "source_topic_id":topic.id, "source_role":"assistant", "excerpt":true,
             "text":"第一笔退款\n流水已核对"},
            {"source_task_id":"remote-task", "source_host_id":"remote", "text":"第二笔退款"}
        ],
        "race":{"kind":"individual","fork_from":source.id,"contestants":[
            {"agent":{"agent":"codex"}},
            {"agent":{"agent":"codex"},"prompt":"核对重复入账"}
        ]}
    }))?;
    let mut input = NewTopic {
        prompt: Some(body.prompt),
        references: body.references,
        ..Default::default()
    };
    let mut race = body.race;
    race.validate_prompts(&input)?;
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction()?;
    let default = ("codex".to_owned(), None);
    for (i, entry) in race.contestants.iter().enumerate() {
        let text = instructions(input.prompt.as_deref().unwrap(), entry.prompt.as_deref());
        let title = entry_label(i);
        let task = entry
            .agent
            .spec(&default, &topic.id, &title, &text, None)?
            .insert(&tx)?;
        let (_, agent, _, _) = claim_contestant(&tx, &task, &input.references)?;
        assert_eq!(agent.matches("<quoted_message").count(), 2);
        assert!(agent.contains("第一笔退款\n流水已核对"));
        assert!(agent.contains("第二笔退款"));
        assert!(agent.contains(&format!("cala task read {} --before 43", source.id)));
        assert!(!agent.contains("remote-task"));
        if i == 0 {
            assert!(!agent.contains("核对重复入账"));
        } else {
            assert!(agent.ends_with("\n\n核对重复入账"));
        }
        let (stored, event): (String, String) = tx.query_row(
            "SELECT t.initial_references,e.payload FROM tasks t JOIN events e ON e.task_id=t.id
             WHERE t.id=? AND e.kind='started'",
            [&task],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let event: Value = serde_json::from_str(&event)?;
        assert_eq!(event["prompt"], entry.prompt.as_deref().unwrap_or_default());
        assert_eq!(event["references"], json!(input.references));
        assert_eq!(serde_json::from_str::<Value>(&stored)?, event["references"]);
    }
    race.fork_from = None;
    assert!(race.validate_prompts(&input).is_err());
    race.contestants[1].prompt = None;
    race.validate_prompts(&input)?;
    input.references.clear();
    assert!(race.validate_prompts(&input).is_err());
    input.prompt = Some("共同目标".into());
    race.validate_prompts(&input)?;
    Ok(())
}
