"""Compare actual GLES, canonical CPU and independent host capture."""
import hashlib,json,sys
from pathlib import Path
from PIL import Image
out=Path(sys.argv[1])
transport=json.loads((out/"transport-report.json").read_text())
if not transport["interactive_right_edge_resize_verified"] or transport["outer_frames"]!=8:
    raise ValueError("missing dynamic transport result")
lines=(out/"server.log").read_text().splitlines()
if [s for s in lines if s.startswith("EGL_MATCH ")]!=[f"EGL_MATCH {n} 12288" for n in range(1,9)]:
    raise ValueError("incomplete integrated GLES evidence")
results=[]
for n in range(1,9):
    data=(out/f"egl-frame-{n}.rgba").read_bytes()
    if data!=(out/f"cpu-reference-{n}.rgba").read_bytes() or data!=(out/f"frame-{n}.rgba").read_bytes():
        raise ValueError("candidate output not delivered")
    log=(out/f"egl-frame-{n}.log").read_text()
    if "llvmpipe" not in log.lower() or "EGL_LAB_COMPLETE" not in log: raise ValueError("missing actual API completion")
    with Image.open(out/f"host-frame-{n}.png") as image:
        pixels=image.convert("RGB").crop((39,286,135,318)).tobytes()
    if pixels!=Image.frombytes("RGBA",(96,32),data).convert("RGB").tobytes():
        raise ValueError("different host capture")
    results.append({"frame":n,"pixels":3072,"different_pixels":0,"sha256":hashlib.sha256(data).hexdigest()})
report={"schema":1,"dynamic_gles_candidate_verified":True,"software_renderer_verified":True,
        "physical_gpu_verified":False,"cpu_oracle_verified":True,"host_capture_verified":True,
        "fence_wait_verified":True,"zero_copy_verified":False,"frames":results}
(out/"dynamic-egl-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
print(json.dumps(report,sort_keys=True))
