"""Compare two Core binaries on the same isolated workspace over loopback HTTP."""
import sqlite3
import statistics
import sys
import tempfile
import time
from pathlib import Path

from smoke_peers import Core


def measure(core, binary):
    core.start(binary)
    try:
        path = '/v1/workspace/connections'
        expected = [core.request(route) for route in (
            path,
            '/v1/workspace/spaces/personal/monitor?from_ms=0&to_ms=1000',
            '/v1/workspace/spaces/personal/token-activity?boundaries_ms=0,500,1000',
        )]
        times = []
        for _ in range(31):
            start = time.perf_counter_ns()
            result = core.request(path)
            times.append((time.perf_counter_ns() - start) / 1e6)
            assert result == expected[0]
        return expected, statistics.median(times)
    finally:
        core.stop()


def compare(before, after):
    with tempfile.TemporaryDirectory() as tmp:
        core = Core(Path(tmp), 'data')
        core.start(before)
        core.stop()
        with sqlite3.connect(Path(tmp)/'data/cala.sqlite') as db:
            for count in (0, 100, 1000, 5000, 15000):
                db.executemany("INSERT OR IGNORE INTO topics(id,project_id,title) VALUES(?,'inspiration',?)",
                               ((str(i), f'Topic {i}') for i in range(count)))
                db.commit()
                old, a = measure(core, before)
                new, b = measure(core, after)
                assert old == new
                print(f'{count:5} topics   {a:.3f} → {b:.3f} ms   {a/b:.1f}×', flush=True)


if __name__ == '__main__':
    compare(*sys.argv[1:])
