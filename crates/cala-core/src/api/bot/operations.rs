use super::*;
use serde::Deserialize;

#[derive(Clone)]
pub(crate) struct BotTurn {
    pub(in crate::api) flow: String,
}

pub(super) fn authorize(
    db: &Connection,
    token: &str,
    method: &Method,
    path: &str,
) -> Option<BotTurn> {
    if !capabilities::permitted(method, path) {
        return None;
    }
    let flow: String = db
        .query_row(
            "SELECT id FROM bot_flows WHERE token=? AND state='running' AND json_extract(settings,'$.review') IS NULL
        AND NOT EXISTS(SELECT 1 FROM bot_items WHERE flow=bot_flows.id AND pending)",
            [token],
            |r| r.get(0),
        )
        .ok()?;
    if let Some(key) = path.strip_prefix("/v1/operations/") {
        db.query_row(
            "SELECT 1 FROM bot_operations WHERE id=? AND flow=?",
            params![key, flow],
            |_| Ok(()),
        )
        .ok()?;
    }
    Some(BotTurn { flow })
}

#[derive(Deserialize)]
pub(super) struct Filter {
    flow: String,
    before: Option<i64>,
}

fn page(db: &Connection, f: Filter) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT b.rowid,b.id,b.method,b.path,b.reason,b.at,p.status FROM bot_operations b LEFT JOIN peer_operations p ON p.id=b.id
        WHERE b.flow=? AND b.rowid<? ORDER BY b.rowid DESC LIMIT 101",
    )?;
    let mut items=stmt.query_map(params![f.flow,f.before.unwrap_or(i64::MAX)],|r|{
        let status:Option<u16>=r.get(6)?;
        Ok(json!({"seq":r.get::<_,i64>(0)?,"id":r.get::<_,String>(1)?,"method":r.get::<_,String>(2)?,
        "path":r.get::<_,String>(3)?,"reason":r.get::<_,Option<String>>(4)?,"at":r.get::<_,i64>(5)?,
        "status":status,"state":match status{None|Some(0|202)=>"unconfirmed",Some(200..=299)=>"accepted",_=>"failed"}}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = if items.len() > 100 {
        items.pop();
        Some(items[99]["seq"].clone())
    } else {
        None
    };
    Ok(json!({"items":items,"next":next}))
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    Ok(Json(page(&app.db.0.lock().unwrap(), f)?))
}
