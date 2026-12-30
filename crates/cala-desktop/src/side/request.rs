use super::{Core, Turn, Value, json};
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::{collections::HashMap, fs, io, path::Path};

const LIMIT: usize = 128 * 1024;

pub(super) fn body(prompt: &str) -> Option<Value> {
    // Core checks both the unescaped text and the entire HTTP request.
    if prompt.len() > 100_000 {
        return None;
    }
    let body = json!({"prompt":prompt});
    (serde_json::to_vec(&body).ok()?.len() <= LIMIT).then_some(body)
}

// Keep each batch within the normal peer request limit when possible. A
// single large reply goes through intact. Offsets must survive a partial retry.
fn import(turns: &[Turn], mut send: impl FnMut(Value) -> Result<Value>) -> Result<()> {
    let mut offset = 0;
    while offset < turns.len() {
        let mut body = json!({"turns":[],"offset":offset});
        let mut bytes = serde_json::to_vec(&body)?.len();
        let mut end = offset;
        for turn in &turns[offset..] {
            bytes += serde_json::to_vec(turn)?.len() + usize::from(end > offset);
            if end > offset && bytes > LIMIT {
                break;
            }
            end += 1;
        }
        body["turns"] = json!(&turns[offset..end]);
        let reply = send(body)?;
        ensure!(reply["imported"].is_u64(), "Core · /side/history");
        offset = end;
    }
    Ok(())
}

pub(super) fn history(core: &Core, route: &str, file: &Path) -> Result<Vec<Turn>> {
    sync(file, |body| match body {
        Some(body) => core.request("POST", route, body),
        None => core.get(route),
    })
}

fn sync(file: &Path, mut request: impl FnMut(Option<Value>) -> Result<Value>) -> Result<Vec<Turn>> {
    #[derive(Deserialize)]
    struct History {
        turns: Vec<Turn>,
    }
    let legacy = match fs::read(file) {
        Ok(bytes) => Some(serde_json::from_slice::<Vec<Turn>>(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if let Some(turns) = &legacy {
        import(turns, |body| request(Some(body)))?;
    }
    let History { turns } = serde_json::from_value(request(None)?)?;
    ensure!(
        turns.iter().all(|t| !t.id.is_empty()),
        "Core · /side/history"
    );
    if let Some(legacy) = legacy {
        // An acknowledged retry may have imported zero rows. Check that even
        // repeated identical pairs are in the readback before removing the file.
        let mut saved = HashMap::new();
        for turn in &turns {
            *saved
                .entry((&turn.question, &turn.answer))
                .or_insert(0usize) += 1;
        }
        for turn in &legacy {
            let copies = saved.entry((&turn.question, &turn.answer)).or_default();
            ensure!(*copies > 0, "Core · /side/history");
            *copies -= 1;
        }
        fs::remove_file(file)?;
    }
    Ok(turns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_prompt_is_sent_with_both_core_limits() {
        assert_eq!(body("继续"), Some(json!({"prompt":"继续"})));
        assert!(body(&"x".repeat(100_000)).is_some());
        assert!(body(&"问".repeat(33_334)).is_none());
        let exact = "\n".repeat((LIMIT - 13) / 2) + "a";
        assert_eq!(
            serde_json::to_vec(&body(&exact).unwrap()).unwrap().len(),
            LIMIT
        );
        assert!(body(&(exact + "b")).is_none());
    }

    #[test]
    fn import_keeps_a_whole_oversized_turn_and_stable_offsets() {
        let small = Turn {
            question: "旧".into(),
            answer: "文".repeat(2000),
            ..Default::default()
        };
        let mut turns = vec![small.clone(); 22];
        turns.push(Turn {
            answer: "\n".repeat(LIMIT),
            ..small.clone()
        });
        turns.push(small);
        let mut batches = vec![];
        import(&turns, |body| {
            let rows = body["turns"].as_array().unwrap();
            assert!(serde_json::to_vec(&body)?.len() <= LIMIT || rows.len() == 1);
            batches.push((body["offset"].as_u64().unwrap(), rows.len()));
            Ok(json!({"imported":0}))
        })
        .unwrap();
        assert_eq!(batches, [(0, 21), (21, 1), (22, 1), (23, 1)]);
    }

    #[test]
    fn migration_waits_for_acknowledgement_and_readback_before_cleanup() {
        let file = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let original = r#"[["旧问题","旧答案"]]"#;
        fs::write(&file, original).unwrap();
        for resp in [
            json!({}),
            json!({"imported":1}),
            json!({"imported":0,"turns":[]}),
        ] {
            assert!(sync(&file, |_| Ok(resp.clone())).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
        }
        let turns = sync(&file, |body| {
            if let Some(body) = body {
                assert_eq!(body["turns"][0]["question"], "旧问题");
                Ok(json!({"imported":0}))
            } else {
                Ok(json!({"turns":[{"id":"1","question":"旧问题","answer":"旧答案"}]}))
            }
        })
        .unwrap();
        assert_eq!(turns[0].answer, "旧答案");
        assert!(!file.exists());
        assert!(sync(&file, |_| Ok(json!({"running":false}))).is_err());
    }
}
