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
- The main area always displays a Topic Kanban board. All Projects shows Topics across the current Space; selecting a project filters the same board. Topic detail exposes Tasks and their Session output.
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

### First desktop release

The [desktop frontend directory plan](../desktop/README.md) records module ownership and the proposed extraction order.

T3 Code is the reference for the desktop client. Cala uses TypeScript, React and Electron on macOS and Windows. The supplied NEXUS.ORCA v1.2 TSX is the desktop implementation baseline. The Electron home mounts its React component directly, including its toolbar, project dock, five-column board and card inspector. Changes to that screen start in the shared component. The host owns every Session and continues working when a window closes.

The first milestone is a runnable desktop client in a normal laptop window. Acceptance follows one path: connect to a host, open or create a Topic, start a Task, read its result or outstanding request, then reply in the same Session. All Projects and individual projects share the same Kanban layout. Both Simplified Chinese and English are supported.

Finish this desktop loop before designing tablet, compact desktop or phone layouts as separate milestones. Future mobile clients use React Native and Expo. The shared desktop screen currently uses local sample cards. Host integration is a pending milestone within this same workspace.
