# Five configuration levels — proposed UI

Backend-independent concepts, pending review. Supersedes v1 account-inheritance placement of Code Agent accounts under User: these accounts now belong to Device.

| Level | Entry and page | Responsibility |
| --- | --- | --- |
| User | Lower-left settings → Connections | Multiple Feishu/Slack connections; account identity, transport device, health, reconnect |
| Device | Settings → Devices → device | Pairing, online status, locally authenticated Code Agent accounts; sign in/manage |
| Space | Space settings → Connections | All or selected User connections; local connections may be published to User |
| Project | Project context menu → Settings | Repository, default provider/model, project groups/channels; Worktree and Commander configuration remain Project concerns |
| Topic | New Topic dialog | Execution device, intention, resolved Agent/model, inherited destination; one linked discussion |

## Proposed behavior

- User connection transport device and Topic execution device are independent. Mac mini can transport messages for work executing on MacBook.
- Project default provider/model is a preference; Topic resolves it against the selected execution device's authenticated Agent accounts and available models. If unavailable, show the unavailable choice with a direct device/Agent selection action; do not silently switch accounts or models.
- Proposed repository mapping: one Project may have a checkout on multiple devices. Link a device and its folder once in Project settings; Topic does not ask for the path each time. Devices without a checkout offer a setup action. This is a new design proposal, not a claim about current backend support.
- Space Connections contains no Code Agent credentials. Inheritance remains reference-based; local additions can be saved to User. Configuration changes synchronize upward only explicitly.
- Project channel choices come only from the Space-enabled connections. Concept v2 proposes one default outgoing destination among configured channels, rather than implicit broadcast to all channels.
- App-created Topic automatically creates a root discussion in its Project destination. Group-originated Topic binds the existing originating discussion. Later updates reply in the same discussion.
- Topic creation displays the destination but no thread picker or manual discussion setup. After creation the conversation link opens the associated discussion. Without a configured destination the Topic stays app-only.
- Device/connection offline states remain distinct: execution can continue while delivery is pending; expose actual status rather than falsely displaying delivered messages.
- Topic remains organized on the Kanban. The right side of `topic-discussion-v2.png` is an interaction illustration of thread linkage, not approval for a new Topic detail route or replacement of Task Session UI.

## Concepts

- `user-device-v2.png`: User Connections and Device accounts.
- `space-project-v2.png`: Space inheritance and Project defaults/routing. During implementation remove the generated duplicate Worktree heading; preserve one switch row. Full settings pages, not simultaneous app panels.
- `topic-discussion-v2.png`: Create and automatic discussion linkage.

Generated with built-in imagegen. Prompt set: Quiet Tide liquid glass pages with a continuous sidebar/topbar; User transport connections separate from Device authentication; Space inherited connections separate from Project repository/defaults/channels; single-input Topic creation with one automatically linked thread. Labels/accounts/statuses are illustrative. Existing lower-left theme/language controls remain unchanged.
