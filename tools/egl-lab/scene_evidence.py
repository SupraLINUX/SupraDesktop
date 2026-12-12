"""Independent real two-client scene pixels and lease lifetime chronology."""
import hashlib,json,sys
from pathlib import Path
out=Path(sys.argv[1])
lease=json.loads((out/"egl-lease-report.json").read_text())
if not lease["multiclient_isolation_verified"]:raise ValueError("missing lease gate")
lines=(out/"console.log").read_text(errors="replace").splitlines()
def one(prefix):
    hits=[(i,line) for i,line in enumerate(lines) if line.startswith(prefix)]
    if len(hits)!=1:raise ValueError("wrong marker multiplicity "+prefix)
    return hits[0]
def pixel(case,x,y):
    offset=(y*64+x)*4
    def b(i):return (i*37+i//7+19+case*53)&255
    return (b(offset+2),b(offset+1),b(offset),255)
frames=[]
for mode,start,end in (("both","SUPRA_MULTI_RUST_BOTH=","SUPRA_MULTI_RUST_RELEASE_A="),
                       ("only-b","SUPRA_MULTI_RUST_A_DISCONNECT=","SUPRA_MULTI_RUST_RELEASE_B=")):
    begin=one("SUPRA_EGL_SCENE_BEGIN="+mode)[0]
    read,line=one("SUPRA_EGL_SCENE_PIXELS="+mode+":")
    complete,marker=one("SUPRA_EGL_SCENE_COMPLETE="+mode+":")
    if marker!=f"SUPRA_EGL_SCENE_COMPLETE={mode}:3072" or not one(start)[0]<begin<read<complete<one(end)[0]:
        raise ValueError("wrong scene lifetime")
    actual=bytes.fromhex(line.split(":",1)[1])
    expected=bytes(v for y in range(32) for x in range(96) for v in
        (pixel(8,x-32,y) if x>=32 else pixel(7,x,y) if mode=="both" else (0,0,0,255)))
    if actual!=expected:raise ValueError("incorrect stacking or retained pixels "+mode)
    frames.append({"mode":mode,"pixels":3072,"different_pixels":0,"sha256":hashlib.sha256(actual).hexdigest()})
report={"schema":1,"canonical_two_client_dmabuf_scene_verified":True,"survivor_only_after_disconnect_verified":True,
        "composition_before_release_verified":True,"physical_gpu_verified":False,"zero_copy_verified":False,
        "host_presentation_verified":False,"frames":frames}
(out/"egl-scene-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
print(json.dumps(report,sort_keys=True))
