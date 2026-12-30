"""Identify newly launched WebKit helpers for the macOS benchmark only.
XNU bsd/sys/proc_info_private.h, PROC_PIDCOALITIONINFO. Never ship this
measurement probe in the application. The first ID is the resource coalition.
"""
import ctypes
import json
import subprocess
import sys
import select
import time

from mac_memory import LIB, footprint

APP = int(sys.argv[1])

def group(pid):
    buf = (ctypes.c_uint64 * 5)()
    if LIB.proc_pidinfo(pid, 20, 0, ctypes.byref(buf), ctypes.sizeof(buf)) != ctypes.sizeof(buf):
        return None
    return list(buf[:2])

def processes():
    lines = subprocess.check_output(["/bin/ps", "-axo", "pid=,ppid=,comm="], text=True)
    for line in lines.splitlines():
        fields = line.split(None, 2)
        if len(fields) == 3:
            pid, ppid, comm = fields
            yield int(pid), int(ppid), comm.rsplit("/", 1)[-1]


def web_processes(rows):
    for pid, _, name in rows:
        if name.startswith("com.apple.WebKit."):
            yield pid, name.split("WebKit.", 1)[1]


def observe(client, core, excluded, *, series=False):
    coalition = None if series else group(APP)
    start = time.monotonic()
    epoch = time.time_ns() // 1000000
    measurements = []
    period, limit = (1, 1800) if series else (0.1, 18)
    while time.monotonic() - start < limit:
        at = time.monotonic()
        tree = list(processes())
        owned = {APP: client}
        if client == "GPUI" and not series:
            assert coalition and coalition[0]
            for pid, name in web_processes(tree):
                if pid not in excluded and (group(pid) or [None])[0] == coalition[0]:
                    owned[pid] = name
        else:
            # Include newly launched Chromium helpers during frame creation.
            old = 0
            while len(owned) != old:
                old = len(owned)
                for pid, parent, name in tree:
                    if parent in owned and pid != core:
                        owned[pid] = name
        rows = [{"type": name, "current": n} for pid, name in owned.items()
                if (n := footprint(pid)) is not None]
        core_bytes = footprint(core)
        if core_bytes and rows and rows[0]["type"] == client:
            measurements.append(dict(ms=round((at-start)*1000), rows=rows, core=core_bytes,
                                     current=sum(r["current"] for r in rows)))
        if select.select([sys.stdin], [], [], max(0, at + period - time.monotonic()))[0]:
            break
    if series:
        # No embedded web content in the reopen test. Publish counts, not PIDs.
        for row in measurements:
            row["processes"] = len(row.pop("rows"))
        print(json.dumps({"epoch": epoch, "samples": measurements}))
    else:
        print(json.dumps(measurements))


if not APP:
    print(json.dumps([pid for pid, _ in web_processes(processes())]))
elif sys.argv[2:3] == ["--series"]:
    observe(sys.argv[3], int(sys.argv[4]), set(), series=True)
elif sys.argv[2:3] == ["--observe"]:
    observe(sys.argv[3], int(sys.argv[4]), set(map(int, sys.argv[5:])))
else:
    base = set(map(int, sys.argv[2:]))
    print(json.dumps(dict(app=group(APP), workers=[
        (pid, name, group(pid)) for pid, name in web_processes(processes()) if pid not in base])))
