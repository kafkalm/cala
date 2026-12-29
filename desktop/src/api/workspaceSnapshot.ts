// UI keys are host-qualified; API identifiers always remain native to the executor.
export function workspaceKey(hostId: string, id: string) {
  return hostId ? JSON.stringify([hostId, id]) : id;
}
export function workspaceRef(key: string): { hostId: string; id: string } {
  if (key.startsWith('[')) {
    const [hostId, id] = JSON.parse(key);
    return { hostId, id };
  }
  return { hostId: '', id: key };
}

type Owned = { id: string; hostId?: string };
export type CoreSnapshot = {
  snapshot_at: number;
  devices: { host_id: string }[];
  projects: Owned[];
  topics: (Owned & { project_id: string; device: { name: string } })[];
  tasks: { id: string; topic_id: string }[];
  requests: { task_id: string }[];
};

// Each manually paired Core returns its local board. Older Cores may also
// return Mesh rows, which already have an owner and are read separately.
export function pairedSnapshot(board: CoreSnapshot, source: { host_id: string; name: string }, hostId: string) {
  // A direct read may switch to a forwarded Mesh board in flight.
  // Its IDs are already qualified by the executor.
  if (hostId && board.projects.some((p) => p.hostId === hostId)) return { unavailable: [], ...board };
  const key = (id: string) => workspaceKey(hostId, id);
  return {
    snapshot_at: board.snapshot_at,
    devices: board.devices.filter((row) => row.host_id === source.host_id)
      .map((row) => ({ ...row, name: source.name })),
    unavailable: [],
    projects: board.projects.filter((p) => !p.hostId)
      .map((p) => ({ ...p, id: key(p.id), deviceName: source.name, hostId })),
    topics: board.topics.filter((t) => !t.hostId)
      .map((t) => ({ ...t, id: key(t.id), project_id: key(t.project_id), device: { ...t.device, name: source.name }, hostId })),
    tasks: board.tasks.filter((t) => !workspaceRef(t.id).hostId)
      .map((t) => ({ ...t, id: key(t.id), topic_id: key(t.topic_id) })),
    requests: board.requests.filter((r) => !workspaceRef(r.task_id).hostId)
      .map((r) => ({ ...r, task_id: key(r.task_id) })),
  };
}
