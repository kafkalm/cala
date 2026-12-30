//! Freeze the operation before the first upload. A retry can reuse an upload
//! and its idempotency key even after the application has been restarted.
use super::{Creation, Receipt};
use crate::api::routed;
use crate::forms::{native_id, prompt_title, qualified};
use serde_json::{Value, json};

pub(super) struct Submission {
    pub(super) receipt: Receipt,
    pub(super) host: String,
    action: Action,
}

enum Action {
    AddTask,
    StartTopic(String),
    StartRace(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Created {
    Task {
        id: String,
        fork: Option<(String, i64)>,
        run: String,
        run_key: String,
    },
    Topic {
        project: String,
        task: String,
    },
    Race {
        project: String,
        topic: String,
        round: String,
    },
}

fn options(body: &mut Value) -> &mut Value {
    if body.get("race").is_some() {
        &mut body["race"]
    } else {
        body
    }
}

impl Receipt {
    fn take_fork_at(&mut self) -> Option<Value> {
        options(&mut self.body).as_object_mut()?.remove("fork_at")
    }

    pub(super) fn renew_key(&mut self) {
        self.key = uuid::Uuid::new_v4().to_string();
        self.run_key = None;
        self.take_fork_at();
    }

    pub(super) fn payload(&self) -> Value {
        let mut body = self.body.clone();
        if let Some(files) = &self.uploaded {
            if let Some(existing) = body["attachments"].as_array_mut() {
                existing.extend_from_slice(files);
            } else {
                body["attachments"] = Value::Array(files.clone());
            }
        }
        body
    }
}

impl Creation {
    fn race_options(&self) -> Value {
        let entries = self
            .choices
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .map(|(i, pair)| {
                let mut entry = if self.collab {
                    json!({"agent":pair[1],"worker":pair[0]})
                } else {
                    json!({"agent":pair[0]})
                };
                if !self.fork.is_empty()
                    && let Some(prompt) = self.prompts.get(i)
                    && !prompt.trim().is_empty()
                {
                    entry["prompt"] = json!(prompt)
                }
                entry
            })
            .collect::<Vec<_>>();
        json!({"kind":if self.collab{"team"}else{"individual"},"contestants":entries})
    }

    pub(super) fn submission(&self, topic: Option<&str>, fork_at: &Value) -> Option<Submission> {
        let text = self.text.trim();
        let mut body = json!({"prompt":text});
        if let Some(reference) = &self.reference {
            body["references"] = json!([reference]);
        }
        if !self.uploads.is_empty() {
            body["attachments"] = json!(self.uploads);
        }
        if topic.is_none() || !self.race {
            let title = prompt_title(if text.is_empty() {
                body["references"][0]["text"].as_str().unwrap_or_default()
            } else {
                text
            });
            body["title"] = if title.is_empty() {
                json!(
                    body["attachments"][0]["name"]
                        .as_str()
                        .or_else(|| self
                            .files
                            .first()
                            .and_then(|p| p.file_name())
                            .and_then(|s| s.to_str()))
                        .unwrap_or_default()
                )
            } else {
                json!(title)
            };
        }
        if topic.is_none() {
            body["project_id"] = json!(native_id(&self.project));
            body["auto_title"] = json!(true);
        }
        let (route, action) = if self.race {
            body["race"] = self.race_options();
            if let Some(plan) = self.discussion.plan() {
                body["race"]["acceptance"] = plan;
            }
            let path = match topic {
                Some(id) => format!("topics/{}/races", native_id(id)),
                None => "topics/start".into(),
            };
            (path, Action::StartRace(self.project.clone()))
        } else {
            body.as_object_mut()?
                .extend(self.choices.first()?.as_object()?.clone());
            if self.collab {
                body["commander"] = self.choices.get(1)?.clone();
            }
            if let Some(id) = topic {
                body["topic_id"] = json!(native_id(id));
                body["collaborate"] = json!(self.collab);
                ("tasks".into(), Action::AddTask)
            } else {
                body["orchestrate"] = json!(self.collab);
                (
                    "topics/start".into(),
                    Action::StartTopic(self.project.clone()),
                )
            }
        };
        if !self.fork.is_empty() {
            options(&mut body)["fork_from"] = json!(native_id(&self.fork));
        } else if !self.branch.is_empty() {
            options(&mut body)["base_branch"] = json!(self.branch);
        }
        let route = routed(&self.host, &route);
        // The parent can advance between retries. Compare only the user's
        // choices, then reuse the event pinned to the original operation.
        let saved = self
            .receipt
            .as_ref()
            .filter(|r| r.route == route && r.files == self.files)
            .cloned()
            .and_then(|mut receipt| {
                let event = receipt.take_fork_at();
                (receipt.body == body).then_some((receipt, event))
            });
        let (mut receipt, event) = saved.unwrap_or_else(|| {
            (
                Receipt {
                    route: route.clone(),
                    body,
                    files: self.files.clone(),
                    key: uuid::Uuid::new_v4().to_string(),
                    run_key: None,
                    uploaded: self
                        .receipt
                        .as_ref()
                        .filter(|r| {
                            self.race
                                && !self.discussion.agent.is_null()
                                && r.route == route
                                && r.files == self.files
                        })
                        .and_then(|r| r.uploaded.clone()),
                },
                None,
            )
        });
        if !self.fork.is_empty() {
            options(&mut receipt.body)["fork_at"] = event.unwrap_or_else(|| fork_at.clone());
        }
        // /tasks and /run have separate receipts. Save both keys before
        // dispatch, including when reopening a draft from an older client.
        if matches!(action, Action::AddTask) && receipt.run_key.is_none() {
            receipt.run_key = Some(uuid::Uuid::new_v4().to_string());
        }
        Some(Submission {
            receipt,
            host: self.host.clone(),
            action,
        })
    }
}

impl Submission {
    pub(super) fn created(self, answer: &Value) -> Option<Created> {
        fn id(value: &Value) -> Option<&str> {
            value.as_str().filter(|s| !s.trim().is_empty())
        }
        // /tasks returns a queued task. Both start routes already run the
        // task and return it alongside the topic, including the first racer.
        fn started(answer: &Value) -> Option<(&str, &str)> {
            Some((id(&answer["topic"]["id"])?, id(&answer["task"]["id"])?))
        }
        let local = |id| qualified(&self.host, id);
        Some(match self.action {
            Action::AddTask => {
                let task = id(&answer["id"])?;
                Created::Task {
                    id: local(task),
                    fork: id(&answer["fork_from"])
                        .map(local)
                        .zip(answer["fork_at"].as_i64()),
                    run: routed(&self.host, &format!("tasks/{task}/run")),
                    run_key: self.receipt.run_key?,
                }
            }
            Action::StartTopic(project) => {
                let (_, task) = started(answer)?;
                Created::Topic {
                    project,
                    task: local(task),
                }
            }
            Action::StartRace(project) => {
                let (topic, _) = started(answer)?;
                Created::Race {
                    project,
                    topic: local(topic),
                    round: local(id(&answer["race"])?),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Creation {
        Creation {
            text: "  核对退款。  ".into(),
            host: "peer".into(),
            project: qualified("peer", "checkout"),
            branch: "refs/remotes/origin/main".into(),
            fork: String::new(),
            reference: None,
            uploads: vec![],
            files: vec!["notes.md".into()],
            race: false,
            collab: false,
            choices: vec![json!({"agent":"codex"}), json!({"agent":"claude"})],
            prompts: vec![],
            staged: Default::default(),
            receipt: None,
            discussion: Default::default(),
        }
    }

    #[test]
    fn missing_project_keeps_the_original_executor_and_receipt_until_reconnected() {
        let mut saved = draft();
        let mut receipt = saved.submission(None, &Value::Null).unwrap().receipt;
        receipt.uploaded = Some(vec![json!({"id":"upload","name":"notes.md"})]);
        let operation = receipt.key.clone();
        saved.receipt = Some(receipt);

        let mut form = crate::forms::Form {
            initial_project: "opening".into(),
            ..Default::default()
        };
        let offline = crate::Board::index(json!({"projects":[{"id":"opening"},{"id":"checkout"}]}));
        form.restore_fields(
            serde_json::from_value(json!(saved)).unwrap(),
            |_| unreachable!(),
        );
        assert!(!form.project_available(&offline));
        assert_eq!(form.initial_project, "opening");
        assert_eq!(form.project, saved.project);
        assert_eq!(form.host, "peer");
        assert_eq!(form.files.paths(), saved.files);
        assert!(form.files.missing().is_empty());
        let online = crate::Board::index(json!({"projects":[
            {"id":"opening"},{"id":"checkout"},{"id":saved.project,"hostId":"peer"}
        ]}));
        assert!(form.project_available(&online));
        let retry = form.receipt.unwrap();
        assert_eq!(retry.key, operation);
        assert_eq!(retry.route, "hosts/peer/topics/start");
        assert_eq!(retry.payload()["attachments"][0]["id"], "upload");
    }

    #[test]
    fn missing_fork_never_turns_a_saved_draft_into_a_blank_session() {
        let mut saved = draft();
        saved.fork = "source".into();
        let mut form = crate::forms::Form {
            target: "topic".into(),
            ..Default::default()
        };
        form.restore_fields(saved, |_| unreachable!());
        assert_eq!(form.fork, "source");
        assert!(!form.fork_available(&crate::Board::default()));
        for (status, available) in [("running", false), ("completed", true)] {
            let board = crate::Board::index(json!({"tasks":[
                {"id":"source","topic_id":"topic","status":status}
            ]}));
            assert_eq!(form.fork_available(&board), available);
        }
    }

    #[test]
    fn reference_only_starts_a_topic_with_a_snapshot_title_and_empty_prompt() {
        let mut d = draft();
        d.text.clear();
        d.files.clear();
        d.reference =
            Some(json!({"text":"核对退款。 下一步","source_task_id":"source","source_event_id":7}));
        let first = d.submission(None, &Value::Null).unwrap().receipt;
        let body = first.payload();
        assert_eq!(first.route, "hosts/peer/topics/start");
        assert_eq!(body["prompt"], "");
        assert_eq!(body["title"], "核对退款。");
        assert_eq!(body["references"][0], *d.reference.as_ref().unwrap());
        assert!(body.get("attachments").is_none());
        d.receipt = Some(first.clone());
        d.text = "新的附言".into();
        d.reference = None;
        let edited = d.submission(None, &Value::Null).unwrap().receipt;
        assert_ne!(edited.key, first.key);
        assert_eq!(edited.body["title"], "新的附言");
        assert!(edited.body.get("references").is_none());
    }

    #[test]
    fn forwarded_uploads_and_local_files_merge_once_on_race_retry() {
        let mut d = draft();
        d.race = true;
        d.choices.extend_from_within(..2);
        d.reference = Some(json!({"text":"original"}));
        d.uploads = vec![json!({"id":"original","name":"notes.txt"})];
        let mut first = d.submission(None, &Value::Null).unwrap().receipt;
        assert!(first.uploading());
        first.uploaded = Some(vec![json!({"id":"local","name":"notes.md"})]);
        d.receipt = Some(first.clone());
        let retry = d.submission(None, &Value::Null).unwrap().receipt;
        assert_eq!(retry.key, first.key);
        assert!(!retry.uploading());
        let body = retry.payload();
        assert_eq!(
            body["attachments"],
            json!([{"id":"original","name":"notes.txt"},{"id":"local","name":"notes.md"}])
        );
        assert_eq!(body["references"][0]["text"], "original");
        assert_eq!(body["race"]["kind"], "individual");
        assert_eq!(body, first.payload());
    }

    #[test]
    fn attachments_only_keep_the_name_branch_and_selected_agent() {
        let mut draft = draft();
        draft.text.clear();
        draft.choices[0] = json!({"agent":"claude","permission_mode":"approve_for_me"});
        for topic in [None, Some("topic")] {
            let body = draft.submission(topic, &Value::Null).unwrap().receipt.body;
            assert_eq!(body["prompt"], "");
            assert_eq!(body["title"], "notes.md");
            assert_eq!(body["agent"], "claude");
            assert_eq!(body["base_branch"], draft.branch);
        }
    }
    #[test]
    fn confirmed_criteria_reuse_uploads_and_preserve_the_contestants() {
        let mut d = draft();
        d.race = true;
        d.choices.extend_from_within(..2);
        d.choices[2] = json!({"agent":"claude"});
        let mut r = d.submission(None, &Value::Null).unwrap().receipt;
        r.uploaded = Some(vec![json!({"id":"upload"})]);
        d.receipt = Some(r);
        d.discussion=serde_json::from_value(json!({"agent":{"agent":"codex"},"base":"tree","history":[{"criteria":[{"title":"Tests","description":"Pass"}]}],"context":{},"feedback":""})).unwrap();
        let body = d.submission(None, &Value::Null).unwrap().receipt.payload();
        assert_eq!(body["attachments"][0]["id"], "upload");
        assert_eq!(body["race"]["acceptance"]["base"], "tree");
        assert_eq!(body["race"]["contestants"][1]["agent"]["agent"], "claude");
        assert_eq!(body["race"]["base_branch"], d.branch);
    }
    #[test]
    fn unknown_reuses_the_saved_request_and_only_rejection_renews_its_key() {
        let mut draft = draft();
        let mut receipt = draft.submission(None, &Value::Null).unwrap().receipt;
        assert!(receipt.uploading());
        receipt.uploaded = Some(vec![json!({"id":"upload"})]);
        let payload = receipt.payload();
        let first = receipt.key.clone();
        draft.receipt = Some(receipt);
        let mut restored: Creation = serde_json::from_value(json!(draft)).unwrap();
        let same = restored.submission(None, &Value::Null).unwrap().receipt;
        assert_eq!(same.key, first);
        assert_eq!(same.payload(), payload);
        assert!(!same.uploading());

        restored.receipt.as_mut().unwrap().renew_key();
        let retried = restored.submission(None, &Value::Null).unwrap().receipt;
        assert_ne!(retried.key, first);
        assert_eq!(retried.payload(), payload);

        let mut changed = draft.clone();
        changed.text.push('改');
        let mut moved = draft.clone();
        moved.host.clear();
        let mut replaced = draft;
        replaced.files = vec!["replacement.md".into()];
        for edited in [changed, moved, replaced] {
            let next = edited.submission(None, &Value::Null).unwrap().receipt;
            assert_ne!(next.key, first);
            assert!(next.uploading());
        }
    }

    #[test]
    fn forward_back_and_reopen_reuses_only_the_same_dialog_and_request() {
        let dialog = gpui::EntityId::from(1_u64);
        let mut form = crate::forms::Form::default().reset_for_forward(dialog);
        let mut d = draft();
        d.reference = Some(json!({"text":"退款明细","source_task_id":"parent"}));
        let mut first = d.submission(None, &Value::Null).unwrap().receipt;
        first.uploaded = Some(vec![json!({"id":"uploaded"})]);
        form.receipt = Some(first.clone());

        let mut chooser = form.reset_for_forward(dialog);
        let mut reopened = chooser.reset_for_forward(dialog);
        d.receipt = reopened.receipt.clone();
        let retry = d.submission(None, &Value::Null).unwrap().receipt;
        assert_eq!(retry.key, first.key);
        assert_eq!(retry.payload(), first.payload());
        assert!(!retry.uploading());

        d.reference.as_mut().unwrap()["text"] = json!("已裁剪");
        assert_ne!(
            d.submission(None, &Value::Null).unwrap().receipt.key,
            first.key
        );
        let mut chooser = reopened.reset_for_forward(dialog);
        assert!(chooser.reset_for_forward(2_u64.into()).receipt.is_none());
    }

    #[test]
    fn created_fork_uses_the_confirmed_cutoff_and_source_host() {
        let mut d = draft();
        d.fork = qualified("peer", "parent");
        let submission = d.submission(Some("topic"), &Value::Null).unwrap();
        let answer = json!({"id":"child","fork_from":"parent","fork_at":37});
        let Some(Created::Task { fork, .. }) = submission.created(&answer) else {
            panic!("expected a created task");
        };
        assert_eq!(fork, Some((d.fork, 37)));
    }

    #[test]
    fn only_a_task_uses_the_submitted_host_to_run_after_upload() {
        let mut draft = draft();
        let topic = qualified("peer", "topic");
        let task = draft.submission(Some(&topic), &Value::Null).unwrap();
        let run_key = task.receipt.run_key.clone().unwrap();
        assert_eq!(task.receipt.route, "hosts/peer/tasks");
        assert_eq!(task.receipt.body["topic_id"], "topic");
        assert_eq!(task.receipt.body["prompt"], "核对退款。");
        assert_eq!(task.receipt.body["base_branch"], draft.branch);
        draft.race = true;
        draft.host.clear();
        assert_eq!(
            task.created(&json!({"id":"session"})),
            Some(Created::Task {
                id: qualified("peer", "session"),
                fork: None,
                run: "hosts/peer/tasks/session/run".into(),
                run_key,
            })
        );
    }

    #[test]
    fn a_reopened_task_reuses_both_operation_keys_and_upgrades_old_receipts() {
        let mut draft = draft();
        let submit = |draft: &Creation| {
            draft
                .submission(Some("topic"), &Value::Null)
                .unwrap()
                .receipt
        };
        let mut legacy = submit(&draft);
        legacy.run_key = None;
        let key = legacy.key.clone();
        draft.receipt = Some(legacy);
        let restored: Creation = serde_json::from_value(json!(draft)).unwrap();
        let first = submit(&restored);
        assert_eq!(first.key, key);
        let run_key = first.run_key.clone().unwrap();
        assert_ne!(run_key, key);
        draft.receipt = Some(first);
        let restored: Creation = serde_json::from_value(json!(draft)).unwrap();
        let second = submit(&restored);
        assert_eq!(second.key, key);
        assert_eq!(second.run_key, Some(run_key.clone()));
        draft.receipt.as_mut().unwrap().renew_key();
        assert_ne!(submit(&draft).run_key, Some(run_key));
        assert!(
            draft
                .submission(None, &Value::Null)
                .unwrap()
                .receipt
                .run_key
                .is_none()
        );
    }

    #[test]
    fn a_rejected_turn_retries_the_same_boundary_for_single_and_race_forks() {
        let mut d = draft();
        d.fork = qualified("peer", "source");
        d.choices.extend_from_within(..2);
        for race in [false, true] {
            d.race = race;
            let mut receipt = d.submission(Some("topic"), &json!(7)).unwrap().receipt;
            let key = receipt.key.clone();
            receipt.renew_key();
            d.receipt = Some(receipt);
            let mut retry = d.submission(Some("topic"), &json!(7)).unwrap().receipt;
            assert_ne!(key, retry.key);
            assert_eq!(options(&mut retry.body)["fork_from"], "source");
            assert_eq!(options(&mut retry.body)["fork_at"], 7);
        }
    }

    #[test]
    fn a_fork_keeps_its_event_until_rejection_or_an_edit() {
        let submit = |draft: &Creation, event: u64| {
            draft
                .submission(Some("topic"), &json!(event))
                .unwrap()
                .receipt
        };
        for race in [false, true] {
            let mut draft = draft();
            draft.race = race;
            draft.fork = qualified("peer", "parent");
            if race {
                draft.choices.extend_from_within(..2);
            }
            let mut first = submit(&draft, 7);
            first.uploaded = Some(vec![json!({"id":"upload"})]);
            draft.receipt = Some(first.clone());
            let mut restored: Creation = serde_json::from_value(json!(draft)).unwrap();
            let same = submit(&restored, 9);
            assert_eq!(same.key, first.key);
            assert_eq!(same.payload(), first.payload());

            restored.receipt.as_mut().unwrap().renew_key();
            let mut retry = submit(&restored, 9);
            assert_ne!(retry.key, first.key);
            assert_eq!(options(&mut retry.body)["fork_at"], 9);
            assert_eq!(retry.uploaded, first.uploaded);

            draft.text.push('改');
            let mut edited = submit(&draft, 9);
            assert_ne!(edited.key, first.key);
            assert_eq!(options(&mut edited.body)["fork_at"], 9);
        }
    }

    #[test]
    fn team_race_keeps_its_own_agents_fork_and_destination() {
        let mut draft = draft();
        draft.race = true;
        draft.collab = true;
        draft.choices.extend_from_within(..2);
        draft.fork = qualified("peer", "parent");
        draft.prompts = vec!["第一组".into(), "第二组".into()];
        let race = draft
            .submission(Some(&qualified("peer", "topic")), &json!(7))
            .unwrap();
        assert_eq!(race.receipt.route, "hosts/peer/topics/topic/races");
        assert!(race.receipt.body.get("title").is_none());
        let options = &race.receipt.body["race"];
        assert_eq!(options["fork_from"], "parent");
        assert_eq!(options["fork_at"], 7);
        assert!(options.get("base_branch").is_none());
        assert_eq!(options["kind"], "team");
        assert_eq!(
            options["contestants"][1],
            json!({
                "agent":{"agent":"claude"}, "worker":{"agent":"codex"}, "prompt":"第二组"
            })
        );
        draft.race = false;
        draft.project.clear();
        assert_eq!(
            race.created(&json!({"topic":{"id":"topic"},"task":{"id":"task"},"race":"round"})),
            Some(Created::Race {
                project: qualified("peer", "checkout"),
                topic: qualified("peer", "topic"),
                round: qualified("peer", "round"),
            })
        );
    }

    #[test]
    fn pending_and_incomplete_success_never_open_or_start_a_session() {
        let mut draft = draft();
        let task = || draft.submission(Some("topic"), &Value::Null).unwrap();
        assert!(
            task()
                .created(&json!({"state":"pending","operation_id":"key"}))
                .is_none()
        );
        assert!(task().created(&json!({"id":"  "})).is_none());
        let topic = || draft.submission(None, &Value::Null).unwrap();
        assert_eq!(topic().receipt.route, "hosts/peer/topics/start");
        assert!(topic().created(&json!({"topic":{"id":"topic"}})).is_none());
        assert!(topic().created(&json!({"task":{"id":"task"}})).is_none());
        let started = json!({"topic":{"id":"topic"},"task":{"id":"task"}});
        assert_eq!(
            topic().created(&started),
            Some(Created::Topic {
                project: qualified("peer", "checkout"),
                task: qualified("peer", "task"),
            })
        );
        draft.race = true;
        draft.choices.extend_from_within(..2);
        let race = || draft.submission(None, &Value::Null).unwrap();
        assert!(race().created(&started).is_none());
        assert!(
            race()
                .created(&json!({"race":"round","topic":{"id":"topic"}}))
                .is_none()
        );
    }
}
