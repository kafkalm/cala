//! Run Core work off the UI thread. Apply results on the owning window.
use super::*;

impl Cala {
    pub(crate) fn job<T: Send + 'static>(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Core) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let task = cx.background_spawn(async move { work(core) });
        cx.spawn_in(w, async move |this, cx| {
            // Translate transport failures on the UI thread (the locale is
            // thread-local). Preserve Core errors and the cause for retry logic.
            let result = task.await.map_err(|e| {
                if e.downcast_ref::<reqwest::Error>().is_some_and(|cause| {
                    cause.is_request() || cause.is_timeout() || cause.is_body()
                }) {
                    e.context(tr("connectionFailed"))
                } else {
                    e
                }
            });
            let _ = this.update_in(cx, |app, w, cx| done(app, result, w, cx));
        })
        .detach();
    }
    /// For replaceable reads. The result is applied only if the destination
    /// still exists and has not requested something newer in the meantime.
    pub(crate) fn latest_job<T: Send + 'static>(
        &mut self,
        key: impl Into<String>,
        w: &mut Window,
        cx: &mut Cx,
        work: impl FnOnce(Core) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Cx) + 'static,
    ) {
        let request = self.queries.begin(key);
        self.job(w, cx, work, move |a, reply, w, cx| {
            let retain =
                reply.as_ref().is_err_and(api::transient) && a.queries.verified_status(&request);
            if a.queries.finish(request) && !retain {
                done(a, reply, w, cx);
            }
        });
    }

    pub(crate) fn load(&mut self, key: &str, route: &str, w: &mut Window, cx: &mut Context<Self>) {
        let key = key.to_owned();
        let route = route.to_owned();
        self.latest_job(
            key.clone(),
            w,
            cx,
            move |core| core.get(&route),
            move |app, result, _, cx| {
                let mut value = result.unwrap_or_else(|e| json!({"error":e.to_string()}));
                if key == "account-usage" {
                    app.settings_quota(&mut value)
                }
                app.queries.insert(key, value);
                cx.notify()
            },
        );
    }
    pub(crate) fn data(&self, key: &str) -> &Value {
        self.queries.get(key)
    }
    pub(crate) fn mutate(
        &mut self,
        method: &'static str,
        route: String,
        body: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Value, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.mutate_result(
            method,
            route,
            body,
            w,
            cx,
            move |app, result, w, cx| match result {
                Ok(v) => done(app, v, w, cx),
                Err(e) => app.action_error(e.to_string()),
            },
        )
    }
    pub(crate) fn mutate_result(
        &mut self,
        method: &'static str,
        route: String,
        body: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, anyhow::Result<Value>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        cx.notify();
        self.job(
            w,
            cx,
            move |core| core.request(method, &route, body),
            move |app, result, w, cx| {
                app.busy = false;
                let success = result.is_ok();
                done(app, result, w, cx);
                if success {
                    app.poll_board(true, w, cx);
                }
                cx.notify();
            },
        );
    }
}
