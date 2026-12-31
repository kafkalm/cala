//! Live session protocol shared by Topic and Bot. The caller owns storage
//! and presentation, including how to surface an unanswered request.
use crate::agents::{interaction, Agent};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

// A new provider turn after interruption must see accepted corrections in
// submission order, including ones the provider never echoed into history.
pub(crate) fn recovery_messages(
    prompt: &str,
    steers: &mut rusqlite::Statement<'_>,
    params: impl rusqlite::Params,
) -> Result<Vec<String>> {
    let mut messages = vec![prompt.to_owned()];
    for steer in steers.query_map(params, |r| r.get::<_, String>(0))? {
        messages.push(steer?);
    }
    Ok(messages)
}

pub(crate) struct Pending {
    pub rpc_id: Value,
    pub method: String,
    pub params: Value,
}

impl Pending {
    pub fn response(&self, reply: &Value) -> Result<(Value, Value)> {
        let decoded = interaction::decode(&self.method, &self.params, reply)?;
        let result = crate::agents::response(&self.method, &self.params, &decoded)?;
        Ok((decoded, json!({"id":self.rpc_id,"result":result})))
    }
}

pub(crate) enum Event {
    Request(Pending),
    Resolved(String),
    Unsupported,
    Ignore,
    Update,
    Completed,
}

impl Agent {
    pub(crate) async fn start_turn(
        &mut self,
        data: &Path,
        prompt: &str,
        effort: Option<&str>,
    ) -> Result<Value> {
        self.request(
            "turn/start",
            json!({
                "threadId": self.thread_id(),
                "input": crate::attachments::input(data, prompt),
                "effort": effort,
            }),
        )
        .await
    }

    pub(crate) async fn interrupt_turn(&mut self, turn: &str) -> Result<Value> {
        self.request(
            "turn/interrupt",
            json!({"threadId":self.thread_id(),"turnId":turn}),
        )
        .await
    }

    pub(crate) async fn steer_turn(
        &mut self,
        data: &Path,
        turn: &str,
        prompt: &str,
    ) -> Result<Value> {
        self.request(
            "turn/steer",
            json!({
                "threadId":self.thread_id(), "expectedTurnId":turn,
                "input":crate::attachments::input(data, prompt)
            }),
        )
        .await
    }

    // Dispatch after select! so sending an RPC rejection cannot be cancelled by a queued message.
    pub(crate) async fn session_event(
        &mut self,
        frame: &Value,
        turn: Option<&str>,
        pending: &mut HashMap<String, Pending>,
    ) -> Result<Event> {
        let method = frame["method"]
            .as_str()
            .context("App-server event missing method")?;
        let p = &frame["params"];
        if let Some(id) = frame.get("id") {
            if p["threadId"] != self.thread_id() || turn.is_none() || p["turnId"].as_str() != turn {
                self.send(json!({"id":id,"error":{"code":-32602,"message":"No matching active Cala turn"}})).await?;
                return Ok(Event::Ignore);
            }
            if !interaction::supported(method, p) {
                self.send(json!({"id":id,"error":{"code":-32601,"message":"Cala does not support this server request"}})).await?;
                return Ok(Event::Unsupported);
            }
            ensure!(
                !pending.values().any(|r| r.rpc_id == *id),
                "Duplicate app-server request ID"
            );
            return Ok(Event::Request(Pending {
                rpc_id: id.clone(),
                method: method.into(),
                params: p.clone(),
            }));
        }
        if p.get("threadId").is_some_and(|id| id != self.thread_id()) {
            return Ok(Event::Ignore);
        }
        if method == "serverRequest/resolved" {
            if let Some(id) = pending
                .iter()
                .find(|(_, r)| r.rpc_id == p["requestId"])
                .map(|(id, _)| id.clone())
            {
                pending.remove(&id);
                return Ok(Event::Resolved(id));
            }
        }
        if method == "turn/completed"
            && p["threadId"] == self.thread_id()
            && turn.is_some()
            && p["turn"]["id"].as_str() == turn
        {
            ensure!(
                matches!(
                    p["turn"]["status"].as_str(),
                    Some("completed" | "failed" | "interrupted")
                ),
                "Invalid terminal turn status"
            );
            pending.clear();
            return Ok(Event::Completed);
        }
        Ok(Event::Update)
    }
}
