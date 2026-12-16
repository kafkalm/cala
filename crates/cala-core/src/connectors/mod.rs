pub(crate) mod feishu;
pub(crate) mod install;
pub(crate) mod slack;

use crate::App;
use std::{sync::Arc, time::Duration};
use tokio::{
    process::{Child, Command},
    time::Instant,
};

// A worker belongs to an account until stop removes it from the owning map.
// Check exit and relaunch under the same lock as stop, including during backoff.
struct Process {
    command: Command,
    child: Option<Child>,
    started: Instant,
    retry: Option<Instant>,
    delay: Duration,
}

impl Process {
    fn new(command: Command) -> Self {
        Self {
            command,
            child: None,
            started: Instant::now(),
            retry: None,
            delay: Duration::from_secs(1),
        }
    }
    fn start(&mut self) -> std::io::Result<()> {
        self.started = Instant::now();
        self.retry = None;
        self.child = Some(self.command.spawn()?);
        Ok(())
    }
    fn running(&mut self) -> std::io::Result<bool> {
        if let Some(child) = self.child.as_mut() {
            if child.try_wait()?.is_none() {
                return Ok(true);
            }
            self.child = None;
        }
        Ok(false)
    }
    fn supervise(
        &mut self,
        enabled: impl FnOnce() -> bool,
        prepare: impl FnOnce() -> std::io::Result<()>,
    ) {
        if !matches!(self.running(), Ok(false)) || !enabled() {
            return;
        }
        let now = Instant::now();
        if let Some(at) = self.retry {
            if at > now {
                return;
            }
            if let Err(e) = prepare().and_then(|_| self.start()) {
                eprintln!("Connector restart: {e}");
            } else {
                return;
            }
        } else if self.started.elapsed() >= Duration::from_secs(60) {
            self.delay = Duration::from_secs(1);
        }
        self.retry = Some(now + self.delay);
        self.delay = (self.delay * 2).min(Duration::from_secs(60));
    }
}

pub async fn supervise(app: Arc<App>) {
    let mut shutdown = app.shutdown.subscribe();
    while !*shutdown.borrow() {
        tokio::select! {
            _=shutdown.changed()=>break,
            _=tokio::time::sleep(Duration::from_secs(1))=>{
                app.feishu.supervise(&app.data);
                app.slack.supervise();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn crashed_workers_back_off_but_a_healthy_run_resets_the_delay() {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.arg("--list").stdout(std::process::Stdio::null());
        let mut process = Process::new(command);
        process.supervise(|| false, || unreachable!());
        assert!(process.retry.is_none());
        let tick = |process: &mut Process| process.supervise(|| true, || Ok(()));
        for delay in [1, 2, 4, 8, 16, 32, 60, 60] {
            tick(&mut process);
            assert_eq!(
                process.retry,
                Some(Instant::now() + Duration::from_secs(delay))
            );
            tokio::time::advance(Duration::from_secs(delay)).await;
            tick(&mut process);
            process.child.as_mut().unwrap().wait().await.unwrap();
        }
        tokio::time::advance(Duration::from_secs(60)).await;
        tick(&mut process);
        assert_eq!(process.retry, Some(Instant::now() + Duration::from_secs(1)));
    }
}
