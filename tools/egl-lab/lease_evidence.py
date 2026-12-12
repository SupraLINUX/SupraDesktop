"""Independent per-lease pixel and chronology oracle.
The original DRM/Wayland oracle must have passed before this is called.
"""
import hashlib,json,sys
from pathlib import Path
out=Path(sys.argv[1])
report=json.loads((out/"dmabuf-report.json").read_text())
if not report["persistent_multiclient_verified"] or not report["explicit_acquire_before_consume_verified"]:
    raise ValueError("missing canonical DMA-BUF regression")
lines=(out/"console.log").read_text(errors="replace").splitlines()
def index(prefix,start=0):
    return next(i for i in range(start,len(lines)) if lines[i].startswith(prefix))
cases=[("xdg-lease",4,0,"SUPRA_DMABUF_RUST_LEASE=xdg-lease:","SUPRA_DMABUF_RUST_RELEASE=xdg-lease:"),
       ("explicit-sync",5,0,"SUPRA_DMABUF_RUST_LEASE=explicit-sync:","SUPRA_DMABUF_RUST_RELEASE=explicit-sync:"),
       ("persistent-1",6,0,"SUPRA_DMABUF_PERSISTENT_LEASE=xdg-persistent:","SUPRA_DMABUF_PERSISTENT_RELEASE=xdg-persistent:"),
       ("persistent-2",6,73,"SUPRA_DMABUF_PERSISTENT_LEASE=xdg-persistent:","SUPRA_DMABUF_PERSISTENT_RELEASE=xdg-persistent:"),
       ("multi-a",7,0,"SUPRA_MULTI_RUST_BOTH=","SUPRA_MULTI_RUST_RELEASE_A="),
       ("multi-b",8,0,"SUPRA_MULTI_RUST_A_DISCONNECT=","SUPRA_MULTI_RUST_RELEASE_B=")]
results=[]
cursor=0
for mode,case,delta,start,end in cases:
    begin=index(start,cursor)
    consume=index("SUPRA_EGL_LEASE_BEGIN="+mode,begin)
    read=index("SUPRA_EGL_LEASE_PIXELS="+mode+":",consume)
    complete=index("SUPRA_EGL_LEASE_COMPLETE="+mode+":256:2048:1",read)
    release=index(end,complete)
    if not begin<consume<read<complete<release:raise ValueError("invalid lease chronology")
    if mode=="explicit-sync" and not index("SUPRA_DMABUF_ACQUIRE_READY=explicit-sync")<begin<release<index("SUPRA_DMABUF_POINT_RELEASE=explicit-sync"):
        raise ValueError("GLES not between acquire and explicit release")
    actual=bytes.fromhex(lines[read].split(":",1)[1])
    def byte(i):return (i*37+i//7+19+case*53+delta)&255
    expected=bytes(v for i in range(0,8192,4) for v in (byte(i+2),byte(i+1),byte(i),255))
    if actual!=expected:raise ValueError("wrong lease readback "+mode)
    results.append({"mode":mode,"pixels":2048,"sha256":hashlib.sha256(actual).hexdigest(),"different_pixels":0})
    cursor=release+1
if sum(s.startswith("SUPRA_EGL_LEASE_COMPLETE=") for s in lines)!=len(cases):
    raise ValueError("unexpected lease completions")
result={"schema":1,"actual_wayland_dmabuf_egl_lease_verified":True,"canonical_release_after_gl_completion":True,
        "explicit_cpu_timeline_with_gl_completion_verified":True,"persistent_buffer_rewrite_verified":True,
        "multiclient_isolation_verified":True,"physical_gpu_verified":False,"native_fence_fd_verified":False,
        "zero_copy_verified":False,"leases":results}
(out/"egl-lease-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
print(json.dumps(result,sort_keys=True))
