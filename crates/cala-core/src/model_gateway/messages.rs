//! Anthropic Messages on the client side, Responses on the provider side.
use super::*;
use futures_util::{stream, TryStreamExt};
use std::{collections::HashMap, io};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::io::StreamReader;

fn content(value: &Value, assistant: bool) -> Result<Value> {
    let kind = if assistant {
        "output_text"
    } else {
        "input_text"
    };
    if let Some(s) = value.as_str() {
        return Ok(json!([{"type":kind,"text":s}]));
    }
    let mut out = vec![];
    for b in value.as_array().context("Invalid content blocks")? {
        match b["type"].as_str() {
            Some("text") => out.push(json!({"type":kind,"text":b["text"]})),
            Some("image") if !assistant => {
                let s = &b["source"];
                let url = match s["type"].as_str() {
                    Some("url") => s["url"].as_str().context("Missing image URL")?.into(),
                    Some("base64") => format!(
                        "data:{};base64,{}",
                        s["media_type"].as_str().context("Missing image type")?,
                        s["data"].as_str().context("Missing image data")?
                    ),
                    _ => anyhow::bail!("Unsupported image source"),
                };
                out.push(json!({"type":"input_image","image_url":url}));
            }
            other => anyhow::bail!("Unsupported Messages content: {other:?}"),
        }
    }
    Ok(json!(out))
}

pub(super) fn request(v: &Value, model: &str) -> Result<Value> {
    let mut input = vec![];
    if !v["system"].is_null() {
        input.push(json!({"role":"developer","content":content(&v["system"],false)?}));
    }
    for msg in v["messages"].as_array().context("Missing messages")? {
        let role = msg["role"].as_str().context("Missing role")?;
        ensure!(matches!(role, "user" | "assistant"), "Unsupported role");
        let blocks = &msg["content"];
        if blocks.is_string() {
            input.push(json!({"role":role,"content":content(blocks,role=="assistant")?}));
            continue;
        }
        for b in blocks.as_array().context("Invalid message content")? {
            match b["type"].as_str() {
                Some("tool_use")=>input.push(json!({"type":"function_call","call_id":b["id"],"name":b["name"],"arguments":b["input"].to_string()})),
                Some("tool_result")=>{
                    let result=if b["content"].is_string(){b["content"].clone()} else {content(&b["content"],false)?};
                    let output=if b["is_error"]==true {json!(format!("Tool error: {result}"))}else{result};
                    input.push(json!({"type":"function_call_output","call_id":b["tool_use_id"],"output":output}));
                }
                _=>input.push(json!({"role":role,"content":content(&json!([b]),role=="assistant")?})),
            }
        }
    }
    let mut req = json!({"model":model,"input":input,"stream":true,"store":false});
    if let Some(tools) = v["tools"].as_array() {
        let mut funcs = vec![];
        for t in tools {
            ensure!(t["input_schema"].is_object(), "Unsupported hosted tool");
            funcs.push(json!({"type":"function","name":t["name"],"description":t["description"].as_str().unwrap_or(""),"parameters":t["input_schema"]}));
        }
        req["tools"] = json!(funcs);
    }
    if let Some(c) = v["tool_choice"]["type"].as_str() {
        req["tool_choice"] = match c {
            "any" => json!("required"),
            "auto" | "none" => json!(c),
            "tool" => json!({"type":"function","name":v["tool_choice"]["name"]}),
            _ => anyhow::bail!("Unsupported tool choice"),
        };
    }
    if let Some(disable) = v["tool_choice"]["disable_parallel_tool_use"].as_bool() {
        req["parallel_tool_calls"] = json!(!disable);
    }
    if v["max_tokens"].is_number() {
        req["max_output_tokens"] = v["max_tokens"].clone();
    }
    Ok(req)
}

#[derive(Default)]
struct Events {
    next: usize,
    blocks: HashMap<(u64, u64), usize>,
    tool: bool,
    ended: bool,
}
impl Events {
    fn event(&mut self, v: &Value, model: &str) -> Result<Vec<Value>> {
        let mut events = vec![];
        let key = (
            v["output_index"].as_u64().unwrap_or(0),
            v["content_index"].as_u64().unwrap_or(0),
        );
        let kind = v["type"].as_str().context("Missing event type")?;
        match kind {
            "response.created"=> events.push(json!({"type":"message_start","message":{"id":v["response"]["id"],"type":"message","role":"assistant","model":model,"content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":0,"output_tokens":0}}})),
            "response.output_item.added" if v["item"]["type"]=="function_call"=>{
                self.tool=true;self.blocks.insert(key,self.next);
                events.push(json!({"type":"content_block_start","index":self.next,"content_block":{"type":"tool_use","id":v["item"]["call_id"],"name":v["item"]["name"],"input":{}}}));self.next+=1;
            }
            "response.content_part.added" if v["part"]["type"]=="output_text"=>{
                self.blocks.insert(key,self.next);events.push(json!({"type":"content_block_start","index":self.next,"content_block":{"type":"text","text":""}}));self.next+=1;
            }
            "response.output_text.delta"|"response.function_call_arguments.delta"=>{
                let index=self.blocks.get(&key).context("Missing streamed content block")?;
                let delta=if kind=="response.output_text.delta"{json!({"type":"text_delta","text":v["delta"]})}else{json!({"type":"input_json_delta","partial_json":v["delta"]})};
                events.push(json!({"type":"content_block_delta","index":index,"delta":delta}));
            }
            "response.content_part.done"|"response.output_item.done"=>{
                if let Some(index)=self.blocks.remove(&key){events.push(json!({"type":"content_block_stop","index":index}));}
            }
            "response.completed"|"response.incomplete"=>{
                ensure!(self.blocks.is_empty(),"Unclosed streamed content block");
                let reason=if kind=="response.incomplete"{"max_tokens"}else if self.tool{"tool_use"}else{"end_turn"};
                let usage=&v["response"]["usage"];
                events.push(json!({"type":"message_delta","delta":{"stop_reason":reason,"stop_sequence":null},"usage":{"input_tokens":usage["input_tokens"].as_u64().unwrap_or(0),"output_tokens":usage["output_tokens"].as_u64().unwrap_or(0)}}));
                events.push(json!({"type":"message_stop"}));self.ended=true;
            }
            "error"|"response.failed"=>anyhow::bail!("Responses upstream failed: {}",v["response"]["error"].as_object().map(|_|&v["response"]["error"]).unwrap_or(&v["error"])),
            _=>{}
        }
        Ok(events)
    }
}
pub(super) fn response(
    upstream: reqwest::Response,
    model: String,
    lifetime: tokio::sync::watch::Receiver<()>,
) -> Response {
    let reader = BufReader::new(StreamReader::new(
        upstream.bytes_stream().map_err(io::Error::other),
    ))
    .lines();
    let stream = stream::try_unfold(
        (reader, Events::default(), lifetime),
        move |(mut lines, mut events, mut life)| {
            let model = model.clone();
            async move {
                if events.ended {
                    return Ok(None);
                }
                let mut data = String::new();
                loop {
                    let line =
                        tokio::select! {l=lines.next_line()=>l?,_=life.changed()=>return Ok(None)};
                    let Some(line) = line else {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "Upstream ended before response.completed",
                        ));
                    };
                    if let Some(chunk) = line.strip_prefix("data:") {
                        data.push_str(chunk.trim_start());
                        data.push('\n');
                    }
                    if !line.is_empty() || data.is_empty() {
                        continue;
                    }
                    let v = serde_json::from_str(&data).map_err(io::Error::other)?;
                    data.clear();
                    let out = events.event(&v, &model).map_err(io::Error::other)?;
                    if out.is_empty() {
                        continue;
                    }
                    let bytes = out
                        .iter()
                        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
                        .collect::<String>();
                    return Ok(Some((bytes, (lines, events, life))));
                }
            }
        },
    );
    (
        [("content-type", "text/event-stream")],
        Body::from_stream(stream),
    )
        .into_response()
}

pub(super) async fn collected(response: Response) -> Result<Response> {
    use futures_util::StreamExt;
    let mut chunks = response.into_body().into_data_stream();
    let mut message = Value::Null;
    let mut blocks = vec![];
    let mut args = HashMap::<usize, String>::new();
    let mut completed = false;
    // response() emits complete SSE records in each body chunk.
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        for line in std::str::from_utf8(&chunk)?
            .lines()
            .filter_map(|l| l.strip_prefix("data: "))
        {
            let e: Value = serde_json::from_str(line)?;
            let i = e["index"].as_u64().unwrap_or(0) as usize;
            match e["type"].as_str() {
                Some("message_start") => message = e["message"].clone(),
                Some("content_block_start") => {
                    ensure!(i == blocks.len(), "Invalid content block order");
                    blocks.push(e["content_block"].clone());
                }
                Some("content_block_delta") => {
                    let block = blocks.get_mut(i).context("Unknown content block")?;
                    if let Some(text) = e["delta"]["text"].as_str() {
                        let mut s = block["text"].take().as_str().unwrap_or("").to_owned();
                        s.push_str(text);
                        block["text"] = json!(s);
                    }
                    if let Some(part) = e["delta"]["partial_json"].as_str() {
                        args.entry(i).or_default().push_str(part);
                    }
                }
                Some("content_block_stop") => {
                    if let Some(raw) = args.remove(&i) {
                        blocks[i]["input"] = serde_json::from_str(&raw)?;
                    }
                }
                Some("message_delta") => {
                    message["stop_reason"] = e["delta"]["stop_reason"].clone();
                    message["usage"] = e["usage"].clone();
                }
                Some("message_stop") => completed = true,
                _ => {}
            }
        }
    }
    ensure!(completed, "Upstream response interrupted");
    message["content"] = json!(blocks);
    Ok(axum::Json(message).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tool_result_round_trip_preserves_ids_and_executor() {
        let v = json!({"system":"be concise","messages":[{"role":"assistant","content":[{"type":"tool_use","id":"call-1","name":"read","input":{"file":"a"}}]},{"role":"user","content":[{"type":"tool_result","tool_use_id":"call-1","content":"ok"}]}],"tools":[{"name":"read","input_schema":{"type":"object"}}]});
        let r = request(&v, "gpt").unwrap();
        assert_eq!(r["input"][1]["call_id"], r["input"][2]["call_id"]);
        assert_eq!(r["input"][1]["arguments"], r#"{"file":"a"}"#);
        assert_eq!(r["input"][2]["output"], "ok");
        assert_eq!(r["tools"][0]["type"], "function");
        assert_eq!(r["input"][0]["role"], "developer");
    }
    #[test]
    fn interleaved_tool_arguments_keep_their_block_index() {
        let mut e = Events::default();
        for (i, id) in [(1, "a"), (2, "b")] {
            e.event(&json!({"type":"response.output_item.added","output_index":i,"item":{"type":"function_call","call_id":id,"name":"read"}}),"gpt").unwrap();
        }
        for (i, index) in [(2, 1), (1, 0)] {
            let v=e.event(&json!({"type":"response.function_call_arguments.delta","output_index":i,"delta":"{}"}),"gpt").unwrap();
            assert_eq!(v[0]["index"], index);
            e.event(
                &json!({"type":"response.output_item.done","output_index":i}),
                "gpt",
            )
            .unwrap();
        }
        assert_eq!(
            e.event(&json!({"type":"response.completed"}), "gpt")
                .unwrap()[0]["delta"]["stop_reason"],
            "tool_use"
        );
    }
}
