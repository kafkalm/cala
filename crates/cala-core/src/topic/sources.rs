//! One provenance projection shared by board snapshots, source lists and evidence.
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;

fn label(platform: &str, fallback: &str, url: Option<&str>) -> String {
    if platform == "github" {
        if let Some(url) = url.and_then(|u| url::Url::parse(u).ok()) {
            let p: Vec<_> = url.path_segments().into_iter().flatten().collect();
            if p.len() >= 4 && matches!(p[2], "issues" | "pull") {
                return format!("{} #{}", p[1], p[3]);
            }
        }
    }
    if platform == "lark" && fallback.starts_with("oc_") {
        return "Lark 群聊".into();
    }
    if platform == "feishu" && fallback.starts_with("oc_") {
        return "飞书群聊".into();
    }
    fallback.into()
}
fn item(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let key: String = r.get(0)?;
    let mut platform: String = r.get(2)?;
    // Both the connector and Radar store [platform, account, chat, message].
    if platform == "feishu" && key.starts_with('[') {
        if let Ok(parts) = serde_json::from_str::<Vec<String>>(&key) {
            if let Some(account) = parts.get(1) {
                platform = crate::connectors::feishu::brand(account).into();
            }
        }
    }
    let name: String = r.get(3)?;
    let url: Option<String> = r.get(4)?;
    let item_id: String = r.get(1)?;
    let fallback = if matches!(platform.as_str(), "feishu" | "lark") && name.starts_with("oc_") {
        let mut u = url::Url::parse(if platform == "lark" {
            "https://applink.larksuite.com/client/chat/open"
        } else {
            "https://applink.feishu.cn/client/chat/open"
        })
        .unwrap();
        u.query_pairs_mut().append_pair("openChatId", &name);
        Some(u.to_string())
    } else {
        None
    };
    Ok(
        json!({"id":key,"item_id":item_id,"platform":platform,"label":label(&platform,&name,url.as_deref()),"open_url":url.filter(|u|matches!(url::Url::parse(u).ok().map(|u|u.scheme().to_owned()).as_deref(),Some("https"|"http"))),"fallback_url":fallback,"added_at":r.get::<_,i64>(5)?,"evidence_count":r.get::<_,i64>(6)?,"manual_id":if r.get::<_,bool>(7)? { item_id.strip_prefix("link:") } else { None }}),
    )
}
const SELECT: &str = "SELECT g.target_key,i.item_id,i.platform,i.label,i.url,i.added_at,g.evidence_count,i.removable FROM topic_source_groups g JOIN topic_source_items i ON i.topic_id=g.topic_id AND i.item_id=substr(g.position,21)";

pub fn summaries(c: &Connection, board: &mut Value) -> Result<()> {
    let mut known: HashMap<String, Value> = board["topics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap().into(),
                json!({"primary":null,"target_count":0,"evidence_count":0,"platforms":[]}),
            )
        })
        .collect();
    let query = SELECT.replace("i.removable FROM", "i.removable,g.topic_id FROM");
    let mut q = c.prepare(&format!(
        "{query} WHERE g.topic_id IN (SELECT value FROM json_each(?)) ORDER BY g.position"
    ))?;
    let values = q
        .query_map(
            [serde_json::to_string(&known.keys().collect::<Vec<_>>())?],
            |r| Ok((r.get::<_, String>(8)?, item(r)?)),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (topic, v) in values {
        if let Some(s) = known.get_mut(&topic) {
            if s["primary"].is_null() {
                s["primary"] = v.clone();
            }
            s["target_count"] = json!(s["target_count"].as_u64().unwrap() + 1);
            s["evidence_count"] = json!(
                s["evidence_count"].as_u64().unwrap() + v["evidence_count"].as_u64().unwrap()
            );
            // Reuse this grouped read for extensions. The host removes the full list
            // before sending a board and retains only the compact candidates.
            if s["groups"].is_null() {
                s["groups"] = json!([]);
            }
            let platforms = s["platforms"].as_array_mut().unwrap();
            if !platforms.contains(&v["platform"]) && platforms.len() < 3 {
                platforms.push(v["platform"].clone());
            }
            s["groups"].as_array_mut().unwrap().push(v);
        }
    }
    for t in board["topics"].as_array_mut().unwrap() {
        t["source_summary"] = known.remove(t["id"].as_str().unwrap()).unwrap();
    }
    Ok(())
}
fn excerpt(c: &Connection, id: &str) -> Result<Option<String>> {
    Ok(if let Some(id) = id.strip_prefix("radar:") {
        c.query_row("SELECT body FROM radar_evidence WHERE rowid=?", [id], |r| {
            r.get(0)
        })?
    } else {
        c.query_row(
            "SELECT excerpt FROM topic_links WHERE id=?",
            [id.strip_prefix("link:").unwrap_or("")],
            |r| r.get(0),
        )?
    })
}
pub fn list(c: &Connection, topic: &str, offset: u32, target: Option<&str>) -> Result<Value> {
    c.query_row("SELECT id FROM topics WHERE id=?", [topic], |_| Ok(()))?;
    let limit = 20;
    let sql = if target.is_some() {
        "SELECT i.target_key,i.item_id,i.platform,i.label,i.url,i.added_at,1,i.removable FROM topic_source_items i WHERE i.topic_id=?1 AND i.target_key=?4 ORDER BY i.added_at,i.item_id LIMIT ?2 OFFSET ?3".into()
    } else {
        format!(
            "{SELECT} WHERE g.topic_id=?1 AND ?4 IS NULL ORDER BY g.position LIMIT ?2 OFFSET ?3"
        )
    };
    let mut q = c.prepare(&sql)?;
    let mut items = q
        .query_map(params![topic, limit + 1, offset, target], item)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = items.len() > limit;
    items.truncate(limit);
    for v in &mut items {
        v["excerpt"] = json!(excerpt(c, v["item_id"].as_str().unwrap())?);
    }
    let (count, evidence): (i64, i64) = c.query_row(
        "SELECT count(*),coalesce(sum(evidence_count),0) FROM topic_source_groups WHERE topic_id=?",
        [topic],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(
        json!({"items":items,"target_count":count,"evidence_count":evidence,"next_offset":more.then_some(offset+limit as u32)}),
    )
}
pub fn add(c: &Connection, topic: &str, input: &str, title: Option<&str>) -> Result<Value> {
    let mut u = url::Url::parse(input.trim())?;
    ensure!(
        matches!(u.scheme(), "https" | "http")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none(),
        "Use an http or https source link"
    );
    let host = u.host_str().unwrap().to_owned();
    let platform = if host == "github.com" {
        "github"
    } else if host == "applink.larksuite.com" {
        "lark"
    } else if host == "applink.feishu.cn" {
        "feishu"
    } else if host.ends_with(".slack.com") {
        "slack"
    } else {
        "link"
    };
    let query: Vec<_> = u
        .query_pairs()
        .filter(|(k, _)| !k.starts_with("utm_"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    u.set_query(None);
    if !query.is_empty() {
        u.query_pairs_mut().extend_pairs(query);
    }
    let url = u.to_string();
    if platform == "github" {
        u.set_fragment(None);
    }
    let key = format!("url:{u}");
    let fallback = match platform {
        "feishu" => "飞书消息",
        "lark" => "Lark 消息",
        "slack" => "Slack 消息",
        _ => &host,
    };
    let name = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback);
    if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM topic_source_items WHERE topic_id=? AND target_key=?)",
        params![topic, key],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(json!({"ok":true}));
    }
    let id = uuid::Uuid::new_v4().to_string();
    // Keep the user's order even when several links arrive in one millisecond.
    c.execute(
        "INSERT INTO topic_links(id,topic_id,platform,label,url,target_key,added_at)
         VALUES(?1,?2,?3,?4,?5,?6,max(cast(unixepoch('subsec')*1000 as integer),
            coalesce((SELECT max(added_at)+1 FROM topic_links WHERE topic_id=?2),0)))
         ON CONFLICT(topic_id,target_key) DO NOTHING",
        params![id, topic, platform, name, url, key],
    )?;
    Ok(json!({"ok":true}))
}
pub fn remove(c: &Connection, topic: &str, id: &str) -> Result<Value> {
    c.execute(
        "DELETE FROM topic_links WHERE topic_id=? AND id=? AND origin='manual'",
        params![topic, id],
    )?;
    Ok(json!({"ok":true}))
}

#[derive(serde::Deserialize)]
pub(crate) struct CapturedSource {
    platform: String,
    account: String,
    target: String,
    external_id: String,
    url: Option<String>,
    excerpt: String,
}
pub(crate) fn capture(c: &Connection, topic: &str, source: &CapturedSource) -> Result<()> {
    ensure!(
        matches!(source.platform.as_str(), "feishu" | "slack"),
        "Unsupported chat source"
    );
    let url = source.url.as_deref().filter(|u| {
        matches!(
            url::Url::parse(u)
                .ok()
                .map(|u| u.scheme().to_owned())
                .as_deref(),
            Some("https" | "http")
        )
    });
    let key = url.map(|u| format!("url:{u}")).unwrap_or_else(|| {
        json!([
            source.platform,
            source.account,
            source.target,
            source.external_id
        ])
        .to_string()
    });
    c.execute("INSERT INTO topic_links(id,topic_id,platform,label,url,target_key,excerpt,origin) VALUES(?,?,?,?,?,?,?,'chat')",params![uuid::Uuid::new_v4().to_string(),topic,source.platform,source.target,url,key,source.excerpt])?;
    Ok(())
}

#[cfg(test)]
#[path = "sources_tests.rs"]
mod tests;
