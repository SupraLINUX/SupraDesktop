"""Independent pool-generation and buffer-lifetime checks for shared backing."""
from evidence import EVENT
from lifecycle_evidence import ref


def verify(trace):
    pools={}
    buffers={}
    created=[]
    destroyed_pools=[]
    attachments=[]
    releases=[]
    destroys=[]
    next_pool=0
    for index,line in enumerate(trace.splitlines()):
        m=EVENT.search(line)
        if not m:continue
        iface,oid,event,args=m.groups()
        request="->" in line[:m.start()]
        if request and iface=="wl_shm" and event=="create_pool":
            pid=ref(args,"wl_shm_pool")
            if pid in pools or int(args.split(",")[-1])!=160*96*4:
                raise ValueError("wrong pool allocation")
            next_pool+=1
            pools[pid]=next_pool
        elif request and iface=="wl_shm_pool" and event=="create_buffer":
            bid=ref(args,"wl_buffer")
            fields=[v.strip() for v in args.split(",")]
            if bid in buffers or len(fields)!=6 or fields[1:]!=["0","160","96","640","1"]:
                raise ValueError("wrong shared buffer layout")
            key=(bid,pools[oid],index)
            buffers[bid]=key
            created.append(key)
        elif request and iface=="wl_shm_pool" and event=="destroy":
            destroyed_pools.append((pools.pop(oid),index))
        elif request and iface=="wl_surface" and event=="attach" and not args.startswith(("nil","null")):
            attachments.append((oid,buffers[ref(args,"wl_buffer")],index))
        elif not request and iface=="wl_buffer" and event=="release":
            releases.append((buffers[oid],index))
        elif request and iface=="wl_buffer" and event=="destroy":
            destroys.append((buffers.pop(oid),index))
    if len(created)!=5 or len(attachments)!=5 or len(releases)!=5:
        raise ValueError("incorrect pool/buffer fixture")
    a,b,c=created[:3]
    if len({a[0],b[0],c[0]})!=3 or [x[1] for x in created]!=[1,1,1,2,3]:
        raise ValueError("three separate proxies must share exactly one backing pool")
    if [x[1] for x in attachments]!=created or [x[0] for x in releases]!=created:
        raise ValueError("wrong attachment/release mapping")
    if attachments[0][0]!=attachments[2][0] or attachments[1][0]!=attachments[4][0] or attachments[0][0]==attachments[1][0]:
        raise ValueError("wrong surface ownership")
    if [x[0] for x in destroyed_pools]!=[1,2,3] or not c[2]<destroyed_pools[0][1]<attachments[0][2]:
        raise ValueError("pool must be destroyed before shared buffers are attached")
    if not releases[0][1]<releases[1][1]<attachments[2][2]<releases[2][1]:
        raise ValueError("shared storage reuse before releases")
    if [x[0] for x in destroys]!=[b,a,c] or not releases[2][1]<destroys[0][1]<destroys[1][1]:
        raise ValueError("wrong independent buffer retirement")
    return {"shared_shm_backing_verified":True,"distinct_shared_buffer_proxies":[a[0],b[0],c[0]],
            "pool_destroy_before_commit_verified":True,"shared_storage_rewrite_after_release_verified":True,
            "mapped_window_buffer_destroy_verified":True,"same_buffer_multiple_surfaces_verified":False}
