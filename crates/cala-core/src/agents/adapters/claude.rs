use super::*;
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: None,
    id: "claude",
    command: "claude",
    protocol: Protocol::Claude,
    modes: &["ask_for_approval", "approve_for_me", "full_access"],
    api_sources: &["anthropic", "openrouter"],
    compact: true,
    handoff_on_model_change: false,
    meter: None,
    catalog: Catalog::Rpc(&[
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
    ]),
    native_quota: None,
    guide: "https://code.claude.com/docs/en/setup",
    install: "curl -fsSL https://claude.ai/install.sh | bash",
    update: |_| Some("claude update"),
    cask: |path| {
        Some(
            if path
                .components()
                .any(|c| c.as_os_str() == "claude-code@latest")
            {
                "brew upgrade --cask claude-code@latest"
            } else {
                "brew upgrade --cask claude-code"
            },
        )
    },
    distribution: Distribution::Cli(|client, _| {
        Box::pin(async move {
            let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| Path::new(&p).join(".claude")));
            let settings = dir
                .and_then(|p| std::fs::read(p.join("settings.json")).ok())
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            let channel = if settings
                .as_ref()
                .is_some_and(|s| s["autoUpdatesChannel"] == "stable")
            {
                "stable"
            } else {
                "latest"
            };
            let url = format!("https://downloads.claude.ai/claude-code-releases/{channel}");
            versions::version(
                &client
                    .get(url)
                    .send()
                    .await?
                    .error_for_status()?
                    .text()
                    .await?,
            )
        })
    }),
    launch: |ctx| {
        let Launch {
            mode: permission_mode,
            thread,
            resume,
            effort: reasoning_effort,
            model,
            bridge,
            env,
            ..
        } = ctx;
        let mut args = vec![
            "--print",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-mode",
            match permission_mode {
                "approve_for_me" => "auto",
                "full_access" => "bypassPermissions",
                _ => "default",
            },
            "--permission-prompt-tool",
            "stdio",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        args.push(format!(
            "--{}={thread}",
            if resume { "resume" } else { "session-id" }
        ));
        if let Some(project) = ctx.project.filter(|_| !resume) {
            args.push(format!("--name={} · {}", project.name, project.title));
        }
        if let Some(tier) = ctx.service_tier {
            args.extend([
                "--settings".into(),
                serde_json::json!({"fastMode":tier=="fast"}).to_string(),
            ]);
        }
        if let Some(effort) = reasoning_effort {
            args.extend(["--effort".into(), effort.into()]);
        }
        if let Some(model) = model {
            args.extend(["--model".into(), model.into()]);
        }
        if env
            .iter()
            .any(|(name, value)| name == "CALA_ROLE" && value == "bot")
        {
            // Bot has no interactive Shell permission panel. Scope its native tool
            // to the session CLI. Core still handles user confirmation on writes.
            args.extend([
                "--tools".into(),
                "Bash".into(),
                "--allowedTools".into(),
                "Bash(cala:*)".into(),
                "--strict-mcp-config".into(),
            ]);
            if bridge.is_some_and(|b| b.name() == "cala_ui") {
                args.extend(["--allowedTools".into(), "mcp__cala_ui__*".into()]);
            }
        } else if bridge.is_none() {
            args.extend([
                "--tools".into(),
                String::new(),
                "--strict-mcp-config".into(),
                "--no-session-persistence".into(),
            ]);
        }
        if let Some(bridge) = bridge {
            args.extend([
                "--mcp-config".into(),
                json!({"mcpServers":{(bridge.name()):bridge.claude()}}).to_string(),
            ]);
        }
        Ok(args)
    },
};
