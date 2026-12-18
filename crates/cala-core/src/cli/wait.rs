//! A submission returns immediately. Waiting is a client-side operation, so
//! cancelling the CLI never cancels work or resubmits it.
use crate::{host_path, CoreClient};
use anyhow::{bail, Context, Result};
use reqwest::Method;
use serde_json::Value;
use std::time::Duration;

fn finished(result: &Value) -> Result<bool> {
    if let Some(entries) = result["entries"].as_array() {
        return Ok(!result["decision"].is_null()
            || entries.iter().all(|e| {
                matches!(
                    e["status"].as_str(),
                    Some("completed" | "failed" | "interrupted")
                )
            }));
    }
    match result["status"].as_str() {
        Some("pending" | "running") => Ok(false),
        Some(_) => Ok(true),
        None if result["race_id"].is_string() => Ok(false),
        _ => bail!("Expected a delegation or race receipt"),
    }
}

pub async fn result(
    client: &CoreClient,
    host: Option<&str>,
    mut data: Value,
    seconds: Option<u64>,
) -> Result<Value> {
    let (poll, check) = if let Some(race) = data["race_id"].as_str() {
        (
            format!("/v1/races/{race}?summary=true"),
            format!("race get {race}"),
        )
    } else {
        let commander = data["commander_task_id"]
            .as_str()
            .context("Missing Commander ID")?;
        let request = data["request_id"]
            .as_str()
            .context("Missing assignment ID")?;
        (
            format!("/v1/tasks/{commander}/delegations/{request}"),
            format!("task result {request} --commander {commander}"),
        )
    };
    let poll = host_path(host, &poll)?;
    let command = match host {
        Some(id) => format!("cala --host {id} {check}"),
        None => format!("cala {check}"),
    };
    let future = async {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        while !finished(&data)? {
            interval.tick().await;
            data = client
                .request(Method::GET, &poll, None, None)
                .await?
                .json()
                .await?;
        }
        Ok::<_, anyhow::Error>(data)
    };
    let result = match seconds {
        Some(s) => tokio::time::timeout(Duration::from_secs(s), future)
            .await
            .with_context(|| {
                format!("Timed out after {s}s. Work continues. Check with {command}")
            })?,
        None => future.await,
    };
    result.with_context(|| format!("Unable to wait. Check with {command}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wait_includes_user_input_but_an_existing_decision_is_final() {
        assert!(!finished(&json!({"status":"running"})).unwrap());
        let mut race = json!({"entries":[{"status":"needs_input"},{"status":"completed"}]});
        assert!(!finished(&race).unwrap());
        race["decision"] = json!("original");
        assert!(finished(&race).unwrap());
        assert!(finished(&json!({"status":"failed"})).unwrap());
        assert!(finished(&json!({"state":"delivery_unknown"})).is_err());
    }
}
