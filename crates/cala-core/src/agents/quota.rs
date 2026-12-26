//! Subscription meters reported by the provider. No inference or new turn is needed.
use super::stdio::Rpc;
use crate::App;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod agy;
mod claude;
mod codex;
mod opencode;
pub(crate) use {
    agy::agy_quota,
    claude::claude_quota,
    codex::{codex_identity, codex_quota},
    opencode::opencode_quota,
};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn report(status: &str, at: Option<i64>, mut windows: Vec<Value>) -> Value {
    for window in &mut windows {
        window["remaining_percent"] =
            json!(percentage(&window["used_percent"]).map(|n| ((100.0 - n) * 10.0).round() / 10.0));
    }
    json!({"status":status,"observed_at_ms":at,"windows":windows})
}

fn seconds_ms(v: &Value) -> Option<i64> {
    v.as_i64()?.checked_mul(1000)
}

fn percentage(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| (0.0..=100.0).contains(n))
}

pub(crate) async fn subscription_quota(app: &App, provider_id: &str) -> Value {
    let Some((source, account)) = crate::subscriptions::pinned(provider_id) else {
        return report("unsupported", None, vec![]);
    };
    let timeout = match source.native {
        super::AgentKind::Codex => super::CODEX_LOOKUP_TIMEOUT,
        kind => Duration::from_secs(
            kind.adapter()
                .native_quota
                .map_or(8, |(timeout, _)| timeout),
        ),
    };
    let read = (source.quota)(app, source, account);
    tokio::time::timeout(timeout, read)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| report("unavailable", None, vec![]))
}

pub(crate) async fn profile_quota(
    kind: super::AgentKind,
    env: Vec<(String, String)>,
) -> Result<Value> {
    let Some((_, query)) = kind.adapter().native_quota else {
        return Ok(report("unsupported", None, vec![]));
    };
    query(&env).await
}

#[cfg(test)]
mod tests {
    use super::{claude::claude_windows, codex::codex_windows, opencode::go_windows, *};

    #[test]
    fn codex_prefers_bucket_map_deduplicates_default_and_keeps_zero() {
        let limits = json!({"rateLimits":{"limitId":"codex","primary":{"usedPercent":91}},
            "rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":0,"resetsAt":1700000000,"windowDurationMins":300}},
            "review":{"secondary":{"usedPercent":35,"windowDurationMins":10080}},"missing":{"primary":null}}});
        let windows = codex_windows(&limits);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0]["used_percent"], 0.0);
        assert_eq!(windows[0]["resets_at_ms"], 1_700_000_000_000_i64);
        assert!(windows[1]["resets_at_ms"].is_null());
    }

    #[test]
    fn claude_usage_reads_only_reported_windows() {
        let body = json!([{"type":"assistant","usage_report":{"rate_limits":{"limits":[
            {"kind":"session","percent":37.5,"resets_at":"2026-12-01T00:00:00Z"},
            {"kind":"weekly_all","percent":0},
            {"kind":"weekly_scoped","scope":{"model":{"display_name":"Opus"}},"percent":100},
            {"kind":"weekly_scoped","percent":40},{"kind":"session","percent":101}
        ]}}},{"type":"result","result":"Current session: 38% used"}]);
        let quota = report("available", None, claude_windows(&body).unwrap());
        let rows = quota["windows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["remaining_percent"], 62.5);
        assert_eq!(rows[0]["resets_at_ms"], 1796083200000_i64);
        assert_eq!(rows[1]["remaining_percent"], 100.0);
        assert_eq!(rows[2]["id"], "seven_day_Opus");
        assert_eq!(rows[2]["remaining_percent"], 0.0);
        let text = json!({"type":"result","result":"Current session: 13% used\nCurrent week (all models): 8% used · resets Nov 6 at 11am"});
        assert_eq!(claude_windows(&text).unwrap().len(), 2);
        assert!(claude_windows(
            &json!({"type":"result","is_error":true,"result":"Current session: 13% used"})
        )
        .is_err());
        assert!(claude_windows(&json!({"type":"rate_limit_event"})).is_err());
    }

    #[test]
    fn opencode_go_reads_only_documented_meters() {
        let windows = go_windows(
            &json!({"usage":{"monthly":{"status":"rate-limited","percent":100,"resetsAt":"2026-12-01T00:00:00Z"},"weekly":{"status":"ok","percent":0},"extra":{"percent":50}}}),
        );
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0]["used_percent"], 0.0);
        assert_eq!(windows[1]["resets_at_ms"], 1796083200000_i64);
        assert!(windows[1]["window_minutes"].is_null());
    }
}
