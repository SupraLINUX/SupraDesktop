"""Four real connections; three simultaneous, one replacement, two abrupt exits."""
from contextlib import ExitStack
from pathlib import Path
import hashlib
import json
import os
import re
import signal
import sys
import time

from harness import fixture
from multi_harness import start, send, trace_first_frame, pump_input


def retired(out, n, count):
    marker=f"SUPRA_RECONNECT_RETIRED_{n}_LIVE_{count}"
    deadline=time.monotonic()+8
    while time.monotonic()<deadline:
        if marker in (out/"server-renderer.log").read_text().splitlines():
            return
        time.sleep(.05)
    raise ValueError("Missing retirement evidence: "+marker)


def kill(p):
    p.kill()
    if p.wait(timeout=5)!=-signal.SIGKILL:
        raise ValueError("Unexpected abrupt exit")


def finish(p,n):
    p.stdin.write(b"A");p.stdin.flush()
    send(p,2,n)
    p.stdin.write(b"A");p.stdin.flush()
    if p.stdout.readline()!=b"RELEASE 2\n" or p.wait(timeout=5)!=0:
        raise ValueError("Incomplete normal retirement")


def run(client,out):
    with ExitStack() as stack:
        clients={}
        for n in (1,2,3):
            clients[n]=start(stack,client,out,n)
            send(clients[n],1,n)
        combined=bool(os.environ.get("SUPRA_SERVER_RECONNECT_SEAT"))
        if combined:
            for n in (1,2,3): pump_input(clients[n])
        kill(clients[1]);retired(out,1,2)
        if combined: pump_input(clients[2])
        clients[4]=start(stack,client,out,4)
        send(clients[4],1,4)
        if combined:
            for n in (2,3,4): pump_input(clients[n])
        kill(clients[3]);retired(out,3,2)
        finish(clients[2],5);retired(out,2,1)
        finish(clients[4],6);retired(out,4,0)
        (out/"reconnect-exits.json").write_text(json.dumps({n:p.returncode for n,p in clients.items()},sort_keys=True)+"\n")


def verify(out):
    traces={n:(out/f"client-{n}.trace").read_text(errors="replace") for n in (1,2,3,4)}
    first={n:trace_first_frame(t) for n,t in traces.items()}
    from evidence import verify_trace
    for n in (2,4):
        verify_trace(traces[n])
    for n in (1,3):
        if re.search(r"wl_surface[#@]\d+\.destroy\(",traces[n]):
            raise ValueError("Abrupt client destroyed normally")
    if len(set(first.values()))!=1:
        raise ValueError("Fixture did not exercise reused object IDs")
    if json.loads((out/"reconnect-exits.json").read_text())!={"1":-9,"2":0,"3":-9,"4":0}:
        raise ValueError("Incorrect exits")
    obj=first[1][0]
    lines=(out/"server-renderer.log").read_text().splitlines()
    windows=[]
    normalized=[]
    for line in lines:
        m=re.fullmatch(r"SUPRA_RECONNECT_CONNECT_(\d+)_OBJECT_(\d+)_WINDOW_(\d+)",line)
        if m:
            n,o,w=map(int,m.groups())
            if o!=int(obj) or w<=0:
                raise ValueError("Invalid window binding")
            windows.append(w)
            normalized.append(f"CONNECT_{n}")
        else:
            normalized.append(line.removeprefix("SUPRA_RECONNECT_"))
    expected=["CONNECT_1","FRAME_1_1","CONNECT_2","FRAME_2_1","CONNECT_3","FRAME_3_1",
              "RETIRED_1_LIVE_2","CONNECT_4","FRAME_4_1","RETIRED_3_LIVE_2",
              "FRAME_2_2","RETIRED_2_LIVE_1","FRAME_4_2","RETIRED_4_LIVE_0","COMPLETE"]
    if normalized!=expected or len(windows)!=4 or windows!=sorted(set(windows)):
        raise ValueError("Unexpected canonical lifetimes")
    files={f"client-{n}-frame-1.ppm":n for n in (1,2,3,4)}
    files.update({"client-2-frame-2.ppm":5,"client-4-frame-2.ppm":6,
                  "retired-1-survivor-2.ppm":2,"retired-1-survivor-3.ppm":3,
                  "retired-3-survivor-2.ppm":2,"retired-3-survivor-4.ppm":4,
                  "retired-2-survivor-4.ppm":4})
    hashes={}
    for name,n in files.items():
        data=(out/name).read_bytes()
        if data!=fixture(n)[1]:
            raise ValueError("Pixel mismatch: "+name)
        hashes[name]=hashlib.sha256(data).hexdigest()
    report={"schema_version":1,"real_reconnect_verified":True,
            "peak_live_connections":3,"total_connections":4,
            "repeated_wire_ids":list(first[1]),"nonreused_windows":windows,
            "survivor_redraws_verified":5,"exact_rgb_pixels":len(files)*160*96,
            "sha256":hashes,"production_server_verified":False,
            "seat_reconnect_verified":False,"hostile_client_isolation_verified":False}
    if os.environ.get("SUPRA_SERVER_RECONNECT_SEAT"):
        from reconnect_seat_evidence import verify as verify_seat
        report.update(verify_seat(traces))
    (out/"reconnect-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))


if __name__=="__main__":
    if sys.argv[1]=="client": run(Path(sys.argv[2]),Path(sys.argv[3]))
    elif sys.argv[1]=="verify": verify(Path(sys.argv[2]))
    else: raise ValueError("Unknown action")
