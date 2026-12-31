//! Read-only view of real controls and models for the capture example.
use super::*;

#[doc(hidden)]
pub fn selection_text(root: &Root, text: &str, cx: &App) -> String {
    root.view()
        .clone()
        .downcast::<Cala>()
        .ok()
        .and_then(|view| view.read(cx).selected_body(text))
        .unwrap_or_else(|| text.trim().to_owned())
}

/// Logical reading anchor. Independent of the number of pages already present.
pub fn reading_position(root: &Root, cx: &App) -> Option<(i64, f32, bool, usize, usize)> {
    let view = root.view().clone().downcast::<Cala>().ok()?;
    let ch = view.read(cx).chat.as_ref()?;
    let at = ch.list.logical_scroll_top();
    let rows = &ch.transcript.rows;
    let id = rows
        .get(at.item_ix.saturating_sub(ch.prefix()))
        .or_else(|| rows.last())?
        .event;
    Some((
        id,
        at.offset_in_item.into(),
        ch.list.is_following_tail(),
        at.item_ix,
        rows.len(),
    ))
}

#[doc(hidden)]
pub type ReadingFrame = ([i64; 2], Vec<(i64, i64, f32)>);

/// Rendered message origins, in window coordinates, for the paging test.
#[doc(hidden)]
pub fn reading_frame(root: &Root, cx: &App) -> Option<ReadingFrame> {
    let view = root.view().clone().downcast::<Cala>().ok()?;
    let ch = view.read(cx).chat.as_ref()?;
    let viewport = ch.list.viewport_bounds();
    let mut rows = Vec::new();
    let prefix = ch.prefix();
    for ix in ch.list.logical_scroll_top().item_ix.max(prefix)..ch.list.item_count() {
        let Some(bounds) = ch.list.bounds_for_item(ix) else {
            break;
        };
        if bounds.top() >= viewport.bottom() {
            break;
        }
        if bounds.bottom() > viewport.top()
            && let Some(row) = ch.transcript.rows.get(ix - prefix)
        {
            let y = f32::from(bounds.top()) + ch.message_top(ix, view.read(cx).comparing());
            rows.push((row.event, row.source, y));
        }
    }
    Some(([ch.transcript.first, ch.transcript.last], rows))
}

/// Read-only accessibility and smoke-test counters. No document or chat contents.
#[doc(hidden)]
pub fn workspace_state(root: &Root, cx: &App) -> Value {
    let Some(view) = root.view().clone().downcast::<Cala>().ok() else {
        return Value::Null;
    };
    let a = view.read(cx);
    let t = a.desk();
    let mut state = json!({"connected":a.sync.connected,"connecting":!a.sync.connected&&a.sync.loading,
        "sync_error":!a.sync.error.is_empty(),"connection_details":a.sync.details,"tools":a.tools_visible(),"global_tools":a.global_tools,"tabs":t.tabs.len(),"files":t.files,
        "context":a.panel==Some(Panel::Context),"discard":matches!(a.panel,Some(Panel::Discard(_))),
        "error":!a.error.is_empty(),"busy":a.busy,"session":a.chat.is_some(),"bot":a.bot});
    state["chat_percent"] = json!((t.chat_share.unwrap_or(0.5) * 100.).round() as u32);
    state["files_percent"] = json!((t.files_share.unwrap_or(2. / 3.) * 100.).round() as u32);
    #[cfg(target_os = "macos")]
    {
        state["display_paused"] = json!(application::display::paused(cx));
    }
    state["delete_targets"] = json!(if a.panel == Some(Panel::SessionDelete) {
        a.session_delete.target_count()
    } else {
        0
    });
    state["project_history_rows"] = json!(a.project_history_rows());
    state["trash_count"] = json!(a.trash_count());
    state["rail_width"] = json!(a.session_rail_width() as u32);
    if let Some(list) = a.rail.list(cx) {
        state["rail_list_left"] = json!(f32::from(list.viewport_bounds().origin.x));
    }
    state["board_initial"] = json!(a.board.data.yes("initial"));
    state["tool_menu"] = json!(matches!(a.panel, Some(Panel::NewTool)));
    state["explorer_preferred"] = json!(a.prefs.topic_explorer_open.unwrap_or(true));
    state["explorer_width"] = json!(t.width.map(|v| v as u32));
    state["working_cards"] = json!(a.board_layout.row_count(1));
    state["done_cards"] = json!(a.board_layout.row_count(2));
    state["needs_scrolled"] = json!(a.board_layout.scrolled(0));
    state["working_scrolled"] = json!(a.board_layout.scrolled(1));
    state["link_preview"] = json!(a.popup.link.as_ref().is_some_and(|t| t.visible));
    bot::state(a, &mut state, cx);
    forward::state(a, &mut state, cx);
    if let Some(ch) = &a.chat {
        state["task_id"] = json!(ch.id);
        state["session_scroll"] = json!([
            f32::from(ch.list.viewport_bounds().size.height),
            f32::from(-ch.list.scroll_px_offset_for_scrollbar().y),
            f32::from(ch.list.max_offset_for_scrollbar().y)
        ]);
        state["session_left"] = json!(f32::from(ch.list.viewport_bounds().origin.x));
        state["session_clip"] = json!(a.session_motion.as_ref().map(session::SessionMotion::width));
        if let Some(input) = &ch.side_input {
            state["side_draft"] = json!(input.read(cx).value().chars().count());
            state["side_pending"] = json!(a.side_questions.contains_key(&ch.id));
            state["side_error"] = json!(!ch.side_error.is_empty());
            state["side_ready"] = json!(ch.side_ready);
        }
        state["questions"] = json!(ch.side_history.len());
        state["queue"] = json!(a.prefs.queued(&ch.id).count());
        state["outgoing"] = json!(a.outbox.outgoing(&ch.id).count());
        let bottom = ch.prefix() + ch.transcript.rows.len() + ch.requests.len();
        state["outgoing_visible"] = json!(
            a.outbox
                .outgoing(&ch.id)
                .enumerate()
                .filter(|(i, _)| {
                    ch.list.bounds_for_item(bottom + i).is_some_and(|b| {
                        b.top() < ch.list.viewport_bounds().bottom()
                            && b.bottom() > ch.list.viewport_bounds().top()
                    })
                })
                .count()
        );
        state["draft"] = json!(ch.input.read(cx).value().chars().count());
        state["completion"] = json!(a.has_completion());
        state["prediction"] = json!(!ch.suggestion.is_empty() && !ch.dismissed);
        state["unconfirmed"] = json!(a.prefs.unknown.contains_key(&ch.id));
        state["draft_unsaved"] = json!(a.outbox.draft_unsaved);
        state["restoring"] = json!(a.outbox.show_restore(&ch.id));
        state["missing_files"] = json!(ch.files.missing().len());
        state["known_files"] = json!(ch.paths.read(cx).count());
        state["attachments"] = json!(
            ch.transcript
                .rows
                .iter()
                .filter(|m| m.role == transcript::Role::User)
                .map(|m| m.attachments.len())
                .sum::<usize>()
        );
        state["staged"] = json!(ch.attachment_count());
        state["send_failed"] = json!(a.outbox.failed.contains_key(&ch.id));
        let t = a.board.task(&ch.id);
        state["status"] = t["status"].clone();
        state["active_schedule"] = t["session"]["active_schedule"].clone();
        state["display_status"] = json!(status(t));
        state["review"] = json!(t["attention"].s("kind"));
        state["dismissed"] = json!(t["attention"].yes("dismissed"));
        state["pending"] = json!(ch.pending_requests());
        // Expose readiness, never answer values (including private inputs).
        state["answer_ready"] = json!(
            ch.requests
                .iter()
                .any(|q| q.pending() && q.answers(cx).is_some())
        );
        let closed = ch.requests.iter().filter(|q| q.closed()).count();
        state["request_closed"] = json!(closed);
        state["answered"] = json!(ch.requests.len() - ch.pending_requests() - closed);
        if let Some(r) = &a.race {
            state["comparison"] = json!(r.comparing);
            state["race_filter"] = json!(r.filter);
            state["race_sheet"] = json!(a.panel == Some(Panel::RaceEntries));
            state["race_search"] = json!(!r.search.read(cx).value().is_empty());
            state["entry"] = json!(r.index);
            state["entry_visible"] = json!(r.entry_in_view());
            state["pinned"] = json!(r.pinned);
            state["columns"] = json!(r.held.len() + 1);
            state["held_pending"] = json!(
                r.held
                    .values()
                    .map(session::Chat::pending_requests)
                    .sum::<usize>()
            );
        }
        state["turns"] = json!(ch.transcript.prompts.len());
        state["away"] = json!(ch.away_from_latest());
        state["jumping"] = json!(ch.latest == session::Latest::Loading);
        state["jump_failed"] = json!(ch.latest == session::Latest::Retry);
        state["compact_stop"] = json!(ch.compact_operation(a.board.task(&ch.id)).is_some());
        state["session_full"] = json!(ch.full);
        state["session_project"] = json!(
            a.prefs.project
                == a.board
                    .topic(a.board.task(&ch.id).s("topic_id"))
                    .s("project_id")
        );
        state["answered_turn"] = json!(
            ch.transcript.ended
                && ch
                    .transcript
                    .rows
                    .last()
                    .is_some_and(|m| m.role == transcript::Role::Agent && !m.text.is_empty())
        );
        let preview = &a.board.task(&ch.id)["preview"];
        state["reply_preview_bytes"] = json!(if preview.s("kind") == "text" {
            preview.s("text").len()
        } else {
            0
        });
        state["answer_bytes"] = json!(
            ch.transcript
                .rows
                .last()
                .filter(|m| m.role == transcript::Role::Agent)
                .map_or(0, |m| m.text.len())
        );
        state["later"] = json!(ch.later);
        state["later_error"] = json!(ch.later_error.is_some());
        state["hit"] =
            json!(
                ch.find
                    .hit()
                    .is_some_and(|id| ch.transcript.rows.iter().enumerate().any(|(i, m)| m
                        .contains(id)
                        && ch
                            .list
                            .bounds_for_item(i + ch.prefix())
                            .is_some_and(|r| r.intersects(&ch.list.viewport_bounds()))))
            );
    }
    settings::preferences_state(a, &mut state, cx);
    a.configuration_state(&mut state);
    a.navigation_state(&mut state);
    a.goto_state(&mut state);
    a.archive_state(&mut state);
    state["receipts"] = json!(a.receipts.len());
    state["git_menu"] = json!(matches!(a.panel, Some(Panel::Task(_) | Panel::Git(_))));
    state["folded"] = json!(a.collapsed.len());
    state["board_first"] = json!(a.board_layout.first_height(0));
    state["card_menu"] = json!(matches!(a.panel, Some(Panel::Topic(_))));
    a.meter_state(&mut state);
    a.activity_state(&mut state);
    a.monitor_state(&mut state);
    a.quota_state(&mut state);
    a.stats_state(&mut state);
    a.parallel_state(&mut state, cx);
    a.parent_state(&mut state);
    a.explorer_state(&mut state);
    a.related_state(&mut state);
    a.source_state(&mut state);
    a.changes_state(&mut state);
    a.directory_state(&mut state);
    a.navigation_form_state(&mut state, cx);
    forms::creation_state(a, &mut state, cx);
    if let Some(ch) = &a.chat {
        state["expanded"] = json!(ch.expanded.len());
        state["loaded_bytes"] = json!(
            ch.transcript
                .rows
                .iter()
                .map(transcript::Message::bytes)
                .sum::<usize>()
        );
        state["loaded_prompts"] = json!(ch.transcript.prompts.len());
        state["older"] = json!(ch.transcript.older);
        state["cursor"] = json!(ch.transcript.last);
        state["first_event"] = json!(ch.transcript.first);
        state["groups"] = json!(ch.groups.len());
        state["plans"] = json!(
            ch.transcript
                .rows
                .iter()
                .filter(|row| row.role == transcript::Role::Plan)
                .count()
        );
        state["steps"] = json!(ch.transcript.rows.last().map_or(0, |row| row.steps.len()));
        state["patches"] = json!(ch.patches.len());
        state["generated"] = json!(
            ch.transcript
                .rows
                .iter()
                .filter(|m| m.generated && m.status == "completed")
                .count()
        );
        state["failed_images"] = json!(
            ch.transcript
                .rows
                .iter()
                .filter(|m| m.generated && m.status == "failed")
                .count()
        );
        state["patch_count"] = json!(
            ch.transcript
                .rows
                .iter()
                .map(|m| m.files.len())
                .sum::<usize>()
        );
    }
    state["copy_menu"] = json!(match &a.popup.selection {
        Some((_, rich::Selection::Text(_))) => "text",
        Some((_, rich::Selection::Image(_))) => "image",
        None => "",
    });
    if a.panel == Some(Panel::Context) {
        a.context_state(&mut state, cx)
    }
    state["lightbox"] = json!(a.popup.image.is_some());
    state["diagram"] = json!(a.popup.image.as_ref().is_some_and(|z| z.name == "Mermaid"));
    if let Some(photo) = &a.popup.image {
        let max = photo.scroll.max_offset();
        let pos = -photo.scroll.offset();
        state["photo_corner"] = json!(
            max.x > px(0.)
                && max.y > px(0.)
                && (pos.x - max.x).abs() <= px(1.)
                && (pos.y - max.y).abs() <= px(1.)
        );
        state["photo_origin"] = json!(pos.x.abs() <= px(1.) && pos.y.abs() <= px(1.));
    }
    state["photo_width"] = json!(a.popup.image.as_ref().map(|p| p.pixels(cx)));
    state["zoom"] = json!(a.popup.image.as_ref().map(|p| (p.scale * 100.) as u32));
    state["voice"] = json!(a.active_speech());
    state["recording"] = json!(a.voice.has_audio());
    state["tab"] = match t.selected() {
        Some(tools::Tab::Terminal(_, e)) => {
            state["panes"] = json!(e.read(cx).count());
            if let Some(details) = e.read(cx).details(cx).as_object() {
                for (k, v) in details {
                    state[k] = v.clone()
                }
            }
            json!("terminal")
        }
        Some(tools::Tab::Browser(page)) => {
            if let Value::Object(data) = page.details() {
                state.as_object_mut().unwrap().extend(data)
            }
            json!("browser")
        }
        Some(tools::Tab::File(e)) => {
            let d = e.read(cx);
            for (key, v) in d.details(cx).as_object().unwrap() {
                state[key] = v.clone()
            }
            state["dirty"] = json!(d.dirty(cx));
            state["conflict"] = json!(d.conflict());
            json!("file")
        }
        Some(tools::Tab::Diff(_)) => json!("diff"),
        Some(tools::Tab::Graph(graph)) => {
            graph.read(cx).inspect(&mut state);
            json!("graph")
        }
        Some(tools::Tab::Side) => json!("side"),
        None => Value::Null,
    };
    state
}
