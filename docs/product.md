# Product foundation

## Purpose

A personal, remote-first workspace for existing Agent CLIs. The host runs on a user's computer or cloud machine. Official apps and messaging channels operate on the same host-owned state.

## Domain model

```text
Project (including the default Inspiration project)
└── Topic — a goal or idea
    ├── Task → one Session
    └── Task → one Session
```

- A Topic can contain multiple parallel Tasks. Each Task has exactly one logical Session. Continuing a conversation continues that Session.
- Exploration and execution are behaviors of a Topic's tasks, not separate Idea entities.
- Agents continue until they can deliver a demo/result or need a human decision. Autonomy is configurable by the user.
- Global overview summarizes projects. Project boards organize Topics. Topic detail exposes Tasks and their Session output.
- Channel means an access surface such as the official app, Feishu, WeChat or Slack. Host means the machine running the service. Agent means the CLI executing work.
- Feedback monitoring can collect evidence and initiate investigation. Product decisions can be escalated to the user.

## UI decisions

Desktop first. Layout A has project navigation on the left, a Topic board in the middle, and selected Topic details on the right. macOS, Windows, iOS and Android are intended platforms. Visual style is still being explored. No generated concept image is a final specification.

## Backend implementation sequence

1. Rust workspace, domain model, development commands and CI.
2. Persistent Projects, Topics, Tasks and Sessions, including restart recovery.
3. Codex adapter, structured events, continuation and human input.
4. Shared authenticated API, state snapshot and reconnectable event stream.
5. CLI-independent execution verified with a second adapter.
6. Channel adapters and proactive feedback ingestion.

The earlier prototype uses a superseded Task-to-many-Sessions model. It is a reference for experiments, not the new backend's data contract.
