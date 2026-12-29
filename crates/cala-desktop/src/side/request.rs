use super::{Turn, Value, json};

// Match Core's DefaultBodyLimit. Keep the draft intact if it cannot fit
// even on its own. The visible history remains independent of this request.
pub(super) fn body(prompt: &str, turns: &[Turn]) -> Option<Value> {
    const LIMIT: usize = 128 * 1024;
    if prompt.len() > LIMIT {
        return None;
    }
    let mut body = json!({"prompt":prompt, "history":[]});
    let mut bytes = serde_json::to_vec(&body).ok()?;
    let mut remaining = LIMIT.checked_sub(bytes.len())?;
    let mut history = Vec::new();
    for turn in turns.iter().rev() {
        // Avoid encoding a huge reply that cannot fit even without escaping.
        if turn.question.len() + turn.answer.len() > remaining {
            break;
        }
        let pair = [&turn.question, &turn.answer];
        bytes.clear();
        serde_json::to_writer(&mut bytes, &pair).ok()?;
        let cost = bytes.len() + usize::from(!history.is_empty()); // comma between pairs
        if cost > remaining {
            break;
        }
        remaining -= cost;
        history.push(pair);
    }
    history.reverse();
    body["history"] = json!(history);
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        prompt: String,
        copies: Option<usize>,
        answers: Vec<Answers>,
        keep: usize,
        bytes: Option<usize>,
    }
    #[derive(Deserialize)]
    struct Answers {
        text: String,
        repeat: usize,
        count: usize,
    }

    #[test]
    fn desktop_side_requests_preserve_whole_recent_turns_on_retry() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../../scripts/desktop/side-cases.json"))
                .unwrap();
        for case in cases {
            let prompt = case.prompt.repeat(case.copies.unwrap_or(1));
            let mut turns = Vec::new();
            for block in case.answers {
                for _ in 0..block.count {
                    turns.push(Turn {
                        question: format!("第{}问", turns.len() + 1),
                        answer: block.text.repeat(block.repeat),
                        ..Default::default()
                    });
                }
            }
            let first = body(&prompt, &turns);
            assert!(first == body(&prompt, &turns), "{}", case.name);
            let bytes = first.as_ref().map(|v| serde_json::to_vec(v).unwrap().len());
            assert_eq!(bytes, case.bytes, "{}", case.name);
            if let Some(request) = first {
                let recent: Vec<_> = turns[turns.len() - case.keep..]
                    .iter()
                    .map(|t| [&t.question, &t.answer])
                    .collect();
                assert!(
                    request == json!({"prompt":prompt,"history":recent}),
                    "{}",
                    case.name
                );
            }
        }
    }
}
