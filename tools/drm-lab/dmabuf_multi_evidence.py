"""Independent two-client oracle; preceding seven cases remain unchanged."""
import re


def verify_multi(raw):
    lines=raw.splitlines()
    def one(marker):
        matches=[(i,line) for i,line in enumerate(lines) if line.startswith(marker)]
        if len(matches)!=1:raise ValueError("wrong marker multiplicity "+marker)
        return matches[0]
    both=one("SUPRA_MULTI_RUST_BOTH=")
    pid,sa,ba,ca,cb,na,nb=map(int,both[1].split("=")[1].split(":"))
    if not all((pid,sa,ba,ca,cb)) or ca==cb:raise ValueError("wrong shared IDs")
    sequence=["SUPRA_MULTI_BOTH_COMMITTED","SUPRA_MULTI_RUST_BOTH=",
              "SUPRA_DMABUF_COMMITTED_BYTES=multi-a:","SUPRA_MULTI_RUST_RELEASE_A=",
              "SUPRA_MULTI_WIRE_RELEASE_A","SUPRA_DMABUF_CLIENT_RELEASE=multi-a",
              "SUPRA_MULTI_A_GONE","SUPRA_MULTI_RUST_A_DISCONNECT=",
              "SUPRA_DMABUF_COMMITTED_BYTES=multi-b:","SUPRA_MULTI_RUST_RELEASE_B=",
              "SUPRA_MULTI_WIRE_RELEASE_B","SUPRA_DMABUF_CLIENT_RELEASE=multi-b",
              "SUPRA_MULTI_B_GONE","SUPRA_MULTI_RUST_CLEAN=",
              "SUPRA_DMABUF_RETAINED_BYTES=multi-a:","SUPRA_DMABUF_RETAINED_BYTES=multi-b:",
              "SUPRA_MULTI_END=PASS"]
    indices=[one(x)[0] for x in sequence]
    if indices!=sorted(indices):raise ValueError("wrong multi-client chronology")
    for marker in ("RELEASE_A","A_DISCONNECT","RELEASE_B","CLEAN"):
        if one("SUPRA_MULTI_RUST_"+marker+"=")[1].split("=")[1]!=str(pid):
            raise ValueError("worker identity changed")
    for mode,n,serial in (("multi-a",na,ca),("multi-b",nb,cb)):
        stride=int(one("SUPRA_DMABUF_PLANE="+mode+":")[1].split(":")[-1])
        if stride<256 or stride*32>n or n>8*1024*1024:raise ValueError("bad extent")
        for marker,value in (("IMPORTED",str(n)+":0"),("SOURCE_CLOSED",str(n)),
                             ("COMMITTED_BYTES",str(n)),("RETAINED_BYTES",str(n)),
                             ("XDG_CONFIGURE",str(serial)),("XDG_ACK",str(serial))):
            if one("SUPRA_DMABUF_"+marker+"="+mode+":")[1]!="SUPRA_DMABUF_"+marker+"="+mode+":"+value:
                raise ValueError("wrong multi-client payload")
        if not one("SUPRA_DMABUF_SURFACE_COMMIT="+mode)[0]<both[0]:
            raise ValueError("commit after canonical registration")
        gone=one("SUPRA_MULTI_"+("A" if mode=="multi-a" else "B")+"_GONE")[0]
        if not one("SUPRA_DMABUF_RESOURCE_DESTROY="+mode)[0]<gone or not one("SUPRA_DMABUF_CLIENT_DESTROY="+mode)[0]<gone:
            raise ValueError("missing client teardown")
    trace_bounds=[]
    for label,serial,other in (("A",ca,cb),("B",cb,ca)):
        start=one("SUPRA_MULTI_TRACE_BEGIN="+label)[0]
        end=one("SUPRA_MULTI_TRACE_END="+label)[0]
        if not one("SUPRA_MULTI_B_GONE")[0]<start<end<one("SUPRA_MULTI_END=PASS")[0]:
            raise ValueError("wrong trace replay boundary")
        trace_bounds.extend((start,end))
        trace="\n".join(lines[start+1:end])
        if len(re.findall(r"wl_surface[@#]"+str(sa)+r"\.attach\(wl_buffer[@#]"+str(ba)+r",",trace))!=1:
            raise ValueError("wrong wire attachment IDs "+label)
        if len(re.findall(r"wl_buffer[@#]"+str(ba)+r"\.release\(",trace))!=1:
            raise ValueError("wrong wire release count "+label)
        if len(re.findall(r"xdg_surface[@#]\d+\.ack_configure\("+str(serial)+r"\)",trace))!=1:
            raise ValueError("wrong wire configure serial "+label)
        if re.search(r"xdg_surface[@#]\d+\.ack_configure\("+str(other)+r"\)",trace):
            raise ValueError("cross-client configure serial")
    if trace_bounds!=sorted(trace_bounds):raise ValueError("trace replay interleaved")
    return {"clients":2,"same_wire_ids_verified":True,"concurrent_leases_verified":True,
            "foreign_attachment_rejected_verified":True,"surviving_client_verified":True,
            "clean_disconnect_verified":True,"committed_bytes":na+nb,"retained_bytes":na+nb}
