use anyhow::{ensure, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use reqwest::Client;
use serde::Deserialize;

pub(crate) fn repository(input: &str) -> Option<String> {
    let path = input
        .strip_prefix("https://github.com/")
        .unwrap_or(input)
        .trim_end_matches('/');
    let (owner, repo) = path.split_once('/')?;
    if owner.is_empty()
        || !owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || matches!(repo, "" | "." | "..")
        || !repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    {
        return None;
    }
    Some(format!("{owner}/{repo}").to_ascii_lowercase())
}

#[derive(Debug)]
pub(super) struct RateLimit(pub i64);

impl std::fmt::Display for RateLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GitHub rate limit reached; will retry automatically")
    }
}
impl std::error::Error for RateLimit {}

#[derive(Deserialize)]
struct Entry {
    id: u64,
    created_at: DateTime<Utc>,
    html_url: String,
    title: Option<String>,
    body: Option<String>,
}

type Item = (String, String, Option<String>);

pub(crate) fn token() -> Option<String> {
    ["GH_TOKEN", "GITHUB_TOKEN"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
}

// Each saved window drains issue/PR openings, then conversation comments.
pub(super) async fn poll(
    client: &Client,
    repo: &str,
    since: i64,
    end: i64,
    cursor: Option<&str>,
) -> Result<(Vec<Item>, Option<String>)> {
    let (feed, page) = cursor
        .unwrap_or("issues:1")
        .split_once(':')
        .context("Invalid GitHub cursor")?;
    ensure!(matches!(feed, "issues" | "comments"), "Invalid GitHub feed");
    let page: u32 = page.parse()?;
    let since_iso = DateTime::from_timestamp(since, 0)
        .context("Invalid GitHub timestamp")?
        .to_rfc3339_opts(SecondsFormat::Secs, true);
    let url = format!(
        "https://api.github.com/repos/{repo}/issues{}",
        if feed == "comments" { "/comments" } else { "" }
    );
    let mut url = url::Url::parse(&url)?;
    url.query_pairs_mut().extend_pairs([
        ("sort", "created"),
        ("direction", "asc"),
        ("since", &since_iso),
        ("per_page", "100"),
        ("page", &page.to_string()),
    ]);
    if feed == "issues" {
        url.query_pairs_mut().append_pair("state", "all");
    }
    let mut request = client
        .get(url)
        .header("Accept", "application/vnd.github+json");
    if let Some(token) = token() {
        request = request.bearer_auth(token);
    }
    let response = request.send().await?;
    if let Some(retry) = rate_limit(&response) {
        return Err(RateLimit(retry).into());
    }
    let rows: Vec<Entry> = response.error_for_status()?.json().await?;
    Ok(batch(rows, feed, page, since, end))
}

pub(crate) fn rate_limit(response: &reqwest::Response) -> Option<i64> {
    let headers = response.headers();
    let header = |name| headers.get(name).and_then(|v| v.to_str().ok());
    if matches!(response.status().as_u16(), 403 | 429) {
        let now = Utc::now().timestamp();
        let delay = header("retry-after").and_then(|v| v.parse::<i64>().ok());
        let exhausted = header("x-ratelimit-remaining") == Some("0");
        if delay.is_some() || exhausted || response.status().as_u16() == 429 {
            let retry = delay
                .map(|s| now.saturating_add(s))
                .or_else(|| header("x-ratelimit-reset").and_then(|v| v.parse().ok()))
                .unwrap_or(now + 120);
            return Some(retry.max(now + 1));
        }
    }
    None
}

fn batch(
    rows: Vec<Entry>,
    feed: &str,
    page: u32,
    since: i64,
    end: i64,
) -> (Vec<Item>, Option<String>) {
    let more = rows.len() == 100 && rows.last().is_some_and(|r| r.created_at.timestamp() <= end);
    let next = if more {
        Some(format!("{feed}:{}", page + 1))
    } else if feed == "issues" {
        Some("comments:1".into())
    } else {
        None
    };
    let items = rows
        .into_iter()
        .filter(|r| r.created_at.timestamp() > since && r.created_at.timestamp() <= end)
        .map(|r| {
            let body = r.body.unwrap_or_default();
            let text = match r.title {
                Some(title) => format!("{title}\n{body}"),
                None => body,
            };
            (format!("{feed}:{}", r.id), text, Some(r.html_url))
        })
        .collect();
    (items, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_and_pages_keep_openings_and_comments_distinct() {
        let entry = |t| Entry {
            id: 7,
            created_at: DateTime::from_timestamp(t, 0).unwrap(),
            html_url: "link".into(),
            title: None,
            body: Some("feedback".into()),
        };
        let (items, next) = batch(vec![entry(10), entry(11), entry(12)], "issues", 1, 10, 11);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "issues:7");
        assert_eq!(next.as_deref(), Some("comments:1"));
        let (comments, next) = batch((0..100).map(|_| entry(11)).collect(), "comments", 1, 10, 11);
        assert_eq!(comments[0].0, "comments:7");
        assert_eq!(next.as_deref(), Some("comments:2"));
        assert_eq!(
            batch(vec![entry(12)], "comments", 2, 10, 11),
            (vec![], None)
        );
    }
}
