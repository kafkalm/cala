//! HTTP and execution bridge. Legacy clients keep their Bot endpoints.
use super::*;
use crate::schedules::{self, history, Page, Preview};
use anyhow::ensure;
use axum::extract::{Extension, OriginalUri};
use bot::{schedules as legacy, BotTurn};
use rusqlite::{params, OptionalExtension};

pub(super) fn routes() -> Router<Arc<App>> {
    let plans = Router::new()
        .route("/", get(list).post(save))
        .route("/next", get(preview))
        .route("/{id}", get(read).delete(remove))
        .route("/{id}/run", post(run_now))
        .route("/{id}/runs", get(runs));
    Router::new()
        .nest("/v1/schedules", plans.clone())
        .nest("/v1/bot/schedules", plans)
        .route("/v1/schedule-runs", get(project_runs))
        .route("/v1/schedule-runs/{id}", get(detail))
}

async fn list(State(app): State<Arc<App>>, Query(p): Query<Page>) -> ApiResult {
    Ok(Json(schedules::page(&app.db.0.lock().unwrap(), p)?))
}
async fn read(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(schedules::lookup(&app.db.0.lock().unwrap(), &id)?))
}
async fn preview(Query(f): Query<Preview>) -> ApiResult {
    Ok(Json(
        json!({"next":f.due(jiff::Timestamp::now().as_millisecond())?}),
    ))
}

async fn save(
    State(app): State<Arc<App>>,
    OriginalUri(uri): OriginalUri,
    bot: Option<Extension<BotTurn>>,
    actor: Option<Extension<mesh::Actor>>,
    Json(mut input): Json<Value>,
) -> ApiResult {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let defaults = if uri.path() == "/v1/bot/schedules" {
        legacy::creation_settings(&tx, bot, &mut input)?
    } else {
        None
    };
    let saved = schedules::upsert(&tx, &input, defaults)?;
    if let Some(Extension(actor)) = actor {
        tx.execute(
            "INSERT OR IGNORE INTO mesh_schedules VALUES(?,?,?)",
            params![saved["id"].as_str(), actor.device, actor.subject],
        )
        .map_err(anyhow::Error::from)?;
    }
    tx.commit().map_err(anyhow::Error::from)?;
    bot::job_changed(&app);
    Ok(Json(saved))
}
async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    let removed = (|| -> Result<_> {
        if db
            .query_row("SELECT 1 FROM schedules WHERE id=?", [&id], |_| Ok(()))
            .optional()?
            .is_none()
        {
            return Ok(false);
        }
        ensure!(
            schedules::lookup(&db, &id)?["archived"] != true,
            "Restore the Topic first"
        );
        Ok(db.execute("DELETE FROM schedules WHERE id=?", [id])? == 1)
    })()?;
    bot::job_changed(&app);
    Ok(Json(json!({"removed":removed})))
}

pub(crate) fn start(app: &Arc<App>, id: &str, due: Option<i64>) -> Result<Option<String>> {
    let mut sessions = app.sessions.lock().unwrap();
    ensure!(!*app.shutdown.borrow(), "Host is shutting down");
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let Some(item) = schedules::claim(&tx, id, due)? else {
        return Ok(None);
    };
    let run = if item["execution"] == "legacy_bot" {
        let flow = legacy::launch(&tx, id)?;
        tx.commit()?;
        drop(db);
        drop(sessions);
        legacy::start(app.clone(), flow.clone());
        flow
    } else {
        let run = schedules::prepare(&tx, &item, &app.data)?;
        tx.commit()?;
        drop(db);
        crate::commands::enqueue_start(app, &mut sessions, &run.task, run.work)
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        format!("turn-{}", run.start)
    };
    bot::job_changed(app);
    Ok(Some(run))
}

async fn run_now(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let run = start(&app, &id, None)?;
    Ok(Json(json!({"flow":run,"run_id":run})))
}

async fn runs(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(p): Query<history::Filter>,
) -> ApiResult {
    report(app, move |db| {
        db.read_report(|c| {
            if legacy::has_runs(c, &id)? {
                legacy::history(c, &id, p)
            } else {
                history::list(c, Some(&id), p)
            }
        })
    })
    .await
    .map(Json)
    .map_err(Into::into)
}

async fn project_runs(State(app): State<Arc<App>>, Query(p): Query<history::Filter>) -> ApiResult {
    Ok(Json(
        report(app, move |db| db.read_report(|c| history::list(c, None, p))).await?,
    ))
}

async fn detail(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(
        report(app, move |db| db.read_report(|c| history::detail(c, &id))).await?,
    ))
}
