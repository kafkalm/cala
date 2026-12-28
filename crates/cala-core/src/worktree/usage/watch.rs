// One FSEvents stream for all live checkouts, started on first use. The
// callback only invalidates measurements, even during a large build.
use anyhow::Result;
use notify::{Config, Event, PathOp, RecommendedWatcher, Watcher};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Watch {
    stream: Option<RecommendedWatcher>,
    clean: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Watch {
    pub fn track(&mut self, paths: &HashSet<PathBuf>) {
        if paths.is_empty() || self.update(paths).is_err() {
            self.stream = None;
            self.clean.lock().unwrap().clear();
        } else {
            self.clean.lock().unwrap().retain(|p| paths.contains(p));
        }
    }

    pub fn unchanged(&self, path: &Path) -> bool {
        self.clean.lock().unwrap().contains(path)
    }

    // Only rearm when a walk starts. Keep writes during the walk or cooldown
    // pending until the next measurement.
    pub fn arm(&self, path: &Path) {
        if self.stream.is_some() {
            self.clean.lock().unwrap().insert(path.to_owned());
        }
    }

    fn update(&mut self, paths: &HashSet<PathBuf>) -> Result<()> {
        if self.stream.is_none() {
            let clean = self.clean.clone();
            self.stream = Some(RecommendedWatcher::new(
                move |event| invalidate(&mut clean.lock().unwrap(), event),
                Config::default().with_fsevent_latency(Duration::from_millis(150)),
            )?);
        }
        let stream = self.stream.as_mut().unwrap();
        let watched: HashSet<_> = stream
            .watched_paths()?
            .into_iter()
            .map(|w| w.path)
            .collect();
        let remove = watched.difference(paths).map(PathOp::unwatch);
        let add = paths.difference(&watched).map(PathOp::watch_recursive);
        stream.update_paths(remove.chain(add).collect())?;
        Ok(())
    }
}

fn invalidate(clean: &mut HashSet<PathBuf>, event: notify::Result<Event>) {
    match event {
        Ok(event) if !event.need_rescan() => {
            for path in event.paths {
                for parent in path.ancestors() {
                    clean.remove(parent);
                }
            }
        }
        _ => clean.clear(),
    }
}

#[test]
fn dropped_events_discard_all_measurements() {
    let mut clean = HashSet::from([PathBuf::from("a"), PathBuf::from("b")]);
    let dropped = Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan);
    invalidate(&mut clean, Ok(dropped));
    assert!(clean.is_empty());
}
