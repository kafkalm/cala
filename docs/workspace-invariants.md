# Workspace regression checks

Baseline `11c83ff`. The eight commits titled `fix(scope)` each have a representative property below. Several commits bundle unrelated changes. The table does not cover every bug in those commits or earlier history.

| Commit | Property | Executable check |
| --- | --- | --- |
| `da83237` | The setup glass keeps its filter and four opacity stops across themes. | `scripts/smoke_workspace_ui.cjs` |
| `31a4f2f` | Four host-only routes distinguish paired devices from missing or invalid credentials. | `scripts/smoke.py` |
| `d685f47` | Editing each occupied digit of a partial code and pressing Backspace preserves both adjacent substrings. | `scripts/smoke_remote_ui.cjs` |
| `e418fc6` | Inspiration has an independent first commit under a plain, unborn, or committed parent. Reopening preserves HEAD. | `inspiration_has_its_own_baseline_in_every_parent` |
| `74fb09f` | Refresh returns the peer and board together, including stale and missing boards. | `refreshed_peer_and_board_always_travel_together` |
| `aa33898` | Dragging across a title selects text and keeps its card open in Chrome and Electron. | `scripts/smoke_workspace_ui.cjs` |
| `3558bc0` | Invalid manifests and mismatched downloads never install a binary or trigger a local upload. | `scripts/smoke_ssh.py` |
| `9db7aaf` | The account picker and model search each fit their own row. | `scripts/smoke_workspace_ui.cjs` |

## Counterexample found in repository creation

Create an empty Git repository without a commit. Place the Core data directory inside it and create a Space. Previously Git discovered the parent and bootstrapped it, leaving Inspiration without its own repository. The regression failed on the unborn parent. The fix initializes the managed directory before Git discovers a parent. User-selected project subdirectories retain the existing discovery behavior.

## Parallel time accounting

Assume each task begins idle, transitions occur in timestamp order between start and the observation time, and integer arithmetic fits. For a finished observation, all tasks are idle at the end.

Define idle, running and waiting as vectors (0,0), (1,0) and (0,1). At time t each task contributes its new vector minus its old vector. The initial prefix sum is zero. If the prefix before t equals the sum of the old vectors, adding the changes cancels every old vector and leaves the sum of the new vectors. By induction the two counters always equal the numbers of running and waiting tasks. Addition commutes, so merging tasks in any order gives the same result, even for simultaneous transitions.

Each interval of length d contributes d to running if the first counter is positive, otherwise d to waiting if the second is positive, otherwise zero. These disjoint intervals partition elapsed time, hence 0 ≤ running + waiting ≤ elapsed. The Rust test exhausts all 729 two-task, three-tick schedules against an independent per-tick calculation.

The time bound needs the clock assumption. A start at 0 ms, a wait at 10 ms and a clock rollback to 5 ms yield 10 ms running and 5 ms elapsed in `Timeline::view`. This remains a counterexample outside the proof's domain.

## Reproducing the HTTP comparison

Run `python3 scripts/bench_connections.py /path/to/baseline/cala-core target/release/cala-core` with release builds. Each pair uses the same temporary SQLite database. The script compares decoded connections, monitor and token activity responses and times 31 warm connections requests per build. The synthetic topics have no tasks or events. No remote hosts participate.

| Topics | Baseline median | Updated median | Speedup |
| ---: | ---: | ---: | ---: |
| 0 | 0.341 ms | 0.188 ms | 1.8× |
| 100 | 0.608 ms | 0.224 ms | 2.7× |
| 1,000 | 2.534 ms | 0.240 ms | 10.6× |
| 5,000 | 12.316 ms | 0.220 ms | 56.1× |
| 15,000 | 46.634 ms | 0.232 ms | 201.3× |

An earlier 15,000-topic run measured 153.6×. Timings include the local HTTP client and JSON decoding. The speedup comes from skipping the board projection on reads that only need local device identity.
