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
    if len(markers)!=len(expected):raise ValueError(f"Unexpected markers: {markers}")
    for pattern,line in zip(expected,markers):
        if re.fullmatch(pattern,line) is None:raise ValueError("Wrong DMA-BUF chronology: "+line)
    for mode in ("async","immediate","surface-commit","xdg-lease"):
        def numbers(key):
            return [int(x) for x in next(s for s in markers if s.startswith(key+"="+mode+":")).split(":")[1:]]
        stride=numbers("SUPRA_DMABUF_PLANE")[-1]
        n,immed=numbers("SUPRA_DMABUF_IMPORTED")
        if stride<256 or stride*32>n or n>8*1024*1024 or numbers("SUPRA_DMABUF_SOURCE_CLOSED")!=[n] or numbers("SUPRA_DMABUF_RETAINED_BYTES")!=[n]:
            raise ValueError("Invalid size/lifetime evidence")
        if mode in ("surface-commit","xdg-lease") and numbers("SUPRA_DMABUF_COMMITTED_BYTES")!=[n]:
            raise ValueError("Wrong committed byte count")
        if mode=="xdg-lease":
            surface,buffer,serial,lease_size=numbers("SUPRA_DMABUF_RUST_LEASE")
            if not all((surface,buffer,serial)) or lease_size!=n or numbers("SUPRA_DMABUF_RUST_RELEASE")!=[buffer] or numbers("SUPRA_DMABUF_XDG_ACK")!=[serial] or numbers("SUPRA_DMABUF_XDG_CONFIGURE")!=[serial]:
                raise ValueError("Wrong canonical lease identity")
        sizes.append(n)
    # Real libwayland client debug trace must contain the requested messages,
    # including the fatal protocol error. Accept @ and # trace delimiters.
    for method,number in (("add",5),("create",4),("create_immed",1),("created",3)):
        if len(re.findall(r"zwp_linux_buffer_params_v1[@#]\d+\."+method+r"\(",raw))!=number:
            raise ValueError("Wrong Wayland trace count "+method)
    if not re.search(r"wl_display[@#]\d+\.error\(",raw):raise ValueError("Missing wire error")
    for interface,method,count in (("wl_surface","attach",2),("wl_surface","commit",3),("wl_buffer","release",2),
                                   ("xdg_surface","configure",1),("xdg_surface","ack_configure",1)):
        if len(re.findall(interface+r"[@#]\d+\."+method+r"\(",raw))!=count:
            raise ValueError("Wrong commit wire trace count "+method)
    if not re.search(r"wl_surface[@#]"+str(surface)+r"\.attach\(wl_buffer[@#]"+str(buffer)+r",",raw):
        raise ValueError("Canonical attachment differs from wire")
    if not re.search(r"xdg_surface[@#]\d+\.ack_configure\("+str(serial)+r"\)",raw):
        raise ValueError("Canonical serial differs from wire")
    result={"schema":3,"linux_dmabuf_v3_verified":True,"real_fd_transfer_verified":True,
            "async_create_verified":True,"immediate_create_verified":True,"invalid_stride_rejected_verified":True,
            "producer_and_protocol_object_destroyed_before_read_verified":True,"exact_retained_bytes":sum(sizes),
            "allocations":sizes,"wayland_surface_commit_verified":True,"committed_cpu_bytes":sum(sizes[-2:]),
            "canonical_rust_lease_bytes":sizes[-1],
            "wire_release_after_cpu_consumption_verified":True,"presentation_verified":False,
            "canonical_rust_commit_verified":True,"explicit_sync_protocol_verified":False,
            "gpu_fence_verified":False,"production_import_verified":False}
    (out/"dmabuf-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__":verify(Path(sys.argv[1]))
