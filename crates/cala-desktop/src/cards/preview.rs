use super::*;

// A task can need attention without a pending CLI request (e.g. a manual reminder).
// Derive both lines from the same board snapshot to keep them consistent.
pub(crate) struct Attention {
    pub icon: &'static str,
    pub label: String,
    pub issue: bool,
    pub wait: Option<i64>,
}
impl Attention {
    pub fn new(t: &Value, board: &Board) -> Option<Self> {
        let a = &t["attention"];
        let (icon, label, issue) = match status(t) {
            "failed" | "interrupted" => (
                "triangle-alert",
                tr(if t.s("status") == "failed" {
                    "viewFailure"
                } else {
                    "viewInterruption"
                }),
                true,
            ),
            "needs_input" | "waiting_for_approval" => {
                let approval = t.s("status") == "waiting_for_approval";
                let label = if a.yes("manual") {
                    tr("replyLater")
                } else if a.s("kind") == "unknown" {
                    tr("pendingVerification")
                } else if !a.s("title").is_empty() {
                    a.s("title").to_owned()
                } else {
                    tr(if approval {
                        "reviewRequest"
                    } else {
                        "answerQuestion"
                    })
                };
                (
                    if approval {
                        "shield-check"
                    } else {
                        "message-circle-question-mark"
                    },
                    label,
                    false,
                )
            }
            _ => return None,
        };
        let wait = if issue {
            None
        } else {
            board.data["snapshot_at"]
                .as_i64()
                .zip(a["since"].as_i64())
                .map(|(end, start)| (end - start).max(0))
                .or_else(|| t["timing"]["waiting_ms"].as_i64())
        };
        Some(Self {
            icon,
            label,
            issue,
            wait,
        })
    }
    pub fn color(&self, c: Colors) -> Hsla {
        if self.issue { c.red } else { c.attention }
    }
    pub(super) fn line(&self, c: Colors, direct: bool, detail: Option<&Preview>) -> Div {
        let color = self.color(c);
        let title = if self.issue && !direct {
            detail.map(|d| d.text.as_str()).unwrap_or(&self.label)
        } else {
            &self.label
        };
        row()
            .w_full()
            .gap(px(if direct { 8. } else { 4. }))
            .when(direct, |v| v.child(icon(self.icon, 15., color)))
            .when(!direct, |v| v.pl(px(22.)))
            .child(
                div()
                    .text_color(color)
                    .text_size(px(12.))
                    .min_w_0()
                    .line_height(px(if direct { 15. } else { 17.4 }))
                    .when(direct, |v| v.flex_1().font_weight(FontWeight::SEMIBOLD))
                    // The macOS system font can narrow a full-width CJK
                    // punctuation mark. Use its native advance for wrapping.
                    .when(
                        cfg!(target_os = "macos")
                            && title.chars().any(
                                |ch| matches!(ch, '\u{3000}'..='\u{303f}'|'\u{ff01}'..='\u{ff60}'),
                            ),
                        |v| v.font_family(cjk_family()),
                    )
                    .when(!direct, |v| v.line_clamp(2).text_ellipsis())
                    .when(cfg!(target_os = "linux") && contains_han(title), |v| {
                        v.relative().bottom(px(2.))
                    })
                    .child(title.to_owned()),
            )
            .children(self.wait.map(|ms| {
                label(duration(ms), 11., color)
                    .line_height(px(15.))
                    .font_features(tabular_numbers())
                    .flex_none()
                    .id("wait-duration")
                    .when(direct, |v| {
                        v.tooltip(|w, cx| {
                            gpui_component::tooltip::Tooltip::new(tr("waitDuration")).build(w, cx)
                        })
                    })
            }))
            .child(icon("arrow-right", if direct { 14. } else { 13. }, color))
    }
}

#[derive(Debug)]
pub(super) struct Preview {
    pub text: String,
    verb: Option<&'static str>,
    symbol: Option<&'static str>,
    mono: bool,
    muted: bool,
    live_tool: bool,
    tail: bool,
}
fn quota_time(at: i64) -> Option<String> {
    use chrono::{DateTime, Local, Timelike};
    let time = DateTime::from_timestamp_millis(at)?.with_timezone(&Local);
    let am = time.hour() < 12;
    let pattern = match &*gpui_component::locale() {
        "zh-TW" => {
            if am {
                "上午%I:%M"
            } else {
                "下午%I:%M"
            }
        }
        "ko" => {
            if am {
                "오전 %I:%M"
            } else {
                "오후 %I:%M"
            }
        }
        "en" => "%I:%M %p",
        _ => "%H:%M",
    };
    Some(time.format(pattern).to_string())
}
impl Preview {
    pub fn new(t: &Value, action: Option<&str>) -> Option<Self> {
        let p = &t["preview"];
        let kind = p.s("kind");
        let text = p.s("text").trim();
        let op = p.s("action");
        let working = matches!(status(t), "running" | "starting");
        let mut out = Self {
            text: String::new(),
            verb: None,
            symbol: None,
            mono: false,
            muted: false,
            live_tool: false,
            tail: false,
        };
        if working && (text.is_empty() || matches!(kind, "prompt" | "status")) {
            out.muted = true;
            out.text = if text.is_empty()
                && t.s("status") == "completed"
                && t["attention"].s("kind") == "checking"
            {
                tr("checkingReply")
            } else if kind == "status" {
                match op {
                    "quota_wait" => p["at"]
                        .as_i64()
                        .filter(|at| *at != 0)
                        .and_then(quota_time)
                        .map_or_else(|| tr("waiting"), |s| tr("quotaWait").replace("{time}", &s)),
                    "retrying" => format!("{} {text}", tr("retry")).trim_end().to_owned(),
                    _ if !text.is_empty() => text.to_owned(),
                    _ => tr("thinking"),
                }
            } else {
                tr("thinking")
            };
            return Some(out);
        }
        if text.is_empty() {
            return None;
        }
        match status(t) {
            "completed"
            | "running"
            | "starting"
            | "needs_input"
            | "waiting_for_approval"
            | "failed"
            | "interrupted" => {
                if matches!(kind, "status" | "prompt") {
                    return None;
                }
            }
            _ if kind == "prompt" => out.muted = true,
            _ => return None,
        }
        if matches!(status(t), "needs_input" | "waiting_for_approval")
            && let Some(a) = action
        {
            let a = a.trim().to_lowercase();
            let b = text.to_lowercase();
            if !a.is_empty() && (a.contains(&b) || b.contains(&a)) {
                return None;
            }
        }
        out.text = if text.contains(['\n', '\t', '\r']) || text.contains("  ") {
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            text.to_owned()
        };
        out.tail = working && kind == "text";
        if kind == "plan" {
            out.symbol = Some("list-todo")
        }
        if kind == "tool" {
            out.live_tool = working;
            let (symbol, verb, mono) = match op {
                "run" => ("terminal", Some("toolRun"), true),
                "edit" => ("file-pen", Some("edit"), true),
                "read" => ("file-text", Some("toolRead"), true),
                "list" => ("folder-open", Some("toolList"), true),
                "search" => ("search", Some("search"), false),
                _ => ("wrench", None, false),
            };
            out.symbol = Some(symbol);
            out.verb = verb;
            out.mono = mono;
        }
        Some(out)
    }
    pub fn plain(&self) -> String {
        match self.verb {
            Some(key) => format!("{} {}", tr(key), self.text),
            None => self.text.clone(),
        }
    }
    pub fn render(self, c: Colors, compact: bool, issue: bool, indent: f32) -> Stateful<Div> {
        self.render_line(c, compact, issue, indent, px(17.4))
    }
    pub fn render_line(
        self,
        c: Colors,
        compact: bool,
        issue: bool,
        indent: f32,
        leading: Pixels,
    ) -> Stateful<Div> {
        let color = if issue {
            c.sub.blend(c.red.opacity(0.82))
        } else if self.live_tool {
            c.text
                .blend(c.work.opacity(if c.dark { 0.62 } else { 0.72 }))
        } else if self.muted {
            c.muted
        } else {
            c.sub
        };
        let full = self.plain();
        let body = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_size(px(12.))
            .font_weight(FontWeight(365.))
            .line_height(leading)
            .text_color(color)
            .when(!self.mono && contains_han(&full), |v| {
                if cfg!(target_os = "macos") {
                    if full.contains(|c: char| c.is_ascii_alphabetic()) {
                        v.font(prose_font())
                            .font_weight(FontWeight(365.))
                            .text_size(px(11.95))
                            .when(!compact && !self.tail, |v| v.pr(px(2.)))
                            .relative()
                            .bottom(px(0.5))
                    } else {
                        v.font_family(cjk_family())
                    }
                } else {
                    v.relative().bottom(px(1.))
                }
            })
            .when(self.mono, |v| v.font_family(MONO).text_size(px(11.28)));
        let body = if compact {
            body.truncate().child(full.clone())
        } else if self.tail {
            // Preserve the newest two lines while streaming, then show the
            // start of the final response after completion.
            body.flex()
                .flex_col()
                .justify_end()
                .max_h(leading * 2.)
                .child(div().flex_none().w_full().child(full.clone()))
        } else {
            body.line_clamp(2).text_ellipsis().child(full.clone())
        };
        row()
            .id("task-preview")
            .min_h(leading)
            .items_start()
            .w_full()
            .gap(px(4.))
            .pl(px(indent))
            .children(self.symbol.map(|sym| {
                icon(sym, 12., if self.live_tool { c.work } else { c.muted }).mt(px(if compact {
                    2.5
                } else {
                    4.
                }))
            }))
            .child(body)
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(full.clone()).build(w, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn card_distinguishes_latest_progress_review_and_result() {
        let mut task = json!({"status":"running","preview":{"kind":"text","text":" 核对\n进度 "}});
        assert!(Preview::new(&task, None).unwrap().tail);
        task["status"] = json!("completed");
        let result = Preview::new(&task, None).unwrap();
        assert!(!result.tail);
        assert_eq!(result.plain(), "核对 进度");
        task["attention"] = json!({"kind":"checking"});
        task["preview"] = Value::Null;
        assert_eq!(
            Preview::new(&task, None).unwrap().plain(),
            tr("checkingReply")
        );
        task["attention"] = Value::Null;
        task["preview"] = json!({"kind":"status","action":"starting","text":"old"});
        assert!(Preview::new(&task, None).is_none());
        task["status"] = json!("running");
        task["preview"] = json!({"kind":"tool","action":"run","text":"cargo test"});
        let tool = Preview::new(&task, None).unwrap();
        assert!(tool.live_tool && tool.mono);
        assert_eq!(tool.plain(), format!("{} cargo test", tr("toolRun")));
    }
    #[test]
    fn reminder_uses_attention_time_and_avoids_repeating_the_question() {
        let mut board = Board::default();
        board.data = json!({"snapshot_at":5200});
        let mut task = json!({"status":"completed","attention":{"kind":"reply","title":"确认 Deploy?","since":2500},"preview":{"kind":"text","text":"deploy?"}});
        let alert = Attention::new(&task, &board).unwrap();
        assert_eq!(alert.wait, Some(2700));
        assert!(Preview::new(&task, Some(&alert.label)).is_none());
        task["attention"]["manual"] = json!(true);
        assert_eq!(
            Attention::new(&task, &board).unwrap().label,
            tr("replyLater")
        );
        task["status"] = json!("failed");
        task["attention"] = json!({"kind":"issue"});
        assert!(Attention::new(&task, &board).unwrap().issue);
        task["attention"]["dismissed"] = json!(true);
        assert!(Attention::new(&task, &board).is_none());
    }
}
