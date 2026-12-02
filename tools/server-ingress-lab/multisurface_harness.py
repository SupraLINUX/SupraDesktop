"""Independent real multi-toplevel trace, ownership and pixel oracle."""
from pathlib import Path
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
from harness import fixture


def run(client,out):
    with (out/"multisurface.trace").open("wb") as trace:
        p=subprocess.Popen([str(client)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=trace,
                           env={**os.environ,"WAYLAND_DEBUG":"client"})
        def send(slot,n,pixel_id,ack=True):
            if pixel_id is not None:
                p.stdin.write(fixture(pixel_id)[0]);p.stdin.flush()
            if p.stdout.readline()!=f"SURFACE {slot} FRAME {n}\n".encode():
                raise ValueError("missing real surface frame")
            if ack:
                p.stdin.write(b"A");p.stdin.flush()
        try:
            shared=bool(os.environ.get("SUPRA_SERVER_SHARED_SHM"))
            send(1,1,1);send(2,1,None if shared else 2);send(1,2,3)
            if p.stdout.readline()!=b"SURFACE 1 RETIRED\n":
                raise ValueError("missing individual retirement")
            p.stdin.write(b"A");p.stdin.flush()
            send(3,1,4);send(2,2,5,False)
            p.kill()
            if p.wait(timeout=5)!=-signal.SIGKILL:
                raise ValueError("wrong client exit")
            (out/"multisurface-exit.json").write_text(json.dumps({"returncode":p.returncode})+"\n")
        finally:
            if p.poll() is None:p.kill();p.wait()
            p.stdin.close();p.stdout.close()


def verify(out):
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
    from evidence import EVENT
    from lifecycle_evidence import ref
    trace=(out/"multisurface.trace").read_text(errors="replace")
    shared=bool(os.environ.get("SUPRA_SERVER_SHARED_SHM"))
    asynchronous=bool(os.environ.get("SUPRA_SERVER_ASYNC_BUFFERS"))
    destroyed_shared=False
    async_events=[]
    buffer_keys={}
    mapped_frames={}
    active={};xdgs={};tops={};callbacks={};buffers={}
    created=[];completed=[];retired=[];configures=[]
    for line in trace.splitlines():
        m=EVENT.search(line)
        if not m:continue
        iface,oid,name,args=m.groups()
        request="->" in line[:m.start()]
        if iface=="wl_display" and name=="error":raise ValueError("protocol error")
        if request and iface=="wl_compositor" and name=="create_surface":
            sid=ref(args,"wl_surface")
            if sid in active:raise ValueError("duplicate live surface ID")
            slot=len(created)+1
            created.append(sid)
            active[sid]={"slot":slot,"configured":False,"serial":None,"buffer":None,"cb":None,"mapped":False}
        elif request and iface=="xdg_wm_base" and name=="get_xdg_surface":
            sid=ref(args,"wl_surface");xid=ref(args,"xdg_surface")
            if sid not in active or xid in xdgs:raise ValueError("wrong role association")
            xdgs[xid]=sid
        elif request and iface=="xdg_surface" and name=="get_toplevel":
            tid=ref(args,"xdg_toplevel")
            if tid in tops:raise ValueError("duplicate top")
            tops[tid]=xdgs[oid]
        elif not request and iface=="xdg_surface" and name=="configure":
            a=active[xdgs[oid]]
            if a["serial"] is not None:raise ValueError("unexpected configure")
            a["serial"]=int(args);configures.append(int(args))
        elif request and iface=="xdg_surface" and name=="ack_configure":
            a=active[xdgs[oid]]
            if a["serial"]!=int(args):raise ValueError("wrong configure ack")
            a["configured"]=True
        elif request and iface=="wl_shm_pool" and name=="create_buffer":
            bid=ref(args,"wl_buffer")
            if bid in buffers:raise ValueError("duplicate buffer")
            buffers[bid]=None
        elif request and iface=="wl_surface" and name=="frame":
            a=active[oid];cb=ref(args,"wl_callback")
            if not a["configured"] or a["cb"] is not None or cb in callbacks:raise ValueError("wrong frame request")
            callbacks[cb]=oid;a["cb"]=cb
        elif request and iface=="wl_surface" and name=="attach":
            a=active[oid]
            if args.startswith("nil"):
                a["buffer"]=None;a["mapped"]=False
            else:
                bid=ref(args,"wl_buffer")
                if bid not in buffers or buffers[bid] is not None or not a["configured"]:
                    raise ValueError("wrong buffer ownership")
                buffers[bid]=(oid,False);a["buffer"]=bid
                if asynchronous:
                    slot=a["slot"]
                    frame=mapped_frames.get(slot,0)+1
                    mapped_frames[slot]=frame
                    buffer_keys[bid]=(slot,frame)
                    async_events.append(("attach",slot,frame))
        elif request and iface=="wl_surface" and name=="commit":
            a=active[oid]
            if a["buffer"] is not None:
                if a["cb"] is None:raise ValueError("missing callback")
                a["mapped"]=True
        elif not request and iface=="wl_buffer" and name=="release":
            sid,done=buffers[oid]
            if done or active[sid]["buffer"]!=oid:raise ValueError("wrong release")
            buffers[oid]=(sid,True)
            if asynchronous:async_events.append(("release",*buffer_keys[oid]))
        elif not request and iface=="wl_callback" and name=="done" and oid in callbacks:
            sid=callbacks.pop(oid);a=active[sid]
            if a["cb"]!=oid or not a["mapped"] or (not asynchronous and buffers[a["buffer"]]!=(sid,True)):
                raise ValueError("wrong callback/release order")
            if asynchronous:async_events.append(("done",*buffer_keys[a["buffer"]]))
            completed.append(a["slot"]);a["cb"]=None
        elif request and iface=="wl_buffer" and name=="destroy":
            sid,released=buffers.pop(oid)
            slot=active[sid]["slot"]
            if asynchronous:
                key=buffer_keys.pop(oid)
                if key not in ((1,1),(1,2)) or released!=(key==(1,2)):
                    raise ValueError("unexpected async destruction")
                async_events.append(("destroy",*key))
            elif not released or (slot!=1 and not (shared and slot==2 and not destroyed_shared and completed==[1,2,1])):
                raise ValueError("foreign buffer destroy")
            if slot==2:destroyed_shared=True
        elif request and iface=="xdg_toplevel" and name=="destroy":
            if active[tops.pop(oid)]["slot"]!=1:raise ValueError("foreign top destroy")
        elif request and iface=="xdg_surface" and name=="destroy":
            sid=xdgs.pop(oid)
            if sid in tops.values() or active[sid]["slot"]!=1:raise ValueError("role destruction order")
        elif request and iface=="wl_surface" and name=="destroy":
            a=active[oid]
            if a["mapped"] or a["cb"] is not None or oid in xdgs.values() or oid in tops.values():
                raise ValueError("surface destruction order")
            retired.append(a["slot"]);del active[oid]
    if len(created)!=3 or len(configures)!=3 or configures!=sorted(set(configures)) or completed!=[1,2,1,3,2] or retired!=[1] or sorted(a["slot"] for a in active.values())!=[2,3] or callbacks:
        raise ValueError("unexpected wire lifecycle")
    if json.loads((out/"multisurface-exit.json").read_text())!={"returncode":-9}:
        raise ValueError("wrong process interruption")
    log=(out/"server-renderer.log").read_text().splitlines()
    normalized=[];windows=[];objects=[]
    async_log=[]
    for line in log:
        if asynchronous and line.startswith("SUPRA_ASYNC_"):
            async_log.append(line.removeprefix("SUPRA_ASYNC_"))
            continue
        m=re.fullmatch(r"SUPRA_SURFACES_CREATE_(\d+)_OBJECT_(\d+)_WINDOW_(\d+)",line)
        if m:
            slot,obj,window=map(int,m.groups())
            objects.append(str(obj));windows.append(window);normalized.append(f"CREATE_{slot}")
        else:normalized.append(line.removeprefix("SUPRA_SURFACES_"))
    expected=["CONNECT","CREATE_1","FRAME_1_1","CREATE_2","FRAME_2_1","FRAME_1_2",
              "DESTROY_1_SURVIVOR_EXACT","CREATE_3","FRAME_3_1","FRAME_2_2","DISCONNECT_2","COMPLETE"]
    if shared:
        expected.insert(expected.index("DESTROY_1_SURVIVOR_EXACT"),"BUFFER_DESTROY_2_RETAINED")
        if not destroyed_shared:raise ValueError("missing explicit live-window buffer destruction")
    if asynchronous:
        expected[expected.index("DESTROY_1_SURVIVOR_EXACT")]="DESTROY_1"
    if normalized!=expected or objects!=created or windows!=sorted(set(windows)):
        raise ValueError("incorrect canonical lifetimes")
    files={"surface-1-frame-1.ppm":1,"surface-2-frame-1.ppm":2,"surface-1-frame-2.ppm":3,
           "surface-3-frame-1.ppm":4,"surface-2-frame-2.ppm":5,"survivor-after-surface-destroy.ppm":2}
    if shared:
        files.update({"surface-2-frame-1.ppm":1,"survivor-after-surface-destroy.ppm":1,
                      "survivor-after-buffer-destroy.ppm":1})
    if asynchronous:
        del files["survivor-after-surface-destroy.ppm"]
        if (out/"survivor-after-surface-destroy.ppm").exists():
            raise ValueError("unexpected duplicated survivor artifact")
    hashes={}
    for name,n in files.items():
        data=(out/name).read_bytes()
        if data!=fixture(n)[1]:raise ValueError("pixel mismatch "+name)
        hashes[name]=hashlib.sha256(data).hexdigest()
    report={"schema_version":1,"real_multisurface_connection_verified":True,
            "individual_surface_retirement_verified":True,"survivor_frame_retained_verified":True,
            "disconnect_two_mapped_surfaces_verified":True,"surface_wire_ids":created,
            "internal_windows":windows,"surface_id_reuse_observed":len(set(created))<3,
            "exact_rgb_pixels":len(files)*160*96,"sha256":hashes,
            "seat_multisurface_verified":False,"production_server_verified":False,"gpu_verified":False}
    if shared:
        from shared_shm_evidence import verify as verify_shared
        report.update(verify_shared(trace))
    if asynchronous:
        from async_buffer_evidence import verify as verify_async
        report.update(verify_async(async_events,async_log,log))
        if os.environ.get("SUPRA_SERVER_RETAINED_SHM"):
            from retained_shm_evidence import verify as verify_retained
            report.update(verify_retained(out,trace,fixture))
    if os.environ.get("SUPRA_SERVER_MULTISURFACE_SEAT"):
        from multisurface_seat_evidence import verify as verify_seat
        report.update(verify_seat(trace,created))
    (out/"multisurface-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))


if __name__=="__main__":
    if sys.argv[1]=="client":run(Path(sys.argv[2]),Path(sys.argv[3]))
    elif sys.argv[1]=="verify":verify(Path(sys.argv[2]))
    else:raise ValueError("unknown action")
