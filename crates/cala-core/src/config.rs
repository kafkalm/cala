use super::*;
pub async fn load() -> Result<(Arc<App>, std::fs::File)> {
    let data = cala_core::data_dir()?;
    fs::create_dir_all(&data)?;
    let data = data.canonicalize()?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("host.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .context("Another Cala host is using this data directory")?;
    let token_path = data.join("token");
    let token = match std::env::var("CALA_TOKEN") {
        Ok(token) => token,
        Err(_) if token_path.exists() => fs::read_to_string(&token_path)?.trim().into(),
        Err(_) => {
            let token = format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            let mut opts = OpenOptions::new();
            opts.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            use std::io::Write;
            opts.open(&token_path)?.write_all(token.as_bytes())?;
            token
        }
    };
    anyhow::ensure!(
        token.len() >= 32,
        "CALA_TOKEN must contain at least 32 characters"
    );
    let db = Db::open(&data.join("cala.sqlite"), &data.join("inspiration"))?;
    crate::agents::registry::load(&db)?;
    let worktrees = worktree::Worktrees::default();
    let inspiration_dirs = {
        let conn = db.0.lock().unwrap();
        let mut query = conn
            .prepare("SELECT p.workdir FROM projects p JOIN spaces s ON s.inspiration_id=p.id")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for directory in inspiration_dirs {
        worktrees
            .ensure_inspiration(std::path::Path::new(&directory))
            .await?;
    }
    db.recover_peer_operations()?;
    db.tasks().recover()?;
    let startup_event_id =
        db.0.lock()
            .unwrap()
            .query_row("SELECT coalesce(max(id),0) FROM events", [], |r| r.get(0))?;
    let (shutdown, _) = watch::channel(false);
    let app = Arc::new(App {
        pairing_lan: std::sync::Mutex::new(None),
        peers: peers::Peers::open(&data)?,
        remote: remote::Remote::load(&data)?,
        awake: Default::default(),
        compress_sessions: Default::default(),
        db,
        ports: Default::default(),
        terminals: Default::default(),
        devices_revoked: watch::channel(()).0,
        browsers: Default::default(),
        extensions: Default::default(),
        extension_changes: Default::default(),
        data,
        token,
        device_activity: Default::default(),
        cli_sessions: Default::default(),
        mcp: agent_mcp::Hub::start().await?,
        bot_updates: Default::default(),
        bot_processes: Default::default(),
        bot_home_processes: crate::agents::BotProcessPool::home(),
        bot_context_reads: Default::default(),
        bot_streams: Default::default(),
        bot_revision: tokio::sync::watch::channel(1).0,
        agent_probes: Default::default(),
        model_catalogs: Default::default(),
        provider_usage: Default::default(),
        agent_installs: Default::default(),
        subscription_drafts: Default::default(),
        subscription_logins: Default::default(),
        session_idle_secs: std::env::var("CALA_SESSION_IDLE_SECS")
            .unwrap_or_else(|_| "600".into())
            .parse()
            .context("CALA_SESSION_IDLE_SECS must be a non-negative integer")?,
        shutdown,
        criteria_drafts: Default::default(),
        topic_start: Default::default(),
        processes: Default::default(),
        sessions: Default::default(),
        startup_event_id,
        side_chats: Default::default(),
        radar_analyses: Default::default(),
        worktrees,
        disk_scan: Default::default(),
        default_cleanup_minutes: std::env::var("CALA_WORKTREE_RETENTION_DAYS")
            .ok()
            .map(|days| days.parse::<std::num::NonZeroU32>())
            .transpose()
            .context("CALA_WORKTREE_RETENTION_DAYS must be a positive whole number")?
            .map_or(120, |days| i64::from(days.get()) * 1440),
        slack: Default::default(),
        feishu: Default::default(),
    });
    Ok((app, lock))
}
