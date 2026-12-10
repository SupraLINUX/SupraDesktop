"""Host oracle for dynamic real Wayland FD transport, not presentation."""
import json
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import tempfile
import time

server, client, output = sys.argv[1:]
out = Path(output).resolve()
out.mkdir(parents=True, exist_ok=True)
processes = []


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def wait_marker(path, marker, process):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if marker in path.read_text():
            return
        require(process.poll() is None, f"server exited before {marker}")
        time.sleep(0.02)
    raise TimeoutError(marker)


with tempfile.TemporaryDirectory(prefix="supra-dynamic-") as runtime:
    socket = str(Path(runtime) / "transport")
    env = dict(os.environ, XDG_RUNTIME_DIR=runtime)
    for name in ("WAYLAND_SOCKET", "WAYLAND_DISPLAY", "DISPLAY", "WAYLAND_DEBUG"):
        env.pop(name, None)
    log = out / "server.log"
    with log.open("w") as stream:
        proc = subprocess.Popen([server, socket], stdout=stream, stderr=subprocess.STDOUT, env=env)
        processes.append(proc)
        traces = []
        try:
            wait_marker(log, "READY\n", proc)

            def start(name, value):
                trace = (out / f"{name}.trace").open("w")
                traces.append(trace)
                p = subprocess.Popen([client, socket, str(value)], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=trace, env=dict(env, WAYLAND_DEBUG="client"))
                processes.append(p)
                return p

            def ready(p, expected):
                require(bool(select.select([p.stdout], [], [], 8)[0]), "client ready timeout")
                line = p.stdout.readline().decode().strip()
                match = re.fullmatch(r"READY (\d+) (\d+)", line)
                require(match and int(match[2]) == expected, f"bad client ready: {line}")
                return int(match[1])

            def send(p, command):
                p.stdin.write(command.encode())
                p.stdin.flush()

            a = start("a", 17)
            wa = ready(a, 17)
            b = start("b", 33)
            wb = ready(b, 33)
            require(wa == wb, "independent clients did not reuse wire IDs")
            send(a, "x")
            require(a.wait(timeout=8) == 0, "A disconnect failed")
            wait_marker(log, "DISCONNECT 1 ", proc)
            require(b.poll() is None, "B died with A")
            send(b, "n")
            wb2 = ready(b, 34)
            c = start("c", 51)
            wc = ready(c, 51)
            require(wc == wa, "replacement client did not reuse wire ID")
            send(b, "q")
            require(b.wait(timeout=8) == 0, "B cleanup failed")
            wait_marker(log, "DISCONNECT 2 ", proc)
            send(c, "q")
            require(c.wait(timeout=8) == 0, "C cleanup failed")
            require(proc.wait(timeout=8) == 0, "server cleanup failed")
        finally:
            for p in reversed(processes):
                if p.poll() is None:
                    p.kill()
                p.wait(timeout=5)
            for trace in traces:
                trace.close()

lines = log.read_text().splitlines()
connections = [re.fullmatch(r"CONNECT (\d+) (.+)", x) for x in lines if x.startswith("CONNECT ")]
require(len(connections) == 3 and all(connections), "bad connection records")
require([int(x[1]) for x in connections] == [1, 2, 3], "wrong dynamic order")
canonical = [x[2] for x in connections]
require(len(set(canonical)) == 3, "recycled canonical connection")
records = [re.fullmatch(r"BUFFER (\d+) (\S+) (\d+) (\S+) (\d+) (\d+) (\d+)", x)
           for x in lines if x.startswith("BUFFER ")]
require(len(records) == 4 and all(records), "bad imported buffer records")
expected = [(1, wa, 17, 1), (2, wb, 33, 2), (2, wb2, 34, 1), (3, wc, 51, 2)]
for record, (ordinal, wire, pattern, count) in zip(records, expected, strict=True):
    require((int(record[1]), record[2], int(record[3]), int(record[5]),
             int(record[6]), int(record[7])) == (ordinal, canonical[ordinal-1], wire, pattern, 8192, count),
            "wrong canonical FD or lifetime evidence")
require(len({x[4] for x in records}) == 4, "canonical buffer identity reused")
disconnects = [re.fullmatch(r"DISCONNECT (\d+) (\S+) (\d+)", x)
               for x in lines if x.startswith("DISCONNECT ")]
require(len(disconnects) == 3 and all(disconnects), "bad disconnect records")
require([(int(x[1]), x[2], int(x[3])) for x in disconnects] ==
        [(1, canonical[0], 1), (2, canonical[1], 1), (3, canonical[2], 0)],
        "disconnect affected survivor or leaked backing")
require(lines[-1] == "CLEAN 3 4 0", "missing canonical cleanup")
for name, count in (("a", 1), ("b", 2), ("c", 1)):
    trace = (out / f"{name}.trace").read_text()
    require(len(re.findall(r"wl_shm@\d+\.create_pool\(", trace)) == count, "missing FD wire request")
    require(len(re.findall(r"wl_shm_pool@\d+\.create_buffer\(", trace)) == count, "missing wire buffer creation")
    require(not re.search(r"wl_buffer@\d+\.release\(", trace), "unexpected release of uncommitted buffer")
report = {
    "schema": 1, "dynamic_connections": 3, "simultaneous_connections": 2,
    "distinct_canonical_buffers": 4, "bytes_read_from_received_descriptors": 32768,
    "wire_ids_reused_verified": True, "survivor_verified": True,
    "canonical_cleanup_verified": True, "surface_commit_verified": False,
    "presentation_verified": False, "gpu_verified": False, "production_dependency_adopted": False,
}
(out / "transport-report.json").write_text(json.dumps(report, sort_keys=True) + "\n")
print(json.dumps(report, sort_keys=True))
