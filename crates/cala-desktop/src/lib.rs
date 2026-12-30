//! Desktop composition root. See README.md for the feature and state boundaries.
mod activity;
mod ancestry;
mod api;
mod application;
mod archive;
mod attachment;
mod board;
mod bot;
mod browser;
#[cfg(target_os = "macos")]
mod buffers;
mod cards;
mod changes;
mod completion;
mod configuration;
mod context_meter;
mod conversation;
mod delivery;
mod directory;
mod asset;
mod document;
mod emoji;
mod execution;
mod explorer;
mod extensions;
mod file_picker;
mod forms;
mod forward;
mod git;
mod inspection;
mod links;
mod menus;
mod metrics;
mod model;
mod navigation;
mod panels;
mod parallel;
mod pdf;
mod planner;
mod preferences;
mod pty;
mod race;
mod related;
mod requests;
mod resources;
mod rich;
mod search;
mod session;
mod settings;
mod shell;
mod shortcuts;
mod side;
mod sources;
mod speech;
mod statistics;
#[cfg(any(target_os = "macos", cala_gtk))]
mod surface;
mod syntax;
mod telemetry;
mod terminal;
mod tools;
mod topic;
mod transcript;
mod ui;
mod voice;
#[cfg(cala_gtk)]
mod wayland;
mod workspace;
#[cfg(target_os = "linux")]
mod xim;

use api::*;
use gpui::{prelude::*, *};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
};
use model::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    time::Duration,
};
use ui::*;

use file_picker::PathChoice;
use preferences::Preferences;
use shell::{BoardLayer, ChatLayer, Page, Panel};

#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use application::display::change as display_event;
#[doc(hidden)]
pub use inspection::*;

type Cx<'a> = Context<'a, Cala>;

struct Cala {
    prefs: Preferences,
    side_questions: HashMap<String, side::Pending>,
    shortcut_conflict: bool,
    #[cfg(target_os = "linux")]
    portal_key: Option<(String, Task<()>)>,
    deferred_command: Option<application::Command>,
    _key_listener: Subscription,
    held_actions: HashSet<String>,
    outbox: delivery::Outbox,
    voice: voice::Voice,
    colors: Colors,
    focus: FocusHandle,
    panel_focus: FocusHandle,
    core: Option<Core>,
    error: String,
    sync: workspace::SyncState,
    spaces: Value,
    board: Board,
    board_layer: Entity<BoardLayer>,
    chat_layer: Entity<ChatLayer>,
    session_motion: Option<session::SessionMotion>,
    session_origin: Option<(String, FocusHandle)>,
    rail: directory::SessionRail,
    details: HashMap<String, extensions::Details>,
    board_layout: board::Layout,
    receipts: Vec<topic::Receipt>,
    stacks: HashMap<String, directory::Stack>,
    collapsed: HashSet<String>,
    expanded: HashSet<String>,
    roster_motion: Option<cards::RosterMotion>,
    page: Page,
    panel: Option<Panel>,
    bot: bool,
    race: Option<race::Comparison>,
    race_action: Option<race::RaceAction>,
    monitor: resources::Monitor,
    quota: metrics::Quota,
    stats: statistics::Statistics,
    brief: statistics::Brief,
    reveal_round: Option<(String, String)>,
    selected_race: HashMap<String, usize>,
    query: Entity<InputState>,
    goto: search::Search,
    meter: telemetry::Meter,
    archived: Option<archive::Archive>,
    session_delete: git::SessionDelete,
    project_history: archive::ProjectHistory,
    queries: workspace::Queries,
    form: forms::Form,
    completions: completion::Choices,
    navigation: navigation::Navigation,
    popup: panels::Popup,
    assistant: bot::Assistant,
    planner: planner::Planner,
    preferences: settings::Settings,
    global_tools: bool,
    tools: tools::Tools,
    parked_terminals: HashMap<String, tools::ParkedTerminals>,
    unsaved: HashMap<(String, String), Entity<document::Document>>,
    pending_exit: Option<application::Exit>,
    exit_observer: Option<Subscription>,
    resize: Option<tools::DragLayout>,
    chat: Option<session::Chat>,
    split: Option<parallel::Split>,
    busy: bool,
}

pub fn run(ready: impl FnOnce(WindowHandle<Root>, &mut App) + 'static) -> std::io::Result<()> {
    // A macOS process can close and reopen its window. Keep ownership across both.
    let _writer = preferences::lock(&data_dir())?;
    application::run(ready);
    Ok(())
}
