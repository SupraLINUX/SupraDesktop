"""Two independent real clients. Terminate only the controlled first child
while mapped, wait for canonical retirement, then let the survivor continue."""
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
from harness import fixture


def start(stack,client,out,n):
    trace=stack.enter_context((out/f"client-{n}.trace").open("wb"))
    p=subprocess.Popen([str(client)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                       stderr=trace,env={**os.environ,"WAYLAND_DEBUG":"client"})
    def cleanup():
        if p.poll() is None: p.kill();p.wait()
        p.stdin.close()
        p.stdout.close()
    stack.callback(cleanup)
    return p


def send(p,n,fixture_id):
    p.stdin.write(fixture(fixture_id)[0]);p.stdin.flush()
    if p.stdout.readline()!=f"FRAME {n}\n".encode():
        raise ValueError("Missing client frame")


def pump_input(p):
    # The fixture client waits for pixels/ack on stdin rather than running
    # a desktop event loop. Explicitly drain pending real wire events while
    # both surfaces are still alive, before the injected SIGKILL.
    p.stdin.write(b"P")
    p.stdin.flush()
    if p.stdout.readline()!=b"PUMP\n":
        raise ValueError("Missing pointer roundtrip")


def run(client,out):
    with ExitStack() as stack:
        first=start(stack,client,out,1)
        send(first,1,1)
        second=start(stack,client,out,2)
        send(second,1,2)
        if os.environ.get("SUPRA_SERVER_POINTER") or os.environ.get("SUPRA_SERVER_KEYBOARD"):
            pump_input(first)
            pump_input(second)
        first.kill()
        if first.wait(timeout=5)!=-signal.SIGKILL:
            raise ValueError("First client did not terminate")
        deadline=time.monotonic()+8
        while time.monotonic()<deadline:
            if "SUPRA_MULTI_DISCONNECT_1_SURVIVOR_EXACT" in (out/"server-renderer.log").read_text():
                break
            if second.poll() is not None: raise ValueError("Survivor exited")
            time.sleep(0.05)
        else:
            raise ValueError("No canonical disconnect evidence")
        if os.environ.get("SUPRA_SERVER_POINTER") or os.environ.get("SUPRA_SERVER_KEYBOARD"):
            pump_input(second)
        second.stdin.write(b"A");second.stdin.flush()
        send(second,2,3)
        second.stdin.write(b"A");second.stdin.flush()
        if second.stdout.readline()!=b"RELEASE 2\n" or second.wait(timeout=5)!=0:
            raise ValueError("Survivor lifecycle incomplete")
        (out/"client-exit.json").write_text(json.dumps({"first":first.returncode,"second":second.returncode})+"\n")


def trace_first_frame(trace):
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
    from evidence import EVENT
    from lifecycle_evidence import ref
    surface=xdg=buffer=callback=serial=None
    events=[]
    for line in trace.splitlines():
        m=EVENT.search(line)
        if not m: continue
        interface,oid,event,args=m.groups()
        request="->" in line[:m.start()]
        if interface=="wl_display" and event=="error": raise ValueError("Wire error")
        if request and interface=="wl_compositor" and event=="create_surface":
            surface=ref(args,"wl_surface")
        elif request and interface=="xdg_wm_base" and event=="get_xdg_surface":
            if ref(args,"wl_surface")!=surface: raise ValueError("Foreign surface")
            xdg=ref(args,"xdg_surface")
        elif not request and interface=="xdg_surface" and event=="configure":
            if oid!=xdg: raise ValueError("Foreign configure")
            serial=args
            events.append("configure")
        elif request and interface=="xdg_surface" and event=="ack_configure":
            if oid!=xdg or args!=serial: raise ValueError("Wrong ack")
            events.append("ack")
        elif request and interface=="wl_shm_pool" and event=="create_buffer":
            buffer=ref(args,"wl_buffer")
        elif request and interface=="wl_surface" and oid==surface:
            if event=="frame": callback=ref(args,"wl_callback")
            elif event=="attach":
                if ref(args,"wl_buffer")!=buffer: raise ValueError("Wrong buffer")
                events.append("attach")
            elif event=="commit": events.append("commit")
        elif not request and interface=="wl_buffer" and event=="release":
            if oid!=buffer: raise ValueError("Wrong release")
            events.append("release")
        elif not request and interface=="wl_callback" and event=="done" and oid==callback:
            events.append("frame")
            break
    if events!=["commit","configure","ack","attach","commit","release","frame"]:
        raise ValueError(f"Unexpected first-frame trace: {events}")
    return surface,buffer,callback


def verify(out):
    trace1=(out/"client-1.trace").read_text(errors="replace")
    trace2=(out/"client-2.trace").read_text(errors="replace")
    first=trace_first_frame(trace1)
    second=trace_first_frame(trace2)
    from evidence import verify_trace
    verify_trace(trace2)
    if first!=second or "wl_surface@"+first[0]+".destroy(" in trace1 or "wl_surface#"+first[0]+".destroy(" in trace1:
        raise ValueError("Expected same numeric IDs and abrupt first exit")
    if json.loads((out/"client-exit.json").read_text())!={"first":-9,"second":0}:
        raise ValueError("Incorrect client exits")
    obj=first[0]
    expected=[f"SUPRA_MULTI_CONNECT_1_OBJECT_{obj}","SUPRA_MULTI_FRAME_1_1",
              f"SUPRA_MULTI_CONNECT_2_OBJECT_{obj}","SUPRA_MULTI_FRAME_2_1",
              "SUPRA_MULTI_DISCONNECT_1_SURVIVOR_EXACT","SUPRA_MULTI_FRAME_2_2",
              "SUPRA_MULTI_DISCONNECT_2","SUPRA_MULTI_COMPLETE"]
    if (out/"server-renderer.log").read_text().splitlines()!=expected:
        raise ValueError("Wrong canonical lifecycle")
    hashes=[]
    for client,n,f in ((1,1,1),(2,1,2),(2,2,3)):
        data=(out/f"client-{client}-frame-{n}.ppm").read_bytes()
        if data!=fixture(f)[1]: raise ValueError("Incorrect retained client pixels")
        hashes.append(hashlib.sha256(data).hexdigest())
    report={"schema_version":1,"real_multi_client_verified":True,
            "repeated_wire_ids":list(first),"abrupt_disconnect_verified":True,
            "survivor_retained_pixels_verified":True,"survivor_later_frame_verified":True,
            "exact_rgb_pixels":46080,"frame_sha256":hashes,
            "production_server_verified":False,"hostile_client_isolation_verified":False,"gpu_verified":False}
    from scene_evidence import verify as verify_scene
    report.update(verify_scene(out))
    from input_evidence import verify as verify_input
    report.update(verify_input(out))
    if os.environ.get("SUPRA_SERVER_POINTER"):
        from pointer_evidence import verify as verify_pointer
        report.update(verify_pointer(trace1,trace2))
    if os.environ.get("SUPRA_SERVER_KEYBOARD"):
        from keyboard_evidence import verify as verify_keyboard
        combined=bool(os.environ.get("SUPRA_SERVER_POINTER"))
        report.update(verify_keyboard(trace1,trace2,combined=combined))
        if combined:
            from seat_evidence import verify as verify_seat
            report.update(verify_seat(trace1,trace2))
    data=json.dumps(report,sort_keys=True)+"\n"
    (out/"multi-report.json").write_text(data)
    print(data,end="")


if __name__=="__main__":
    if sys.argv[1]=="client": run(Path(sys.argv[2]),Path(sys.argv[3]))
    elif sys.argv[1]=="verify": verify(Path(sys.argv[2]))
    else: raise ValueError("Unknown command")
