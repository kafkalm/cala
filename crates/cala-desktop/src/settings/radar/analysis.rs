use super::*;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Setting {
    Run(bool),
    Auto(bool),
    Restart(String),
}
impl Setting {
    fn applied(&self, data: &Value) -> bool {
        match self {
            Self::Run(v) => data["running"] == *v,
            Self::Auto(v) => data["auto_start"] == *v,
            Self::Restart(_) => false,
        }
    }
    fn request(&self) -> (&'static str, String, Value) {
        match self {
            Self::Run(on) => ("POST", if *on { "start" } else { "stop" }.into(), json!({})),
            Self::Auto(on) => ("PATCH", String::new(), json!({"auto_start":on})),
            Self::Restart(id) => (
                "POST",
                format!("restart?analysis_id={}", enc(id)),
                json!({}),
            ),
        }
    }
}
#[derive(Default)]
pub(super) struct Analysis {
    pub saving: Option<Setting>,
    pub retry: Option<Setting>,
    pub error: String,
    pub read_error: String,
    pub reading: bool,
    clock: Option<(Instant, u64)>,
}
#[derive(Debug, PartialEq)]
pub(super) enum Phase {
    Idle,
    Queued,
    Analyzing,
    Waiting,
    Restarting,
}
impl Analysis {
    pub fn phase(&self, data: &Value) -> Phase {
        if matches!(self.saving, Some(Setting::Restart(_))) {
            Phase::Restarting
        } else if data.yes("running") && !data.s("analysis_id").is_empty() {
            Phase::Analyzing
        } else if data.n("analysis_pending") == 0 {
            Phase::Idle
        } else if data.yes("running") && !data["analysis_errors"].items().is_empty() {
            Phase::Waiting
        } else {
            Phase::Queued
        }
    }
    pub fn elapsed(&self) -> Option<String> {
        let (at, ms) = self.clock?;
        let seconds = (ms + at.elapsed().as_millis() as u64) / 1000;
        Some(format!("{}:{:02}", seconds / 60, seconds % 60))
    }
    fn observe(&mut self, previous: &Value, data: &Value) -> bool {
        if previous["analysis_id"] != data["analysis_id"] || self.clock.is_none() {
            self.clock = data["analysis_elapsed_ms"]
                .as_u64()
                .map(|ms| (Instant::now(), ms));
        }
        previous.n("analysis_pending") > 0
            && (data.n("analysis_pending") < previous.n("analysis_pending")
                || (!previous.s("analysis_id").is_empty()
                    && previous["analysis_id"] != data["analysis_id"]))
    }
}
impl Cala {
    pub(in crate::settings) fn read_radar(&mut self, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        if r.project.is_empty() || r.analysis.saving.is_some() {
            return;
        }
        let route = resource("projects", &r.project, "radar?include_findings=false");
        r.analysis.reading = true;
        self.latest_job(
            "radar",
            w,
            cx,
            move |core| core.get(&route),
            |a, result, w, cx| {
                let r = &mut a.preferences.radar;
                r.analysis.reading = false;
                match result {
                    Err(e) => r.analysis.read_error = e.to_string(),
                    Ok(data) => {
                        r.analysis.read_error.clear();
                        let refresh =
                            r.analysis.observe(a.queries.get("radar"), &data) && !r.sources;
                        a.queries.insert("radar".into(), data);
                        a.targets(cx);
                        if refresh {
                            a.refresh_findings(w, cx)
                        }
                    }
                }
                cx.notify()
            },
        )
    }
    fn refresh_findings(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load_feedback(0, true, w, cx);
        self.load_feedback(1, true, w, cx)
    }
    pub(in crate::settings) fn refresh_radar(&mut self, w: &mut Window, cx: &mut Cx) {
        self.read_radar(w, cx);
        if !self.preferences.radar.sources {
            self.refresh_findings(w, cx)
        }
    }
    pub(super) fn set_radar(&mut self, setting: Setting, retry: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy || self.preferences.radar.analysis.saving.is_some() {
            return;
        }
        let (method, tail, body) = setting.request();
        let path = self.radar_path(&tail);
        let r = &mut self.preferences.radar;
        let route = resource("projects", &r.project, "radar?include_findings=false");
        let s = &mut r.analysis;
        s.saving = Some(setting.clone());
        s.retry = None;
        s.error.clear();
        s.reading = false;
        // Invalidate the prior snapshot without removing its visible contents.
        self.queries.begin("radar");
        let check = setting.clone();
        self.latest_job(
            "radar-setting",
            w,
            cx,
            move |core| {
                if retry && !matches!(check, Setting::Restart(_)) {
                    let latest = core.get(&route)?;
                    if check.applied(&latest) {
                        return Ok(latest);
                    }
                }
                core.request(method, &path, body)
            },
            move |a, result, w, cx| {
                let s = &mut a.preferences.radar.analysis;
                s.saving = None;
                match result {
                    Err(e) => {
                        s.retry = Some(setting);
                        s.error = e.to_string();
                    }
                    Ok(value) => {
                        let data = a.queries.get_or_default("radar");
                        for field in ["running", "auto_start"] {
                            if value[field].is_boolean() {
                                data[field] = value[field].clone()
                            }
                        }
                    }
                }
                a.read_radar(w, cx);
                cx.notify()
            },
        );
        cx.notify()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn radar_analysis_queue_and_failed_batch() {
        let mut a = Analysis::default();
        let mut v = json!({"running":true,"analysis_pending":3,"analysis_errors":[]});
        assert_eq!(a.phase(&v), Phase::Queued);
        v["analysis_errors"] = json!([{"error":"timeout"}]);
        assert_eq!(a.phase(&v), Phase::Waiting);
        v["running"] = json!(false);
        assert_eq!(a.phase(&v), Phase::Queued);
        v["running"] = json!(true);
        v["analysis_id"] = json!("first");
        assert_eq!(a.phase(&v), Phase::Analyzing);
        a.saving = Some(Setting::Restart("first".into()));
        assert_eq!(a.phase(&v), Phase::Restarting);
        assert_eq!(
            a.saving.as_ref().unwrap().request().1,
            "restart?analysis_id=first"
        );
        assert_eq!(
            Setting::Restart(String::new()).request().1,
            "restart?analysis_id="
        );
    }
    #[test]
    fn radar_refreshes_at_batch_boundaries_and_preserves_clock() {
        let mut a = Analysis::default();
        let mut v = json!({"analysis_pending":4,"analysis_id":"one","analysis_elapsed_ms":65000});
        assert!(!a.observe(&Value::Null, &v));
        let clock = a.clock;
        let previous = v.clone();
        v["analysis_elapsed_ms"] = json!(68000);
        assert!(!a.observe(&previous, &v));
        assert_eq!(clock, a.clock);
        v["analysis_id"] = json!("two");
        assert!(a.observe(&previous, &v));
        // Restart can briefly clear the ID before a partial result arrives.
        assert!(a.observe(
            &json!({"analysis_pending":3}),
            &json!({"analysis_pending":1})
        ));
        assert!(a.observe(&v, &json!({"analysis_pending":0})));
        assert!(a.clock.is_none());
    }
    #[test]
    fn radar_retry_checks_the_requested_switch() {
        let v = json!({"running":true,"auto_start":false});
        assert!(Setting::Run(true).applied(&v));
        assert!(Setting::Auto(false).applied(&v));
        assert!(!Setting::Run(false).applied(&v));
        assert!(!Setting::Restart(String::new()).applied(&v));
    }
}
