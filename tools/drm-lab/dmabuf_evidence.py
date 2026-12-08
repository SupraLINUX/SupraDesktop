"""Validate actual transport chronology and independently bounded byte counts.

Includes bare and XDG surface commits; the latter uses canonical Rust
lease completion. Neither presents pixels or implements a general importer.
"""
import json
from pathlib import Path
import re
import sys


def verify(out):
    raw=(out/"console.log").read_text(errors="replace")
    markers=[s for s in raw.splitlines() if s.startswith("SUPRA_DMABUF_")]
    expected=[]
    sizes=[]
    for mode,immed in (("async",0),("immediate",1)):
        expected.append("SUPRA_DMABUF_CASE_BEGIN="+mode)
        expected.append(r"SUPRA_DMABUF_PLANE="+mode+r":0:0:(\d+)")
        expected.append(r"SUPRA_DMABUF_IMPORTED="+mode+r":(\d+):"+str(immed))
        expected.append(r"SUPRA_DMABUF_SOURCE_CLOSED="+mode+r":(\d+)")
        expected.extend(["SUPRA_DMABUF_RESOURCE_DESTROY="+mode,"SUPRA_DMABUF_CLIENT_DESTROY="+mode,
                         "SUPRA_DMABUF_CLIENT_GONE="+mode,r"SUPRA_DMABUF_RETAINED_BYTES="+mode+r":(\d+)",
                         "SUPRA_DMABUF_CASE_END="+mode+":PASS"])
    expected.extend(["SUPRA_DMABUF_CASE_BEGIN=bad-stride","SUPRA_DMABUF_PLANE=bad-stride:0:0:1",
                     "SUPRA_DMABUF_REJECT=bad-stride:6","SUPRA_DMABUF_CLIENT_ERROR=bad-stride:6",
                     r"SUPRA_DMABUF_SOURCE_CLOSED=bad-stride:(\d+)","SUPRA_DMABUF_CLIENT_GONE=bad-stride",
                     "SUPRA_DMABUF_CASE_END=bad-stride:PASS"])
    mode="surface-commit"
    expected.extend(["SUPRA_DMABUF_CASE_BEGIN="+mode,
                     r"SUPRA_DMABUF_PLANE="+mode+r":0:0:(\d+)",
                     r"SUPRA_DMABUF_IMPORTED="+mode+r":(\d+):0",
                     r"SUPRA_DMABUF_SOURCE_CLOSED="+mode+r":(\d+)",
                     "SUPRA_DMABUF_SURFACE_ATTACH="+mode,
                     "SUPRA_DMABUF_SURFACE_COMMIT="+mode,
                     r"SUPRA_DMABUF_COMMITTED_BYTES="+mode+r":(\d+)",
                     "SUPRA_DMABUF_RELEASE="+mode,
                     "SUPRA_DMABUF_CLIENT_RELEASE="+mode,
                     "SUPRA_DMABUF_RESOURCE_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_GONE="+mode,
                     r"SUPRA_DMABUF_RETAINED_BYTES="+mode+r":(\d+)",
                     "SUPRA_DMABUF_CASE_END="+mode+":PASS"])
    mode="xdg-lease"
    expected.extend(["SUPRA_DMABUF_CASE_BEGIN="+mode,
                     r"SUPRA_DMABUF_PLANE="+mode+r":0:0:(\d+)",
                     r"SUPRA_DMABUF_IMPORTED="+mode+r":(\d+):0",
                     r"SUPRA_DMABUF_SOURCE_CLOSED="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_XDG_CONFIGURE="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_XDG_ACK="+mode+r":(\d+)",
                     "SUPRA_DMABUF_SURFACE_ATTACH="+mode,
                     "SUPRA_DMABUF_SURFACE_COMMIT="+mode,
                     r"SUPRA_DMABUF_RUST_LEASE="+mode+r":(\d+):(\d+):(\d+):(\d+)",
                     r"SUPRA_DMABUF_COMMITTED_BYTES="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_RUST_RELEASE="+mode+r":(\d+)",
                     "SUPRA_DMABUF_RELEASE="+mode,
                     "SUPRA_DMABUF_CLIENT_RELEASE="+mode,
                     "SUPRA_DMABUF_RESOURCE_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_GONE="+mode,
                     r"SUPRA_DMABUF_RETAINED_BYTES="+mode+r":(\d+)",
                     "SUPRA_DMABUF_CASE_END="+mode+":PASS"])
    mode="explicit-sync"
    expected.extend(["SUPRA_DMABUF_CASE_BEGIN="+mode,
                     r"SUPRA_DMABUF_PLANE="+mode+r":0:0:(\d+)",
                     r"SUPRA_DMABUF_IMPORTED="+mode+r":(\d+):0",
                     r"SUPRA_DMABUF_SOURCE_CLOSED="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_XDG_CONFIGURE="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_XDG_ACK="+mode+r":(\d+)",
                     "SUPRA_DMABUF_TIMELINE_IMPORTED="+mode,
                     "SUPRA_DMABUF_SURFACE_ATTACH="+mode,
                     "SUPRA_DMABUF_SURFACE_COMMIT="+mode,
                     "SUPRA_DMABUF_ACQUIRE_BLOCKED="+mode,
                     "SUPRA_DMABUF_CLIENT_SIGNAL="+mode,
                     "SUPRA_DMABUF_ACQUIRE_READY="+mode,
                     r"SUPRA_DMABUF_RUST_LEASE="+mode+r":(\d+):(\d+):(\d+):(\d+)",
                     r"SUPRA_DMABUF_COMMITTED_BYTES="+mode+r":(\d+)",
                     r"SUPRA_DMABUF_RUST_RELEASE="+mode+r":(\d+)",
                     "SUPRA_DMABUF_POINT_RELEASE="+mode,
                     "SUPRA_DMABUF_CLIENT_POINT="+mode,
                     "SUPRA_DMABUF_RESOURCE_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_DESTROY="+mode,
                     "SUPRA_DMABUF_CLIENT_GONE="+mode,
                     r"SUPRA_DMABUF_RETAINED_BYTES="+mode+r":(\d+)",
                     "SUPRA_DMABUF_CASE_END="+mode+":PASS"])
    if len(markers)!=len(expected):raise ValueError(f"Unexpected markers: {markers}")
    for pattern,line in zip(expected,markers):
        if re.fullmatch(pattern,line) is None:raise ValueError("Wrong DMA-BUF chronology: "+line)
    for mode in ("async","immediate","surface-commit","xdg-lease","explicit-sync"):
        def numbers(key):
            return [int(x) for x in next(s for s in markers if s.startswith(key+"="+mode+":")).split(":")[1:]]
        stride=numbers("SUPRA_DMABUF_PLANE")[-1]
        n,immed=numbers("SUPRA_DMABUF_IMPORTED")
        if stride<256 or stride*32>n or n>8*1024*1024 or numbers("SUPRA_DMABUF_SOURCE_CLOSED")!=[n] or numbers("SUPRA_DMABUF_RETAINED_BYTES")!=[n]:
            raise ValueError("Invalid size/lifetime evidence")
        if mode in ("surface-commit","xdg-lease","explicit-sync") and numbers("SUPRA_DMABUF_COMMITTED_BYTES")!=[n]:
            raise ValueError("Wrong committed byte count")
        if mode in ("xdg-lease","explicit-sync"):
            surface,buffer,serial,lease_size=numbers("SUPRA_DMABUF_RUST_LEASE")
            if not all((surface,buffer,serial)) or lease_size!=n or numbers("SUPRA_DMABUF_RUST_RELEASE")!=[buffer] or numbers("SUPRA_DMABUF_XDG_ACK")!=[serial] or numbers("SUPRA_DMABUF_XDG_CONFIGURE")!=[serial]:
                raise ValueError("Wrong canonical lease identity")
        sizes.append(n)
    # Real libwayland client debug trace must contain the requested messages,
    # including the fatal protocol error. Accept @ and # trace delimiters.
    for method,number in (("add",6),("create",5),("create_immed",1),("created",4)):
        if len(re.findall(r"zwp_linux_buffer_params_v1[@#]\d+\."+method+r"\(",raw))!=number:
            raise ValueError("Wrong Wayland trace count "+method)
    if not re.search(r"wl_display[@#]\d+\.error\(",raw):raise ValueError("Missing wire error")
    for interface,method,count in (("wl_surface","attach",3),("wl_surface","commit",5),("wl_buffer","release",2),
                                   ("xdg_surface","configure",2),("xdg_surface","ack_configure",2),
                                   ("wp_linux_drm_syncobj_manager_v1","import_timeline",1),
                                   ("wp_linux_drm_syncobj_surface_v1","set_acquire_point",1),
                                   ("wp_linux_drm_syncobj_surface_v1","set_release_point",1)):
        if len(re.findall(interface+r"[@#]\d+\."+method+r"\(",raw))!=count:
            raise ValueError("Wrong commit wire trace count "+method)
    if not re.search(r"wl_surface[@#]"+str(surface)+r"\.attach\(wl_buffer[@#]"+str(buffer)+r",",raw):
        raise ValueError("Canonical attachment differs from wire")
    if not re.search(r"xdg_surface[@#]\d+\.ack_configure\("+str(serial)+r"\)",raw):
        raise ValueError("Canonical serial differs from wire")
    for method,low in (("set_acquire_point",2),("set_release_point",3)):
        if not re.search(r"wp_linux_drm_syncobj_surface_v1[@#]\d+\."+method+r"\(wp_linux_drm_syncobj_timeline_v1[@#]\d+, 1, "+str(low)+r"\)",raw):
            raise ValueError("Incorrect 64-bit timeline point")
    result={"schema":4,"linux_dmabuf_v3_verified":True,"real_fd_transfer_verified":True,
            "async_create_verified":True,"immediate_create_verified":True,"invalid_stride_rejected_verified":True,
            "producer_and_protocol_object_destroyed_before_read_verified":True,"exact_retained_bytes":sum(sizes),
            "allocations":sizes,"wayland_surface_commit_verified":True,"committed_cpu_bytes":sum(sizes[-3:]),
            "canonical_rust_lease_bytes":sum(sizes[-2:]),
            "wire_release_after_cpu_consumption_verified":True,"presentation_verified":False,
            "canonical_rust_commit_verified":True,"explicit_sync_protocol_verified":True,"explicit_cpu_timeline_bytes":sizes[-1],
            "explicit_acquire_before_consume_verified":True,"explicit_release_after_consume_verified":True,
            "explicit_no_wire_release_verified":True,
            "gpu_fence_verified":False,"production_import_verified":False}
    (out/"dmabuf-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__":verify(Path(sys.argv[1]))
