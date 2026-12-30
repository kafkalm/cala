//! Dictation shared by the task composer, Cala Bot and the input test.
use super::*;
use speech::{APPLE, Control, Event, MODELS, Model};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Instant,
};
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choice {
    pub model: String,
    language: String,
    native: String,
    pub(crate) mic: String,
    mode: String,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Target {
    Test,
    Chat,
    Discussion,
    Bot,
    Shortcut,
}
#[derive(PartialEq)]
enum Phase {
    Loading,
    Permission,
    Recording,
    Processing,
}
struct Operation {
    target: Target,
    phase: Phase,
    control: Control,
    level: f32,
    trigger: Option<(String, Instant)>,
}
impl Drop for Operation {
    fn drop(&mut self) {
        self.control.cancel.store(true, Relaxed)
    }
}
struct Download {
    id: &'static str,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}
impl Drop for Download {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed)
    }
}
#[derive(Default)]
pub(crate) struct Voice {
    installed: HashSet<String>,
    locales: Vec<String>,
    pub(crate) devices: Vec<(String, String)>,
    download: Option<Download>,
    failed: Option<&'static str>,
    op: Option<Operation>,
    audio: Option<Arc<Vec<i16>>>,
    playing: Option<Arc<AtomicBool>>,
    result: String,
    error: Option<(Target, String)>,
    mic_error: bool,
}
impl Voice {
    pub fn has_audio(&self) -> bool {
        self.op.is_some()
    }
    pub(crate) fn dictating(&self, target: Target) -> bool {
        self.op.as_ref().is_some_and(|op| op.target == target)
    }
    fn stop_playback(&mut self) {
        if let Some(flag) = self.playing.take() {
            flag.store(true, Relaxed)
        }
    }
    pub(crate) fn cancel_discussion(&mut self) {
        if self.dictating(Target::Discussion) || matches!(self.error, Some((Target::Discussion, _)))
        {
            self.cancel();
        }
    }
    pub fn cancel(&mut self) {
        self.op = None;
        self.stop_playback();
        self.error = None
    }
    pub fn clear(&mut self) {
        self.cancel();
        self.result.clear();
        self.audio = None;
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        self.clear()
    }
}
fn preferred<'a>(list: &'a [String], saved: &str, locale: &str) -> Option<&'a str> {
    let wanted = locale.replace('-', "_");
    let language = wanted.split('_').next();
    list.iter()
        .find(|s| s.as_str() == saved)
        .or_else(|| list.iter().find(|s| **s == wanted))
        .or_else(|| list.iter().find(|s| s.split('_').next() == language))
        .or_else(|| list.first())
        .map(String::as_str)
}
fn inspect() -> (Vec<String>, HashSet<String>) {
    let locales = speech::installed_locales();
    let mut ready: HashSet<_> = MODELS
        .iter()
        .filter(|m| m.installed())
        .map(|m| m.id.to_owned())
        .collect();
    if !locales.is_empty() {
        ready.insert("apple".into());
    }
    (locales, ready)
}
impl Cala {
    pub(crate) fn open_voice(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.page != Page::Settings(0) {
            self.go(Page::Settings(0), w, cx)
        }
        self.preferences.detail = "voiceInput".into();
        self.voice.clear();
        let read = cx.background_spawn(async { inspect() });
        let mic = cx.background_spawn(async { speech::devices() });
        cx.spawn_in(w, async move |app, cx| {
            let (locales, ready) = read.await;
            let _ = app.update(cx, |a, cx| {
                a.voice.locales = locales;
                a.voice.installed = ready;
                cx.notify()
            });
            let mic = mic.await;
            let _ = app.update(cx, |a, cx| {
                a.voice.mic_error = mic.is_err();
                a.voice.devices = mic.unwrap_or_default();
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub(crate) fn active_speech(&self) -> &str {
        let model = &self.prefs.speech.model;
        if !model.is_empty() && self.voice.installed.contains(model) {
            return model;
        }
        if self.voice.installed.contains("base") {
            return "base";
        }
        if self.voice.installed.contains("apple") {
            return "apple";
        }
        ""
    }
    fn speech_lang(&self) -> &str {
        let choice = &self.prefs.speech;
        if self.active_speech() == "apple" {
            preferred(&self.voice.locales, &choice.native, &self.prefs.locale).unwrap_or("")
        } else {
            first(&choice.language, "auto")
        }
    }
    fn use_speech(&mut self, model: &'static Model, w: &mut Window, cx: &mut Cx) {
        if self.voice.installed.contains(model.id) {
            self.voice.cancel();
            self.prefs.speech.model = model.id.to_owned();
            self.prefs.save();
            return;
        }
        if let Some(d) = &self.voice.download {
            if d.id == model.id {
                self.voice.download = None
            }
            return;
        }
        let cancel = Arc::<AtomicBool>::default();
        let progress = Arc::<AtomicU32>::default();
        self.voice.failed = None;
        self.voice.download = Some(Download {
            id: model.id,
            cancel: cancel.clone(),
            progress: progress.clone(),
        });
        let signal = cancel.clone();
        let run = cx.background_spawn(async move { model.install(&signal, &progress) });
        let active = cancel.clone();
        cx.spawn_in(w, async move |app, cx| {
            while !active.load(Relaxed) {
                cx.background_executor()
                    .timer(Duration::from_millis(140))
                    .await;
                if app.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(w, async move |app, cx| {
            let result = run.await;
            let _ = app.update(cx, |a, cx| {
                if cancel.load(Relaxed) {
                    return;
                }
                a.voice.download = None;
                if result.is_ok() {
                    a.voice.installed.insert(model.id.to_owned());
                    a.prefs.speech.model = model.id.to_owned();
                    a.prefs.save();
                } else {
                    a.voice.failed = Some(model.id)
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn play_audio(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.voice.playing.is_some() {
            self.voice.stop_playback();
            return;
        }
        let Some(audio) = self.voice.audio.clone() else {
            return;
        };
        let done = Arc::<AtomicBool>::default();
        self.voice.playing = Some(done.clone());
        let control = done.clone();
        let job = cx.background_spawn(async move { speech::playback(audio, control) });
        cx.spawn_in(w, async move |app, cx| {
            let result = job.await;
            let _ = app.update(cx, |a, cx| {
                if a.voice
                    .playing
                    .as_ref()
                    .is_some_and(|f| Arc::ptr_eq(f, &done))
                {
                    a.voice.playing = None;
                    if result.is_err() {
                        a.error = tr("speechUnavailable")
                    }
                    cx.notify()
                }
            });
        })
        .detach()
    }
    fn received_speech(&mut self, msg: Event, w: &mut Window, cx: &mut Cx) {
        let Some(op) = self.voice.op.as_mut() else {
            return;
        };
        let target = op.target;
        match msg {
            Event::Recording => op.phase = Phase::Recording,
            Event::Processing => {
                op.phase = Phase::Processing;
                if target == Target::Shortcut {
                    self.show_bot_chat(w, cx)
                }
            }
            Event::Level(n) => op.level = n,
            Event::Audio(audio) => self.voice.audio = Some(audio),
            Event::Failed(key) => {
                self.voice.error = Some((target, tr(key)));
                self.voice.op = None;
                if target == Target::Shortcut {
                    self.show_bot_chat(w, cx)
                }
            }
            Event::Done(text) => {
                self.voice.op = None;
                let draft = match target {
                    Target::Shortcut => {
                        if !text.trim().is_empty() && w.is_window_active() {
                            self.show_bot_chat(w, cx);
                            self.submit_bot(text.trim(), Value::Null, true, false, w, cx);
                        }
                        cx.notify();
                        return;
                    }
                    Target::Test => {
                        self.voice.result = text.clone();
                        None
                    }
                    Target::Bot => self.assistant.draft.clone(),
                    Target::Chat => self.chat.as_ref().map(|s| s.input.clone()),
                    Target::Discussion if self.panel == Some(Panel::Form) && !self.busy => {
                        self.discussion_input().cloned()
                    }
                    Target::Discussion => None,
                };
                if let Some(field) = draft.filter(|_| !text.is_empty()) {
                    field.update(cx, |s, cx| {
                        let value = s.value();
                        s.set_value(
                            if value.is_empty() {
                                text
                            } else if target == Target::Bot {
                                format!("{value}{text}")
                            } else {
                                format!("{value} {text}")
                            },
                            w,
                            cx,
                        );
                        s.focus(w, cx)
                    });
                    if target == Target::Chat {
                        self.save_draft(cx)
                    }
                }
            }
        }
        cx.notify()
    }
    pub(crate) fn voice_press(
        &mut self,
        target: Target,
        key: Option<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Some(op) = &self.voice.op {
            if op.phase == Phase::Recording {
                op.control.stop.store(true, Relaxed)
            } else if op.phase != Phase::Processing {
                self.voice.cancel()
            }
            cx.notify();
            return;
        }
        self.voice.clear();
        let control = Control {
            hands_free: target == Target::Shortcut,
            ..Default::default()
        };
        self.voice.op = Some(Operation {
            target,
            phase: Phase::Loading,
            control: control.clone(),
            level: 0.,
            trigger: key.map(|k| (k, Instant::now())),
        });
        let read = cx.background_spawn(async { inspect() });
        cx.spawn_in(w, async move |app, cx| {
            let (locales, ready) = read.await;
            let Ok(Some(rx)) = app.update_in(cx, |a, w, cx| {
                if control.skip() {
                    return None;
                }
                a.voice.locales = locales;
                a.voice.installed = ready;
                if a.active_speech().is_empty() {
                    a.voice.op = None;
                    if target == Target::Shortcut {
                        a.voice.error = Some((target, String::new()));
                        a.show_bot_chat(w, cx);
                    } else {
                        a.open_voice(w, cx)
                    }
                    return None;
                }
                a.voice.op.as_mut()?.phase = Phase::Permission;
                cx.notify();
                Some(speech::dictate(
                    a.active_speech().into(),
                    a.speech_lang().into(),
                    a.prefs.speech.mic.clone(),
                    target == Target::Test,
                    true,
                    control.clone(),
                ))
            }) else {
                return;
            };
            while let Ok(msg) = rx.recv().await {
                if control.skip()
                    || app
                        .update_in(cx, |a, w, cx| a.received_speech(msg, w, cx))
                        .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.notify()
    }
    pub(crate) fn voice_down(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        let target = if self.panel == Some(Panel::Form) && self.race_discussion_open() && !self.busy
        {
            Target::Discussion
        } else if self.bot_has_focus(w, cx) {
            Target::Bot
        } else if self.chat.is_some() {
            Target::Chat
        } else {
            return;
        };
        self.voice_press(target, Some(key.into()), w, cx)
    }
    pub(crate) fn voice_up(&mut self, key: &str, cx: &mut Cx) {
        let Some(op) = &mut self.voice.op else { return };
        let Some((saved, time)) = &op.trigger else {
            return;
        };
        if key != saved && key != "alt" {
            return;
        }
        let mode = self.prefs.speech.mode.as_str();
        if mode == "hold" || (mode != "toggle" && time.elapsed() >= Duration::from_millis(300)) {
            if op.phase == Phase::Recording {
                op.control.stop.store(true, Relaxed)
            } else if op.phase != Phase::Processing {
                self.voice.cancel()
            }
        } else {
            op.trigger = None
        }
        cx.notify()
    }
    pub(crate) fn voice_blur(&mut self, w: &mut Window, cx: &mut Cx) {
        if !w.is_window_active()
            && let Some(op) = &self.voice.op
        {
            if op.target == Target::Shortcut {
                self.voice.cancel()
            } else if op.phase == Phase::Recording {
                op.control.stop.store(true, Relaxed)
            } else if op.trigger.is_some() && op.phase != Phase::Processing {
                self.voice.cancel()
            }
            cx.notify()
        }
    }
}

const WHISPER: &str = "en zh de es ru ko fr ja pt tr pl ca nl ar sv it id hi fi vi he uk el ms cs ro da hu ta no th ur hr bg lt la mi ml cy sk te fa lv bn sr az sl kn et mk br eu is hy ne mn bs kk sq sw gl mr pa si km sn yo so af oc ka be tg sd gu am yi lo uz fo ht ps tk nn mt sa lb my bo tl mg as tt haw ln ha ba jw su";
impl Cala {
    pub(crate) fn voice_control(
        &self,
        target: Target,
        owner: Option<&session::Chat>,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        // Only the focused split pane owns the current recording. Switching
        // panes cancels its operation in save_pane before the next click.
        let current = owner.is_none_or(|ch| self.chat.as_ref().is_some_and(|a| a.id == ch.id));
        let active = self
            .voice
            .op
            .as_ref()
            .filter(|s| current && s.target == target);
        let state = active.map(|op| &op.phase);
        let recording = state == Some(&Phase::Recording);
        let disabled = (active.is_some() && !recording)
            || owner.is_some_and(|ch| {
                self.outbox.sending.contains(&ch.id)
                    || self.board.task(&ch.id).s("status") == "queued"
            });
        let mut buttons = row()
            .gap(px(if target == Target::Test { 6. } else { 8. }))
            .flex_none();
        let glyph = match state {
            Some(Phase::Recording) => "square",
            Some(_) => "loader-circle",
            None => "mic",
        };
        let title = tr(match state {
            Some(Phase::Recording) => "stopRecording",
            Some(Phase::Permission) => "allowMicrophone",
            Some(Phase::Loading) => "preparingSpeechModel",
            Some(Phase::Processing) => "transcribing",
            None => "voiceInput",
        });
        if target == Target::Test {
            let off = disabled || self.active_speech().is_empty();
            buttons = buttons.child(
                button(
                    "voice-test",
                    tr(if recording { "stop" } else { "test" }),
                    false,
                    c,
                    cx,
                    move |a, w, cx| {
                        if !off {
                            a.voice_press(target, None, w, cx)
                        }
                    },
                )
                .font_weight(FontWeight::NORMAL)
                .w(px(76.))
                .h(px(34.))
                .rounded_full()
                .border_0()
                .bg(c.selected)
                .justify_center()
                .when(off, |v| v.opacity(0.5)),
            )
        } else {
            if let Some(op) = active.filter(|_| recording) {
                buttons = buttons.child(row().gap(px(2.)).children([0.4, 0.7, 1., 0.6, 0.9].map(
                    |f| {
                        div()
                            .w(px(2.))
                            .h(px(3. + op.level * f * 22.))
                            .rounded_full()
                            .bg(c.accent)
                    },
                )))
            }
            buttons = buttons.child(
                action("dictate", cx, move |a, w, cx| {
                    if !disabled {
                        a.voice_press(target, None, w, cx)
                    }
                })
                .size(px(32.))
                .rounded_full()
                .justify_center()
                .tool_label(title)
                .when(disabled, |v| {
                    v.tab_stop(false).cursor_default().opacity(0.5)
                })
                .when(!disabled, |v| v.hover(move |s| s.bg(c.selected)))
                .child(icon(
                    glyph,
                    if recording { 17. } else { 18. },
                    if recording { c.red } else { c.sub },
                )),
            )
        }
        if active.is_some() {
            buttons = buttons.child(
                tool("cancel-voice", "x", c, cx, |a, _, _| a.voice.cancel())
                    .tool_label(tr("cancelRecording"))
                    .size(px(if target == Target::Test { 24. } else { 32. }))
                    .rounded_full(),
            );
        }
        buttons
    }
    pub(crate) fn voice_error(&self, target: Target) -> Option<Div> {
        self.voice
            .error
            .as_ref()
            .filter(|(t, _)| *t == target)
            .map(|(_, s)| label(s.clone(), ty::CONTROL, self.colors.red).px(px(8.)))
    }
    pub(crate) fn voice_menu(&self, k: &str, cx: &Cx) -> Div {
        let c = self.colors;
        let mut list = col().flex_none().gap(px(2.));
        let key = k.to_owned();
        let native = self.active_speech() == "apple";
        let (options, current) = match k {
            "mic" => {
                let mut items = vec![(String::new(), tr("systemDefaultMicrophone"))];
                items.extend(self.voice.devices.clone());
                (items, self.prefs.speech.mic.as_str())
            }
            "mode" => (
                vec![
                    ("auto".into(), tr("dictationAuto")),
                    ("hold".into(), tr("dictationHold")),
                    ("toggle".into(), tr("dictationToggle")),
                ],
                first(&self.prefs.speech.mode, "auto"),
            ),
            _ => {
                let choices = if native {
                    self.voice.locales.clone()
                } else {
                    WHISPER.split_ascii_whitespace().map(String::from).collect()
                };
                let mut items = choices
                    .into_iter()
                    .map(|v| {
                        let name = speech::locale_name(&v, &self.prefs.locale);
                        (v, name)
                    })
                    .collect::<Vec<_>>();
                items.sort_by(|a, b| a.1.cmp(&b.1));
                if !native {
                    items.insert(0, ("auto".into(), tr("speechAuto")))
                }
                (items, self.speech_lang())
            }
        };
        for (i, (value, display)) in options.into_iter().enumerate() {
            let key = key.clone();
            let selected = current == value;
            list = list.child(
                action(("speech-pick", i), cx, move |a, w, cx| {
                    a.voice.cancel();
                    let result = match key.as_str() {
                        "mic" => &mut a.prefs.speech.mic,
                        "mode" => &mut a.prefs.speech.mode,
                        _ if native => &mut a.prefs.speech.native,
                        _ => &mut a.prefs.speech.language,
                    };
                    *result = value.clone();
                    a.prefs.save();
                    a.dismiss(w, cx)
                })
                .h(px(33.))
                .px(px(10.))
                .rounded(px(6.))
                .gap(px(8.))
                .flex_none()
                .hover(move |v| v.bg(c.selected))
                .child(label(display, ty::BODY, c.text).flex_1())
                .when(selected, |v| v.child(icon("check", 14., c.text))),
            );
        }
        list
    }
    pub(crate) fn voice_settings(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let mut body = col().w_full().flex_none();
        let mut models = settings::box_view(c).rounded(px(12.));
        // Match the settings container's grid. Below 520px put the feature
        // on a second line and keep both the size and install action visible.
        let compact = self.stage_width(w) - 270. <= 520.;
        let grid = || {
            row()
                .gap(px(if compact { 6. } else { 8. }))
                .px(px(if compact { 10. } else { 16. }))
                .flex_none()
        };
        let action_width = px(if compact { 70. } else { 76. });
        let size_cell = |cell: Div| {
            if compact {
                cell.w(px(78.)).flex_none()
            } else {
                cell.flex_1().flex_grow(0.6).min_w(px(72.))
            }
        };
        let name_cell = |cell: Div| cell.flex_1().flex_grow(1.4).min_w_0();
        let header = grid()
            .h(px(34.))
            .child(name_cell(label(tr("speechName"), ty::CAPTION, c.sub)))
            .when(!compact, |v| {
                v.child(label(tr("speechFeature"), ty::CAPTION, c.sub).flex_1())
            })
            .child(size_cell(
                label(tr("modelSize"), ty::CAPTION, c.sub).text_right(),
            ))
            .child(div().w(action_width).flex_none());
        models = models.child(header);
        let items = std::iter::once(&APPLE)
            .filter(|_| !self.voice.locales.is_empty())
            .chain(MODELS.iter());
        for (i, model) in items.enumerate() {
            let active = self.active_speech() == model.id;
            let ready = self.voice.installed.contains(model.id);
            let disabled = !ready && self.voice.download.is_some();
            let loading = self.voice.download.as_ref().filter(|d| d.id == model.id);
            let failed = self.voice.failed == Some(model.id);
            let size = if model.bytes == 0 {
                "—".into()
            } else {
                format!("{:.1} MB", model.bytes as f64 / 1048576.)
            };
            let name = label(model.name, ty::FIELD_ACTION, c.text);
            let feature = label(tr(model.feature), ty::CAPTION, c.sub);
            let mut line = grid()
                .h(px(if compact { 59. } else { 45. }))
                .border_t_1()
                .border_color(c.line)
                .when(active, |v| {
                    v.bg(if c.dark {
                        rgba(0x24988512).into()
                    } else {
                        c.selected
                    })
                });
            line = if compact {
                line.child(name_cell(col().gap(px(4.)).child(name).child(feature)))
            } else {
                line.child(name_cell(name)).child(feature.flex_1())
            };
            if let Some(dl) = loading {
                let t = dl.progress.load(Relaxed) as f32 / model.bytes as f32;
                line = line
                    .child(
                        size_cell(div())
                            .h(px(5.))
                            .bg(c.selected)
                            .rounded_full()
                            .child(div().h_full().w(relative(t)).bg(c.accent).rounded_full()),
                    )
                    .child(
                        row().justify_end().w(action_width).flex_none().child(
                            tool(("cancel-model", i), "x", c, cx, move |a, w, cx| {
                                a.use_speech(model, w, cx)
                            })
                            .tool_label(tr("cancelDownload")),
                        ),
                    );
            } else {
                line = line.child(size_cell(label(size, ty::CAPTION, c.sub).text_right()));
                let end = row().w(action_width).flex_none().justify_end().gap(px(5.));
                line = line.child(if active {
                    end.child(icon("check", 14., c.done)).child(label(
                        tr("speechUsing"),
                        ty::CAPTION,
                        c.done,
                    ))
                } else {
                    end.child(
                        button(
                            ("model", i),
                            tr(if ready {
                                "speechUse"
                            } else if failed {
                                "retry"
                            } else {
                                "install"
                            }),
                            false,
                            c,
                            cx,
                            move |a, w, cx| {
                                if !disabled {
                                    a.use_speech(model, w, cx)
                                }
                            },
                        )
                        .font_weight(FontWeight::MEDIUM)
                        .border_color(c.line)
                        .w(px(58.))
                        .h(px(28.))
                        .rounded(px(7.))
                        .px(px(4.))
                        .justify_center()
                        .when(disabled, |v| v.tab_stop(false).opacity(0.4)),
                    )
                })
            }
            models = models.child(line);
            if failed {
                models = models.child(
                    label(tr("installationFailedRetry"), ty::CONTROL, c.red)
                        .px(px(16.))
                        .pb(px(6.)),
                )
            }
        }
        let language = self.speech_lang();
        let code = if language == "auto" {
            tr("speechAuto")
        } else {
            speech::locale_name(language, &self.prefs.locale)
        };
        let mode = tr(match self.prefs.speech.mode.as_str() {
            "hold" => "dictationHold",
            "toggle" => "dictationToggle",
            _ => "dictationAuto",
        });
        for (key, name, selected) in [
            ("locale", "speechLanguage", code),
            ("mode", "dictationMode", mode),
        ] {
            models = models.child(
                row()
                    .h(px(45.))
                    .px(px(16.))
                    .border_t_1()
                    .border_color(c.line)
                    .flex_none()
                    .child(label(tr(name), ty::FIELD, c.text))
                    .child(spacer())
                    .child(
                        action(key, cx, move |a, w, cx| {
                            a.show(Panel::Preference(format!("voice:{key}")), w, cx)
                        })
                        .rounded(px(9.))
                        .border_1()
                        .border_color(c.line)
                        .gap(px(8.))
                        .px(px(9.))
                        .h(px(28.))
                        .hover(move |s| s.bg(c.selected))
                        .child(label(selected, ty::CONTROL, c.text))
                        .child(icon("chevron-down", 13., c.sub)),
                    ),
            );
        }
        let mic = self
            .voice
            .devices
            .iter()
            .find(|(id, _)| id == &self.prefs.speech.mic)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| tr("systemDefaultMicrophone"));
        body = body
            .child(label(tr("speechModel"), ty::SECTION, c.text).mb(px(16.)))
            .child(models)
            .child(
                label(tr("microphone"), ty::FORM_LABEL, c.text)
                    .mt(px(24.))
                    .mb(px(11.)),
            )
            .child(
                action("mic-list", cx, |a, w, cx| {
                    a.show(Panel::Preference("voice:mic".into()), w, cx)
                })
                .bg(c.card)
                .rounded(px(12.))
                .border_1()
                .border_color(c.line)
                .px(px(16.))
                .h(px(42.))
                .child(label(mic, ty::CONTROL, c.text).flex_1())
                .child(icon("chevron-down", 15., c.sub)),
            );
        if self.voice.mic_error {
            body = body.child(
                row()
                    .child(label(
                        tr("couldNotReadMicrophoneDevices"),
                        ty::CONTROL,
                        c.red,
                    ))
                    .child(
                        tool("devices-retry", "refresh-cw", c, cx, Self::open_voice)
                            .tool_label(tr("retry")),
                    ),
            )
        }
        let level = self.voice.op.as_ref().map_or(0., |op| op.level);
        let mut test = row()
            .px(px(16.))
            .min_h(px(52.))
            .bg(c.card)
            .border_1()
            .border_color(c.line)
            .rounded(px(12.))
            .gap(px(8.));
        if self.voice.result.is_empty() {
            test = test.child(row().flex_1().gap(px(4.)).children((0..32).map(|i| {
                let factor = (i as f32 * 1.7).sin().powi(2);
                div()
                    .rounded_full()
                    .w(px(3.))
                    .h(px(3. + level * (8. + 18. * factor)))
                    .bg(c.accent.opacity(0.60))
            })))
        } else {
            test = test.child(
                div()
                    .flex_1()
                    .text_size(ty::BODY.size())
                    .py(px(8.))
                    .child(self.voice.result.clone()),
            )
        }
        if self.voice.audio.is_some() {
            test = test.child(
                tool(
                    "play-audio",
                    if self.voice.playing.is_some() {
                        "square"
                    } else {
                        "play"
                    },
                    c,
                    cx,
                    Self::play_audio,
                )
                .tool_label(if self.voice.playing.is_some() {
                    tr("stop")
                } else {
                    match &*gpui_component::locale() {
                        "zh-CN" | "zh-TW" => "播放",
                        "fr" => "Lire",
                        "es" => "Reproducir",
                        "ko" => "재생",
                        "ja" => "再生",
                        _ => "Play",
                    }
                    .to_owned()
                }),
            )
        }
        body.child(
            label(tr("testMicrophone"), ty::SECTION, c.text)
                .mt(px(20.))
                .mb(px(16.)),
        )
        .child(test.child(self.voice_control(Target::Test, None, cx)))
        .children(self.voice_error(Target::Test))
    }
}

impl Voice {
    pub(crate) fn armed(&self) -> bool {
        self.op
            .as_ref()
            .is_some_and(|op| op.target == Target::Shortcut)
    }
    pub(crate) fn clear_bot_error(&mut self) {
        if matches!(self.error, Some((Target::Shortcut, _))) {
            self.error = None
        }
    }
}
impl Cala {
    pub(crate) fn bot_dictate(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.voice.armed() {
            self.voice.cancel();
            cx.notify();
            return;
        }
        if !self.voice.has_audio() && !self.assistant.sending {
            self.voice_press(Target::Shortcut, None, w, cx)
        }
    }
    pub(crate) fn bot_recording(&self, cx: &Cx) -> Option<Stateful<Div>> {
        let op = self
            .voice
            .op
            .as_ref()
            .filter(|o| o.target == Target::Shortcut)?;
        let c = self.colors;
        let mut cancel = action("stop-shortcut", cx, |a, _, _| a.voice.cancel())
            .gap(px(6.))
            .h(px(36.))
            .px(px(8.))
            .tool_label(tr("cancelRecording"));
        if op.phase == Phase::Recording {
            let power = if cx.reduce_motion() {
                1.
            } else {
                (op.level * 2.).min(1.)
            };
            cancel = cancel.child(row().gap(px(2.)).children([8., 14., 10., 18., 13., 9.].map(
                |height| {
                    div()
                        .w(px(3.))
                        .h(px(4. + (height - 4.) * power))
                        .bg(c.accent)
                        .rounded_full()
                },
            )))
        }
        Some(cancel.child(icon("x", 15., c.accent)))
    }
    pub(crate) fn recording_glow(&self, cx: &Cx) -> Option<Div> {
        let op = self
            .voice
            .op
            .as_ref()
            .filter(|o| o.target == Target::Shortcut && o.phase == Phase::Recording)?;
        let amount = if cx.reduce_motion() {
            0.72
        } else {
            0.52 + 0.42 * op.level
        };
        let mut glow = div()
            .absolute()
            .inset_0()
            .rounded(px(18.))
            .overflow_hidden();
        for (index, color) in [0x16ffe5, 0xcbaaff, 0xffaabb, 0x65d5ff]
            .into_iter()
            .enumerate()
        {
            let edge = div().absolute().bg(linear_gradient(
                index as f32 * 90. + 180.,
                linear_color_stop(rgb(color).opacity(amount), 0.),
                linear_color_stop(rgb(color).opacity(0.), 1.),
            ));
            glow = glow.child(match index {
                0 => edge.top_0().w_full().h(px(26.)),
                1 => edge.right_0().h_full().w(px(25.)),
                2 => edge.bottom_0().w_full().h(px(24.)),
                _ => edge.left_0().h_full().w(px(22.)),
            });
        }
        Some(
            glow.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(18.))
                    .border_2()
                    .border_color(rgb(0x89f5ed)),
            ),
        )
    }
    pub(crate) fn bot_voice_notice(&self, cx: &Cx) -> Option<Div> {
        let c = self.colors;
        if self
            .voice
            .op
            .as_ref()
            .is_some_and(|op| op.target == Target::Shortcut && op.phase == Phase::Processing)
        {
            return Some(label(tr("transcribing"), ty::BODY, c.sub));
        }
        let (_, error) = self
            .voice
            .error
            .as_ref()
            .filter(|(target, _)| *target == Target::Shortcut)?;
        Some(
            col()
                .gap(px(6.))
                .when(!error.is_empty(), |v| {
                    v.child(label(error.clone(), ty::BODY, c.red))
                })
                .child(
                    action("shortcut-setup", cx, |a, w, cx| {
                        a.close_bot(w, cx);
                        a.open_voice(w, cx)
                    })
                    .gap(px(4.))
                    .child(icon("mic-off", 15., c.accent))
                    .child(label(tr("botVoiceSetup"), ty::BODY, c.accent)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn switching_drafts_cancels_only_the_recording_that_owned_the_control() {
        use super::*;
        let mut voice = Voice::default();
        let control = Control::default();
        voice.op = Some(Operation {
            target: Target::Chat,
            phase: Phase::Recording,
            control: control.clone(),
            level: 0.,
            trigger: None,
        });
        assert!(voice.dictating(Target::Chat));
        assert!(!voice.dictating(Target::Bot));
        voice.clear();
        assert!(control.skip());
        assert!(!voice.dictating(Target::Chat));
    }
    #[test]
    fn system_language() {
        let list = ["zh_CN".into(), "zh_TW".into(), "en_US".into()];
        assert_eq!(super::preferred(&list, "", "zh-TW"), Some("zh_TW"));
        assert_eq!(super::preferred(&list, "", "en"), Some("en_US"));
        assert_eq!(super::preferred(&list, "zh_CN", "en"), Some("zh_CN"));
    }
}
