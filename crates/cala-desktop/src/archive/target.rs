//! Resolve the owning project before paging. A historical run may no longer
//! belong to the project currently selected for its schedule.
use super::*;

fn lookup(space: &str, id: &str) -> String {
    let ids = json!([forms::native_id(id)]).to_string();
    routed(
        &owner(id),
        &format!("spaces/{}/archive?kind=all&ids={}", enc(space), enc(&ids)),
    )
}

impl Cala {
    pub(crate) fn locate_archived_schedule(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let space = self.prefs.space.clone();
        let host = owner(id);
        let route = lookup(&space, id);
        self.latest_job(
            "schedule-archive",
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, w, cx| {
                if a.prefs.space != space {
                    return;
                }
                match result {
                    Ok(page) => {
                        let Some(row) = page["items"].items().first() else {
                            a.error = tr("botMissing");
                            cx.notify();
                            return;
                        };
                        let project = forms::qualified(&host, row.s("project_id"));
                        let topic = forms::qualified(&host, first(row.s("topic_id"), row.s("id")));
                        a.leave_full_bot(w, cx);
                        if a.prefs.project != project {
                            a.project(&project, w, cx)
                        }
                        a.go(Page::Archive, w, cx);
                        if let Some(archive) = &mut a.archived {
                            archive.target = Some(topic)
                        }
                    }
                    Err(e) => a.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
}

impl Archive {
    // Called after each page. A new query replaces the Archive and cancels the visit.
    pub(super) fn seek_target(&mut self, before: usize) -> bool {
        let Some(id) = &self.target else { return false };
        if let Some(i) = self.rows[before..]
            .iter()
            .position(|row| row.s("id") == id.as_str())
        {
            let index = before + i;
            self.selected = Some(index);
            self.list.scroll_to_reveal_item(index + 1);
            self.target = None;
        } else if self.error.is_empty() {
            if self.page.is_some() {
                return true;
            }
            self.target = None;
            self.error = tr("botMissing");
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn archived_destination_resolves_on_its_host_with_native_id() {
        let id = forms::qualified("peer", "topic/one");
        let ids = enc(r#"["topic/one"]"#);
        assert_eq!(
            lookup("personal", &id),
            format!("hosts/peer/spaces/personal/archive?kind=all&ids={ids}")
        );
        assert_eq!(
            lookup("personal", "topic/one"),
            format!("spaces/personal/archive?kind=all&ids={ids}")
        );
    }
}
