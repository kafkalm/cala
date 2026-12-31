//! Sensitive configuration writes reuse the real question form. A model-generated
//! "yes" cannot grant approval. Bind the user's answer to one request digest.
use super::*;
use crate::api::{ApiError, StatusCode};

impl BotTurn {
    pub(in crate::api) fn queue_review(&self, db: &Connection, review: Value) -> Result<()> {
        let settings: String = db.query_row(
            "SELECT json_set(settings,'$.schedule',schedule) FROM bot_flows WHERE id=?",
            [&self.flow],
            |r| r.get(0),
        )?;
        let channel = Channel::of(&serde_json::from_str(&settings)?);
        if let Some(form) = review.get("form") {
            channel.require(&form["interaction"])?;
        }
        ensure!(
            channel.has_window() || review.get("form").is_some(),
            "Complete this configuration in Cala"
        );
        ensure!(
            db.execute(
                "UPDATE bot_flows SET settings=json_set(settings,'$.review',json(?))
            WHERE id=? AND state='running' AND json_extract(settings,'$.review') IS NULL",
                params![review.to_string(), self.flow]
            )? == 1,
            "Turn already waiting for input"
        );
        Ok(())
    }

    pub(in crate::api) fn needs_review(
        &self,
        db: &Connection,
        method: &str,
        path: &str,
        body: &[u8],
        digest: &str,
    ) -> Result<bool, ApiError> {
        let parts = path
            .trim_start_matches("/v1/")
            .split('/')
            .collect::<Vec<_>>();
        let input: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        if input.get("api_key").is_some() {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Use the provider settings for credentials".into(),
            ));
        }
        let sensitive = match (method, parts.as_slice()) {
            ("PUT", ["agents", _, "launch" | "executable"])
            | ("POST", ["agents", _, "install" | "update"] | ["agents", "registrations"])
            | ("DELETE", ["agents", "registrations", _])
            | ("DELETE", ["providers", _] | ["subscriptions", _, "accounts", _]) => true,
            ("PUT", ["tasks", task, "session", "config"]) => {
                let mode: String = db
                    .query_row(
                        "SELECT permission_mode FROM tasks WHERE id=?",
                        [task],
                        |r| r.get(0),
                    )
                    .map_err(anyhow::Error::from)?;
                input["permission_mode"] != mode
            }
            ("POST", ["tasks"] | ["topics", "start"] | ["topics", _, "run"]) => {
                input["permission_mode"].is_string()
            }
            _ => false,
        };
        if !sensitive {
            return Ok(false);
        }
        if input["environment"]
            .as_object()
            .is_some_and(|env| env.values().any(|v| !v.is_null()))
        {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Enter environment values in Agent settings".into(),
            ));
        }
        // Consume once, in the same transaction that reserves the HTTP receipt.
        if db
            .execute(
                "UPDATE bot_items SET signature=NULL WHERE signature=?1 AND kind='ask'
            AND json_extract(answer,'$.answers[0].option_ids[0]')='approve'
            AND seq=(SELECT max(seq) FROM bot_items WHERE flow=?2)",
                params![digest, self.flow],
            )
            .map_err(anyhow::Error::from)?
            == 1
        {
            return Ok(false);
        }
        let review = json!({"signature":digest,"target":format!("{method} {path}"),"input":input});
        self.queue_review(db, review)?;
        Ok(true)
    }
}

pub(super) fn present(db: &Connection, flow: &str) -> Result<bool> {
    let (raw,locale):(Option<String>,Option<String>)=db.query_row(
        "SELECT json_extract(settings,'$.review'),json_extract(settings,'$.client.settings.locale.current') FROM bot_flows WHERE id=?",
        [flow], |r| Ok((r.get(0)?,r.get(1)?)))?;
    let Some(raw) = raw else { return Ok(false) };
    let review: Value = serde_json::from_str(&raw)?;
    let (title, once, deny) = match locale.as_deref() {
        Some("zh-CN") => ("应用这项更改？", "仅允许这次", "拒绝"),
        Some("zh-TW") => ("套用這項變更？", "僅允許這次", "拒絕"),
        Some("ja") => ("変更を適用しますか？", "今回のみ許可", "拒否"),
        Some("ko") => ("변경 사항을 적용할까요?", "이번만 허용", "거부"),
        Some("fr") => (
            "Appliquer cette modification ?",
            "Autoriser une fois",
            "Refuser",
        ),
        Some("es") => ("¿Aplicar el cambio?", "Permitir una vez", "Rechazar"),
        _ => ("Apply this change?", "Allow once", "Decline"),
    };
    let data = if let Some(form) = review.get("form") {
        form.clone()
    } else if review["provider"].is_object() {
        json!({"provider":review["provider"],"interaction":{"kind":"question","blocking":true,"questions":[
            {"id":"q0","text":review["title"],"mode":"text","options":[],"allow_text":true,"secret":true}
        ]}})
    } else {
        json!({"prompt":format!("{}\n\n```json\n{}\n```",review["target"].as_str().unwrap_or_default(),review["input"]),
            "interaction":{"kind":"question","blocking":true,"questions":[
            {"id":"q1","text":title,"mode":"single","secret":false,"allow_text":false,"options":[{"id":"approve","label":once},{"id":"decline","label":deny}]}
        ]}})
    };
    interaction::insert(db, flow, &data, review["signature"].as_str())?;
    db.execute(
        "UPDATE bot_flows SET settings=json_remove(settings,'$.review') WHERE id=?",
        [flow],
    )?;
    Ok(true)
}

#[cfg(test)]
#[test]
fn approval_is_single_use_and_bound_to_exact_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?
        .0
        .into_inner()
        .unwrap();
    db.execute_batch("INSERT INTO bot_flows(id,state,settings) VALUES('f','running','{}')")?;
    let turn = BotTurn { flow: "f".into() };
    let check = |digest| {
        turn.needs_review(&db, "PUT", "/v1/agents/codex/launch", b"{}", digest)
            .unwrap()
    };
    assert!(check("a"));
    assert!(present(&db, "f")?);
    db.execute(
        "UPDATE bot_items SET answer=?,pending=0 WHERE flow='f'",
        [json!({"answers":[{"option_ids":["approve"]}]}).to_string()],
    )?;
    assert!(check("different"));
    assert!(present(&db, "f")?);
    db.execute(
        "UPDATE bot_items SET answer=?,pending=0 WHERE flow='f' AND pending",
        [json!({"answers":[{"option_ids":["approve"]}]}).to_string()],
    )?;
    assert!(!check("different"));
    assert!(check("different"));
    Ok(())
}
