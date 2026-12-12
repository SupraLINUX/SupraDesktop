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

server, client, output, *mode = sys.argv[1:]
resize = len(mode)==2 and mode[0]=="resize"
interactive = len(mode)==2 and mode[0]=="host-resize"
activation = len(mode)==2 and mode[0]=="host-activation"
host_keyboard = len(mode)==2 and mode[0] in ("host-keyboard","host-activation")
host_focus = len(mode)==2 and mode[0] in ("host-focus","host-keyboard","host-activation","host-resize")
focus = len(mode)==2 and mode[0] in ("focus","host-focus","host-keyboard","host-activation","host-resize")
xdg = mode == ["xdg"] or (len(mode) == 2 and mode[0] == "xdg") or resize or focus
nested = len(mode) == 2 and xdg
if mode and not xdg: raise ValueError("unsupported fixture mode")
from contextlib import nullcontext
from live_output import LiveOutput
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
    for name in ("WAYLAND_SOCKET", "WAYLAND_DISPLAY", "DISPLAY", "WAYLAND_DEBUG","SUPRA_LAB_CAPTURE_KEYMAP","SUPRA_LAB_KEYMAP","SUPRA_LAB_ACTIVATION","SUPRA_LAB_INTERACTIVE"):
        env.pop(name, None)
    log = out / "server.log"
    outer = LiveOutput(mode[1], out, env, frames=9 if activation else 8 if focus else 7,host_input=host_focus,host_keyboard=host_keyboard) if nested else nullcontext(None)
    with outer as presenter, log.open("w") as stream:
        if host_keyboard: env["SUPRA_LAB_KEYMAP"]=str(out/"host.keymap")
        proc = subprocess.Popen([server, socket] + ([str(out)] if xdg else []) + (["resize"] if resize else [mode[0]] if focus else []), stdin=subprocess.PIPE if focus else None, stdout=stream, stderr=subprocess.STDOUT, env=env)
        processes.append(proc)
        traces = []
        try:
            wait_marker(log, "READY\n", proc)

            def start(name, value):
                trace = (out / f"{name}.trace").open("w")
                traces.append(trace)
                client_env=dict(env, WAYLAND_DEBUG="client")
                if host_keyboard: client_env["SUPRA_LAB_CAPTURE_KEYMAP"]=str(out/f"{name}.keymap")
                if activation: client_env["SUPRA_LAB_ACTIVATION"]="1"
                if interactive and name=="b": client_env["SUPRA_LAB_INTERACTIVE"]="1"
                p = subprocess.Popen([client, socket, str(value)], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=trace, env=client_env)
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

            def present(number):
                if presenter is not None:
                    wait_marker(log, f"FRAME {number} frame-{number}.rgba", proc)
                    presenter.submit(number)
            forwarded_counts={}
            def exercise(command,*clients):
                def forward(event):
                    send(proc,event+"\n")
                    marker="INPUT_DONE "+event+"\n"
                    deadline=time.monotonic()+10
                    # Count observed events from prior calls, not a stale match.
                    wanted=forwarded_counts.get(event,0)+1
                    while log.read_text().count(marker)<wanted:
                        require(proc.poll() is None,"server exited before input")
                        if time.monotonic()>=deadline: raise TimeoutError(marker)
                        time.sleep(.02)
                    forwarded_counts[event]=wanted
                if host_focus: presenter.host_events(command,forward)
                else: forward(command)
                if host_keyboard: presenter.host_keys(command,forward)
                for p in clients:
                    send(p,"p")
                    require(bool(select.select([p.stdout],[],[],8)[0]),"pointer drain timeout")
                    require(p.stdout.readline()==b"PUMP\n","pointer drain failed")
            a = start("a", 17)
            wa = ready(a, 17)
            present(1)
            b = start("b", 33)
            wb = ready(b, 33)
            present(2)
            if focus:
                exercise("raise-a",a,b)
                present(3)
            if activation:
                exercise("focus-b",a,b)
                present(4)
                require(a.poll() is None and b.poll() is None,"live focus transfer lost client")
            require(wa == wb, "independent clients did not reuse wire IDs")
            send(a, "x")
            require(a.wait(timeout=8) == 0, "A disconnect failed")
            wait_marker(log, "DISCONNECT 1 ", proc)
            require(b.poll() is None, "B died with A")
            present(5 if activation else 4 if focus else 3)
            if interactive:
                exercise("begin-resize",b)
                exercise("drag-resize",b)
            elif focus and not activation: exercise("focus-b",b)
            send(b, "n")
            wb2 = ready(b, 34)
            present(6 if activation else 5 if focus else 4)
            if interactive: exercise("end-resize",b)
            c = start("c", 51)
            wc = ready(c, 51)
            present(7 if activation else 6 if focus else 5)
            require(wc == wa, "replacement client did not reuse wire ID")
            send(b, "q")
            require(b.wait(timeout=8) == 0, "B cleanup failed")
            wait_marker(log, "DISCONNECT 2 ", proc)
            present(8 if activation else 7 if focus else 6)
            if focus: exercise("focus-c",c)
            send(c, "q")
            require(c.wait(timeout=8) == 0, "C cleanup failed")
            require(proc.wait(timeout=8) == 0, "server cleanup failed")
            present(9 if activation else 8 if focus else 7)
            if presenter is not None:
                presenter.finish()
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
    releases = re.findall(r"wl_buffer@\d+\.release\(", trace)
    require(len(releases) == (count if xdg else 0), "unexpected wire release count")
    if xdg:
        configure = re.findall(r"xdg_surface@(\d+)\.configure\((\d+)\)", trace)
        ack = re.findall(r"xdg_surface@(\d+)\.ack_configure\((\d+)\)", trace)
        require(len(configure) == ({"a":3,"b":2,"c":2}[name] if activation else 3 if interactive and name=="b" else 2 if resize and name=="b" else 1) and configure == ack, "wrong XDG configure/ack")
        widths=[int(w) for w in re.findall(r"xdg_toplevel@\d+\.configure\((\d+), 32,",trace)]
        require(widths==([64]*({"a":3,"b":2,"c":2}[name]) if activation else [64,48,48] if interactive and name=="b" else [64,48] if resize and name=="b" else [64]), "unexpected configured geometry")
        buffer_widths=[int(w) for w in re.findall(r"wl_shm_pool@\d+\.create_buffer\(new id wl_buffer@\d+, 0, (\d+), 32, 256, 1\)",trace)]
        require(buffer_widths==([64,48] if (resize or interactive) and name=="b" else [64]*count),"unexpected buffer geometry")
        require(len(re.findall(r"wl_surface@\d+\.attach\(", trace)) == count, "wrong wire attach count")
        require(len(re.findall(r"wl_surface@\d+\.commit\(", trace)) == count+1+({"a":2,"b":1,"c":1}[name] if activation else 1 if interactive and name=="b" else 0), "wrong wire commit count")
report = {
    "schema": 1, "dynamic_connections": 3, "simultaneous_connections": 2,
    "distinct_canonical_buffers": 4, "bytes_read_from_received_descriptors": 32768,
    "wire_ids_reused_verified": True, "survivor_verified": True,
    "canonical_cleanup_verified": True, "surface_commit_verified": False,
    "presentation_verified": False, "gpu_verified": False, "production_dependency_adopted": False,
}
if xdg:
    scenes = [[(0,17)],[(0,17),(32,33)],[(32,33)],[(32,34)],
              [(32,34),(0,51)],[(0,51)],[]]
    frames = [re.fullmatch(r"FRAME (\d+) (frame-\d+\.rgba)", x) for x in lines if x.startswith("FRAME ")]
    if focus: scenes.insert(2,[(32,33),(0,17)])
    if activation: scenes.insert(3,[(0,17),(32,33)])
    frame_count=9 if activation else 8 if focus else 7
    require(len(frames)==frame_count and all(frames), "wrong frame count")
    for i, layers in enumerate(scenes,1):
        require(frames[i-1].groups()==(str(i),f"frame-{i}.rgba"), "wrong frame identity")
        expected_pixels = bytearray()
        for y in range(32):
            for x in range(96):
                value = 0
                for left, shade in layers:
                    width=48 if (resize or interactive) and shade==34 else 64
                    if left <= x < left+width: value=shade
                expected_pixels.extend((value,value,value,255))
        require((out/f"frame-{i}.rgba").read_bytes()==expected_pixels, f"wrong composed frame {i}")
    commits = [re.fullmatch(r"COMMIT (\d+) (\d+) (\d+) (\S+) (\d+) (\d+)",x) for x in lines if x.startswith("COMMIT ")]
    releases = [re.fullmatch(r"RELEASE (\d+) (\d+) (\d+) (\S+)",x) for x in lines if x.startswith("RELEASE ")]
    configs = [re.fullmatch(r"CONFIGURE (\d+) (\d+) (\d+)",x) for x in lines if x.startswith("CONFIGURE ")]
    acks = [re.fullmatch(r"ACK (\d+) (\d+) (\d+)",x) for x in lines if x.startswith("ACK ")]
    require(len(configs)==len(acks)==(7 if activation else 5 if interactive else 4 if resize else 3) and all(configs+acks), "missing canonical config")
    require([m.groups() for m in configs]==[m.groups() for m in acks], "canonical ack mismatch")
    require([int(m[3]) for m in configs]==list(range(1,8 if activation else 6 if interactive else 5 if resize else 4)), "serial reused")
    require(len(commits)==len(releases)==4 and all(commits+releases), "missing canonical commit/release")
    for m,rel,record,generation,frame_no in zip(commits,releases,records,([2,2,4,2] if activation else [2,2,3,2]),([1,2,6,7] if activation else [1,2,5,6] if focus else [1,2,4,5]),strict=True):
        require((m[1],m[4],m[5],m[6])==(record[1],record[4],record[5],record[6]), "commit backing mismatch")
        require(int(m[3])==generation and rel.groups()==(m[1],m[2],record[3],record[4]), "release identity mismatch")
        require(lines.index(m[0])<lines.index(frames[frame_no-1][0])<lines.index(rel[0]), "release before CPU readback")
    require(lines.count(f"XDG_CLEAN 4 {frame_count} 0")==1, "missing scene cleanup")
    if focus:
        from focus_evidence import verify_focus
        verify_focus(out,[x for x in lines if not x.startswith("INPUT_DONE key ")],host_focus,activation,interactive)
        if host_keyboard:
            from keyboard_evidence import verify_keyboard
            verify_keyboard(out,lines,activation)
        if activation:
            from activation_evidence import verify_activation
            verify_activation(out,lines)
    if interactive:
        from interactive_evidence import verify_interactive
        verify_interactive(out,lines)
    if resize:
        geometry=[re.fullmatch(r"GEOMETRY (\d+) (\d+) (\d+) (\d+) (\d+)",x)
                  for x in lines if x.startswith("GEOMETRY ")]
        require(len(geometry)==4 and all(geometry),"missing canonical geometry")
        for g,m,w in zip(geometry,commits,[64,64,48,64],strict=True):
            require(g.groups()==(m[1],m[2],m[3],str(w),"32"),"wrong committed size")
        offers=[x for x in lines if x.startswith("RESIZE_OFFER ")]
        require(offers==[f"RESIZE_OFFER 2 {commits[1][2]} 3 64 48"],"wrong resize offer")
        require(lines.index(frames[1][0])<lines.index(offers[0])<lines.index(acks[2][0])<
                lines.index(frames[2][0])<lines.index(geometry[2][0])<lines.index(frames[3][0]),
                "resize changed pixels before actual replacement commit")
    report.update(schema=2,surface_commit_verified=True,xdg_configure_ack_verified=True,
                  canonical_lease_release_verified=True,composed_cpu_frames=frame_count,
                  composed_cpu_bytes=frame_count*96*32*4,output_readback_verified=True)
    if nested:
        from live_output import verify_readback
        verify_readback(out,frame_count,host_focus)
        report.update(schema=3,outer_wayland_readback_verified=True,outer_frames=frame_count,
                      outer_buffer_releases=frame_count,physical_presentation_verified=False)
        if focus:
            report.update(schema=5,synthetic_pointer_wire_verified=True,
                          canonical_focus_and_raise_verified=True,implicit_grab_verified=True,
                          focus_retirement_verified=True,physical_input_verified=False)
            if host_focus:
                report.update(schema=6,outer_wayland_pointer_callbacks_verified=True,
                              outer_to_inner_input_forwarding_verified=True,
                              synthetic_stimulus="private-xvfb",host_pointer_events=10 if interactive else 9)
            if host_keyboard:
                report.update(schema=7,outer_wayland_keyboard_callbacks_verified=True,
                              identical_host_inner_keymap_verified=True,canonical_keyboard_delivery_verified=True,
                              host_keyboard_events=8,xdg_activated_state_verified=False)
            if activation:
                report.update(schema=8,xdg_activated_state_verified=True,live_focus_transfer_verified=True,
                              activation_state_commits=4,activation_no_new_buffer_verified=True)
        if interactive:
            report.update(schema=9,interactive_right_edge_resize_verified=True,
                          actual_committed_width=48,old_size_until_commit_verified=True,
                          invalid_and_reused_serials_rejected=True,resize_end_state_commit_verified=True,
                          resize_device_focus_transferred_verified=True)
        if resize:
            report.update(schema=4,resize_configure_ack_verified=True,
                          old_size_until_commit_verified=True,actual_committed_width=48,
                          resized_outer_readback_verified=True)
(out / "transport-report.json").write_text(json.dumps(report, sort_keys=True) + "\n")
print(json.dumps(report, sort_keys=True))
