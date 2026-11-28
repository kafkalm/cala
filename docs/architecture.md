# Backend architecture

One Rust host owns persistent state and Agent CLI processes. UI and Channel adapters are clients. Closing an app must not stop agent work.

```text
Official apps / messaging channels (planned)
                │
      Authenticated HTTP API + event polling
                │
     Project → Topic → Task → Session
                │
         Codex CLI adapter
```

The Cargo workspace currently contains one `cala-host` binary:

- `main.rs`: startup, configuration, authentication, HTTP handlers, graceful shutdown.
- `db.rs`: SQLite schema, snapshots, event log, task state transitions and workdir exclusion.
- `runner.rs`: Codex JSONL protocol, structured outcome, explicit thread continuation, timeout and Unix process cleanup.

SQLite foreign keys enforce Project/Topic/Task ownership and one Session per Task. State transitions and their lifecycle events commit together. A transaction claims each execution and rejects simultaneous work in overlapping canonical directories. An exclusive data-directory lock prevents two hosts operating on one database. Startup changes leftover `running` tasks to `interrupted`; nothing is automatically rerun.

Task identity, host Session identity, and provider continuation identity are distinct. The adapter persists `thread.started.thread_id` before storing subsequent CLI events. A provider cannot replace a Task's recorded thread. CLI output is bounded per event/result, and all CLI invocations use direct argument arrays and piped stdin, never a shell.

The first adapter uses Codex `exec`, followed by `exec resume <stored-thread-id>`. Human judgment is represented by a structured `needs_input` outcome; the reply endpoint supplies the next prompt in that same provider thread. This is not a general provider tool-approval implementation.

The API has one shared user/token, binds to loopback by default, and has no dependency on a frontend framework. Use authenticated HTTPS/private networking for remote transport. Native clients, device pairing, channels and monitoring are subsequent slices.

Before production: schema migrations, crash-time process reconciliation, event retention and list pagination, cancellation, isolated worktrees, provider compatibility tests, and live-agent acceptance tests. Current automated coverage uses a deterministic CLI fixture; real agent execution is not yet acceptance-tested in this repository.
