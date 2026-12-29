//! A refresh retains every loaded page for the same filter and the same issue.
//! Replace rows only once the complete range has arrived, including on paired hosts.
use super::*;

fn visible_index(items: &[Value], cursor: Option<i64>, fallback: usize) -> usize {
    if fallback == 0 {
        return 0;
    }
    cursor
        .and_then(|n| items.iter().position(|v| v.n("cursor") == n))
        .unwrap_or_else(|| fallback.min(items.len().saturating_sub(1)))
}
impl Cala {
    pub(in crate::settings) fn load_feedback(
        &mut self,
        slot: usize,
        fresh: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let r = &mut self.preferences.radar;
        if r.project.is_empty() || slot == 1 && r.selected.is_null() {
            return;
        }
        let page = &mut r.pages[slot];
        let tail = if slot == 0 {
            format!("radar/findings?status={}", STATUSES[r.filter])
        } else {
            format!("radar/findings/{}/evidence?", enc(r.selected.s("id")))
        };
        let path = resource(
            "projects",
            &r.project,
            &format!("{tail}&limit=40&q={}", enc(&page.search)),
        );
        let changed = page.path != path;
        if !fresh && (changed || page.busy || page.cursor.is_none() && page.error.is_empty()) {
            return;
        }
        if changed {
            page.clear();
            page.path = path.clone();
        }
        let replace = fresh || page.cursor.is_none() || !page.error.is_empty();
        let mut before = if replace { None } else { page.cursor };
        let keep = if replace { page.items.len() } else { 0 };
        let field = if slot == 0 { "findings" } else { "evidence" };
        page.busy = true;
        page.error.clear();
        self.latest_job(
            format!("radar-query-{slot}"),
            w,
            cx,
            move |core| {
                let mut counts = Value::Null;
                let mut items = Vec::new();
                loop {
                    let mut data = if let Some(cursor) = before {
                        core.get(&format!("{path}&before={cursor}"))?
                    } else {
                        core.get(&path)?
                    };
                    if before.is_none() {
                        counts = data["counts"].take()
                    }
                    if let Some(batch) = data[field].as_array_mut() {
                        items.append(batch)
                    }
                    let next = data["next_cursor"].as_i64().filter(|n| Some(*n) != before);
                    if next.is_none() || items.len() >= keep {
                        return Ok((items, counts, next));
                    }
                    before = next;
                }
            },
            move |a, result, _, cx| {
                let r = &mut a.preferences.radar;
                let page = &mut r.pages[slot];
                page.busy = false;
                match result {
                    Err(e) => page.error = e.to_string(),
                    Ok((mut items, counts, next)) => {
                        page.cursor = next;
                        if slot == 0
                            && let Some(issue) =
                                items.iter().find(|v| v.s("id") == r.selected.s("id"))
                        {
                            r.selected = issue.clone()
                        }
                        if replace {
                            let mut top = page.list.logical_scroll_top();
                            let anchor = page.items.get(top.item_ix).map(|v| v.n("cursor"));
                            top.item_ix = visible_index(&items, anchor, top.item_ix);
                            if changed || anchor.is_none() {
                                top.offset_in_item = px(0.)
                            }
                            page.items = items;
                            page.counts = counts;
                            let height = if slot == 0 {
                                ISSUE_HEIGHT
                            } else {
                                REPORT_HEIGHT
                            };
                            page.list
                                .reset_with_uniform_height(page.items.len(), px(height));
                            if !page.items.is_empty() {
                                page.list.scroll_to(top)
                            }
                        } else {
                            let old = page.items.len();
                            page.items.append(&mut items);
                            page.list.splice(old..old, page.items.len() - old)
                        }
                    }
                }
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
    fn radar_new_batch_preserves_visible_feedback() {
        let items = [
            json!({"cursor":81}),
            json!({"cursor":72}),
            json!({"cursor":68}),
        ];
        assert_eq!(visible_index(&items, Some(68), 1), 2);
        assert_eq!(visible_index(&items, Some(72), 0), 0);
        assert_eq!(visible_index(&items, Some(69), 9), 2);
        assert_eq!(visible_index(&[], Some(69), 9), 0);
    }
}
