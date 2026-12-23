//! JSON lines. Only large frames cross the async/blocking boundary.
use super::*;
use serde::Deserialize;
use std::io::{Cursor, Read};

const CHUNK: usize = 64 * 1024;

struct Chunks(Cursor<Vec<u8>>, mpsc::Receiver<Vec<u8>>);

impl Read for Chunks {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.position() as usize == self.0.get_ref().len() {
            let Some(next) = self.1.blocking_recv() else {
                return Ok(0);
            };
            self.0 = Cursor::new(next);
        }
        Read::read(&mut self.0, buf)
    }
}

// Older Codex versions may ignore excludeTurns. Skip nested history during
// deserialization, before it becomes a Value. Preserve unrelated notifications.
#[derive(Deserialize)]
struct Resume {
    result: Option<Opened>,
    #[serde(flatten)]
    envelope: serde_json::Map<String, Value>,
}
#[derive(Deserialize)]
struct Opened {
    thread: Thread,
    #[serde(flatten)]
    metadata: serde_json::Map<String, Value>,
}
#[derive(Deserialize)]
struct Thread {
    #[serde(rename = "turns")]
    _turns: Option<serde::de::IgnoredAny>,
    #[serde(flatten)]
    metadata: serde_json::Map<String, Value>,
}

// ACP load can replay tool outputs and images before acknowledging the request.
// Keep the session id for routing and skip the replay payload at the decoder.
#[derive(Deserialize)]
struct Replay {
    params: Option<ReplayParams>,
    #[serde(flatten)]
    envelope: serde_json::Map<String, Value>,
}
#[derive(Deserialize)]
struct ReplayParams {
    #[serde(rename = "update")]
    _update: Option<serde::de::IgnoredAny>,
    #[serde(flatten)]
    fields: serde_json::Map<String, Value>,
}

fn parse(input: impl Read, restoring: Option<Protocol>) -> serde_json::Result<Value> {
    if restoring == Some(Protocol::Codex) {
        let mut reply: Resume = serde_json::from_reader(input)?;
        if let Some(mut result) = reply.result {
            result
                .metadata
                .insert("thread".into(), Value::Object(result.thread.metadata));
            reply
                .envelope
                .insert("result".into(), Value::Object(result.metadata));
        }
        return Ok(Value::Object(reply.envelope));
    }
    if restoring == Some(Protocol::Acp) {
        let mut replay: Replay = serde_json::from_reader(input)?;
        if let Some(params) = replay.params {
            replay
                .envelope
                .insert("params".into(), Value::Object(params.fields));
        }
        return Ok(Value::Object(replay.envelope));
    }
    serde_json::from_reader(input)
}

pub(super) async fn read(
    mut output: impl tokio::io::AsyncBufRead + Unpin,
    protocol: Protocol,
    loading: &Mutex<Option<(u64, String)>>,
) -> Result<Value> {
    let mut chunk = Vec::new();
    let n = (&mut output)
        .take(CHUNK as u64)
        .read_until(b'\n', &mut chunk)
        .await?;
    if n == 0 {
        bail!("Agent process closed stdout");
    }
    if n < CHUNK || chunk.last() == Some(&b'\n') {
        return serde_json::from_slice(&chunk).context("Invalid Agent JSON");
    }
    let restoring = loading.lock().unwrap().as_ref().map(|_| protocol);
    let (tx, rx) = mpsc::channel(1);
    let parser = tokio::task::spawn_blocking(move || {
        parse(
            std::io::BufReader::new(Chunks(Cursor::new(chunk), rx)),
            restoring,
        )
    });
    loop {
        let mut chunk = Vec::with_capacity(CHUNK);
        let n = (&mut output)
            .take(CHUNK as u64)
            .read_until(b'\n', &mut chunk)
            .await?;
        let end = n < CHUNK || chunk.last() == Some(&b'\n');
        if n == 0 || tx.send(chunk).await.is_err() || end {
            break;
        }
    }
    drop(tx);
    parser.await?.context("Invalid Agent JSON")
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn large_frames_preserve_the_next_line() {
        for size in [
            (4 * 1024 * 1024) - 1,
            (4 * 1024 * 1024),
            (4 * 1024 * 1024) + 1,
            (4 * 1024 * 1024) * 2 + 7,
        ] {
            let body = "x".repeat(size - 3);
            let input = format!("\"{body}\"\n{{\"id\":2}}\n");
            let mut reader = input.as_bytes();
            assert_eq!(
                read(&mut reader, Protocol::Claude, &Mutex::new(None))
                    .await
                    .unwrap()
                    .as_str(),
                Some(body.as_str())
            );
            assert_eq!(
                read(&mut reader, Protocol::Claude, &Mutex::new(None))
                    .await
                    .unwrap()["id"],
                2
            );
        }
    }

    #[tokio::test]
    async fn skips_replay_but_keeps_metadata() {
        let loading = Mutex::new(Some((42, "t".to_owned())));
        let data = "y".repeat(CHUNK * 5);
        let reply =
            json!({"id":42,"result":{"thread":{"id":"t","turns":[data]},"model":"m"}}).to_string();
        let value = read(reply.as_bytes(), Protocol::Codex, &loading)
            .await
            .unwrap();
        assert_eq!(
            value,
            json!({"id":42,"result":{"thread":{"id":"t"},"model":"m"}})
        );
        let replay =
            json!({"method":"session/update","params":{"sessionId":"t","update":{"data":data}}})
                .to_string();
        let value = read(replay.as_bytes(), Protocol::Acp, &loading)
            .await
            .unwrap();
        assert_eq!(
            value,
            json!({"method":"session/update","params":{"sessionId":"t"}})
        );
    }
}
