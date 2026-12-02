"""Independently check fresh reads through actual retained libwayland refs."""
import hashlib
import re


def verify(out,trace,fixture):
    # Each original attachment gets a distinct server-side retention ordinal.
    from evidence import EVENT
    from lifecycle_evidence import ref
    attached=[]
    for line in trace.splitlines():
        m=EVENT.search(line)
        if m and "->" in line[:m.start()] and m[1]=="wl_surface" and m[3]=="attach" and not m[4].startswith("nil"):
            attached.append(int(ref(m[4],"wl_buffer")))
    if len(attached)!=5:raise ValueError("incorrect retained attachments")
    lines=[line for line in (out/"server.log").read_text().splitlines() if line.startswith("SUPRA_SHM_")]
    expected=[
        f"SUPRA_SHM_RETAIN 1 {attached[0]}",f"SUPRA_SHM_RETAIN 2 {attached[1]}",f"SUPRA_SHM_RETAIN 3 {attached[2]}",
        "SUPRA_SHM_READ 2 live","SUPRA_SHM_UNREF 2","SUPRA_SHM_READ 3 live","SUPRA_SHM_UNREF 3",
        "SUPRA_SHM_DESTROY 1",f"SUPRA_SHM_RETAIN 4 {attached[3]}","SUPRA_SHM_READ 1 dead","SUPRA_SHM_UNREF 1",
        f"SUPRA_SHM_RETAIN 5 {attached[4]}"]
    if lines[:len(expected)]!=expected:raise ValueError(f"wrong retained chronology: {lines}")
    tail=lines[len(expected):]
    if set(tail[:2])!={"SUPRA_SHM_DESTROY 4","SUPRA_SHM_DESTROY 5"} or tail[2:]!=[
        "SUPRA_SHM_CLIENT_GONE","SUPRA_SHM_READ 5 dead","SUPRA_SHM_UNREF 5","SUPRA_SHM_READ 4 dead","SUPRA_SHM_UNREF 4"]:
        raise ValueError("read before actual client resource destruction")
    hashes={}
    for slot,frame,n in ((1,1,1),(2,1,2),(1,2,3),(3,1,4),(2,2,5)):
        name=f"retained-{slot}-{frame}.ppm"
        data=(out/name).read_bytes()
        if data!=fixture(n)[1]:raise ValueError("fresh retained bytes mismatch "+name)
        hashes[name]=hashlib.sha256(data).hexdigest()
    return {"client_mapping_retained_verified":True,"retained_shm_read_after_resource_destroy_verified":True,
            "retained_shm_read_after_client_destroy_verified":True,"retained_shm_refs_released":5,
            "retained_shm_reads_after_resource_destroy":3,"retained_shm_rgb_pixels":5*160*96,
            "retained_shm_sha256":hashes,"gpu_fence_verified":False,"hostile_shm_verified":False}
