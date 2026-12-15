//! Built-in resolver for linked GitHub sources. No separate catalog entry.
use crate::radar::github::{rate_limit, repository, token};
use anyhow::Result;
use futures_util::future::join_all;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::process::Command;

pub(super) const ORIGIN: &str = "https://github.com";

pub(super) fn target(url: &url::Url) -> Option<Value> {
    let mut path = url.path_segments()?;
    let repo = repository(&format!("{}/{}", path.next()?, path.next()?))?;
    let kind = match path.next()? {
        "pull" => "pulls",
        "issues" => "issues",
        _ => return None,
    };
    let number = path.next()?.parse::<i32>().ok()?;
    (number > 0).then(|| json!({"repo":repo,"kind":kind,"number":number}))
}

fn query(inputs: &[Value]) -> String {
    let mut query = String::from("query {");
    for (i, input) in inputs.iter().enumerate() {
        let (owner, repo) = input["repo"].as_str().unwrap().split_once('/').unwrap();
        let number = &input["number"];
        query.push_str(&format!(
            r#"r{i}:repository(owner:"{owner}",name:"{repo}"){{
            item:issueOrPullRequest(number:{number}){{__typename
                ... on Issue{{title state}}
                ... on PullRequest{{title state isDraft reviewDecision
                    commits(last:1){{nodes{{commit{{statusCheckRollup{{state}}}}}}}}
                }}
            }}
        }}"#
        ));
    }
    query.push('}');
    query
}

fn item(input: &Value, node: &Value) -> Value {
    let pr = node["__typename"] == "PullRequest"
        || node["pull_request"].is_object()
        || node["merged"].is_boolean();
    let checks = node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"].as_str();
    let review = node["reviewDecision"].as_str();
    let (text, tone) = match node["state"].as_str() {
        Some("MERGED") => ("Merged", "positive"),
        Some("closed")
            if node["merged"] == true || node["pull_request"]["merged_at"].is_string() =>
        {
            ("Merged", "positive")
        }
        Some("CLOSED" | "closed") => ("Closed", "neutral"),
        Some("OPEN" | "open") => match (checks, review) {
            (Some("FAILURE" | "ERROR"), _) => ("Checks failed", "danger"),
            (_, Some("CHANGES_REQUESTED")) => ("Changes requested", "warning"),
            _ if node["isDraft"] == true || node["draft"] == true => ("Draft", "neutral"),
            (Some("PENDING" | "EXPECTED"), _) => ("Checks pending", "info"),
            (_, Some("APPROVED")) => ("Approved", "positive"),
            (_, Some("REVIEW_REQUIRED")) => ("Review required", "info"),
            (Some("SUCCESS"), _) => ("Checks passed", "positive"),
            _ => ("Open", "info"),
        },
        _ => return json!({"error":"unavailable","retry_after_s":300}),
    };
    let label = format!("{} #{}", if pr { "PR" } else { "Issue" }, input["number"]);
    let detail = format!(
        "{} · {}",
        input["repo"].as_str().unwrap(),
        node["title"].as_str().unwrap_or_default()
    );
    json!({"items":[{"label":label,"text":text,"tone":tone,"detail":detail}]})
}

fn response_error(response: &reqwest::Response) -> Option<Value> {
    if let Some(reset) = rate_limit(response) {
        return Some(
            json!({"error":"rate_limited","retry_after_s":reset-chrono::Utc::now().timestamp()}),
        );
    }
    match response.status().as_u16() {
        401 | 403 => Some(json!({"error":"auth"})),
        404 => Some(json!({"error":"unavailable","retry_after_s":300})),
        _ => None,
    }
}

async fn public_item(client: &Client, input: &Value) -> Result<Value> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/{}",
        input["repo"].as_str().unwrap(),
        input["kind"].as_str().unwrap(),
        input["number"]
    );
    let response = client.get(url).send().await?;
    if let Some(error) = response_error(&response) {
        return Ok(error);
    }
    Ok(item(input, &response.error_for_status()?.json().await?))
}

async fn public_items(client: &Client, inputs: &[Value]) -> Result<Vec<Value>> {
    // Three waves at most within the runner's 30s deadline.
    let mut rows = Vec::new();
    for batch in inputs.chunks(7) {
        let results = join_all(batch.iter().map(|input| public_item(client, input))).await;
        rows.extend(
            results
                .into_iter()
                .map(|result| result.unwrap_or_else(|_| json!({"error":"temporary"}))),
        );
        if let Some(error) = rows.iter().find(|row| row["error"] == "rate_limited") {
            rows.resize(inputs.len(), error.clone());
            break;
        }
    }
    Ok(rows)
}

pub(super) async fn resolve(inputs: &[Value]) -> Result<Vec<Value>> {
    let client = Client::builder()
        .user_agent("Cala/0.1")
        .timeout(Duration::from_secs(8))
        .build()?;
    let query = query(inputs);
    let body: Value = if let Some(token) = token() {
        let response = client
            .post("https://api.github.com/graphql")
            .bearer_auth(token)
            .json(&json!({"query":query}))
            .send()
            .await?;
        if let Some(error) = response_error(&response) {
            return Ok(vec![error; inputs.len()]);
        }
        response.error_for_status()?.json().await?
    } else {
        // Let gh use its own login without extracting credentials. Public links
        // also work on a machine with no GitHub CLI or account.
        let output = Command::new("gh")
            .args(["api", "graphql", "--hostname", "github.com", "-f"])
            .arg(format!("query={query}"))
            .kill_on_drop(true)
            .output()
            .await;
        match output {
            Ok(out) if !out.stdout.is_empty() => serde_json::from_slice(&out.stdout)?,
            _ => {
                return public_items(&client, inputs).await;
            }
        }
    };
    let limited = body["errors"]
        .as_array()
        .is_some_and(|errors| errors.iter().any(|error| error["type"] == "RATE_LIMITED"));
    Ok(inputs
        .iter()
        .enumerate()
        .map(|(i, input)| {
            let node = &body["data"][format!("r{i}")]["item"];
            if node.is_null() && limited {
                json!({"error":"rate_limited","retry_after_s":300})
            } else {
                item(input, node)
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_extensions::runner::Manifest;

    #[test]
    fn only_github_targets_are_queried_and_comments_share_a_cache_key() {
        let manifest = Manifest::github();
        let parse = |url: &str| manifest.source(&json!({"open_url": url}));
        let pr = parse("https://github.com/Org/Repo/pull/42/files?diff=split#comment").unwrap();
        assert_eq!(pr, parse("https://github.com/org/repo/pull/42").unwrap());
        let issue = parse("https://github.com/org/repo/issues/7#issuecomment-9").unwrap();
        assert_eq!(issue["kind"], "issues");
        let query = query(&[pr, issue]);
        assert!(query.contains("number:42") && query.contains("number:7"));
        assert!(!query.contains("comment") && !query.contains("diff"));
        for invalid in [
            "https://github.com/org/repo",
            "https://github.com/org/repo/issues/new",
            "https://github.com/org/repo/pull/0",
            "https://github.com/org/repo/actions/1",
            "https://github.com.example.org/org/repo/pull/1",
            "https://gitlab.com/org/repo/issues/1",
        ] {
            assert_eq!(parse(invalid), None);
        }
    }

    #[test]
    fn pull_request_shows_one_actionable_status() {
        let input = json!({"repo":"org/repo","number":22});
        let mut pr = json!({"__typename":"PullRequest","state":"OPEN","title":"Fix",
            "isDraft":true,"reviewDecision":"CHANGES_REQUESTED",
            "commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE"}}}]}});
        let status = |node: &Value| item(&input, node)["items"][0]["text"].clone();
        assert_eq!(status(&pr), "Checks failed");
        pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"] = json!("PENDING");
        assert_eq!(status(&pr), "Changes requested");
        pr["reviewDecision"] = json!("APPROVED");
        assert_eq!(status(&pr), "Draft");
        pr["isDraft"] = json!(false);
        assert_eq!(status(&pr), "Checks pending");
        pr["commits"] = Value::Null;
        assert_eq!(status(&pr), "Approved");
        pr["state"] = json!("MERGED");
        assert_eq!(status(&pr), "Merged");
        pr["state"] = json!("CLOSED");
        assert_eq!(status(&pr), "Closed");
    }

    #[test]
    fn public_api_does_not_guess_review_or_checks() {
        let input = json!({"repo":"org/repo","number":3});
        let row = |node: Value| item(&input, &node)["items"][0].clone();
        assert_eq!(
            row(json!({"state":"open","title":"Fix"}))["label"],
            "Issue #3"
        );
        assert_eq!(row(json!({"state":"open","merged":false}))["text"], "Open");
        let merged = row(json!({"state":"closed","merged":true}));
        assert_eq!(merged["label"], "PR #3");
        assert_eq!(merged["text"], "Merged");
        assert_eq!(item(&input, &Value::Null)["error"], "unavailable");
    }

    #[tokio::test]
    #[ignore = "requires public GitHub access"]
    async fn public_github_without_credentials() {
        let client = Client::builder()
            .user_agent("Cala/0.1")
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap();
        let rows = public_items(
            &client,
            &[
                json!({"repo":"cli/cli","kind":"pulls","number":1}),
                json!({"repo":"cli/cli","kind":"issues","number":15353}),
            ],
        )
        .await
        .unwrap();
        assert_eq!(rows[0]["items"][0]["text"], "Merged", "{rows:?}");
        assert_eq!(rows[1]["items"][0]["label"], "Issue #15353", "{rows:?}");
    }
}
