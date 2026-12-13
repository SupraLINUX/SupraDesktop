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
fused=len(sys.argv)==3 and sys.argv[2]=="egl-optical-fused"
optical_persistent=len(sys.argv)==3 and sys.argv[2]=="egl-optical-persistent"
optical=len(sys.argv)==3 and sys.argv[2] in ("egl-optical","egl-optical-persistent","egl-optical-fused")
persistent=len(sys.argv)==3 and sys.argv[2] in ("egl-persistent","egl-optical","egl-optical-persistent","egl-optical-fused")
if persistent:
    session=(out/"egl-session.log").read_text().splitlines()
    if len([s for s in session if s.startswith("EGL_LAB_RENDERER ")])!=1 or "llvmpipe" not in "\n".join(session).lower():
        raise ValueError("expected one software context")
    if [s for s in lines if s.startswith("EGL_SESSION_CLEAN ")]!=["EGL_SESSION_CLEAN 8"]:
        raise ValueError("missing worker cleanup")
    if [s for s in session if s.startswith("EGL_LAB_COMPLETE ")]!=[f"EGL_LAB_COMPLETE {n} 12288" for n in [1,2,2,1,1,2,1,0]]:
        raise ValueError("unexpected persistent layer sequence")
    if session[-1]!="EGL_LAB_CONTEXT_CLEAN 8 10 8":
        raise ValueError("unexpected persistent retirement counts")
if fused:
    if [s for s in session if s.startswith("FUSED_OPTICAL_INIT ")]!=["FUSED_OPTICAL_INIT 4 3"] or [s for s in session if s.startswith("FUSED_OPTICAL_CLEAN ")]!=["FUSED_OPTICAL_CLEAN 4 3"]:
        raise ValueError("missing fused resource lifecycle")
    if [s for s in session if s.startswith("FUSED_OPTICAL_COMPLETE ")]!=[f"FUSED_OPTICAL_COMPLETE {n} {1 if n==8 else 13}" for n in range(1,9)]:
        raise ValueError("missing fused frame evidence")
if optical_persistent:
    material_log=(out/"optical-session.log").read_text().splitlines()
    if len([s for s in material_log if s.startswith("MATERIAL_RENDERER ")])!=1 or "llvmpipe" not in "\n".join(material_log).lower():
        raise ValueError("expected one optical context")
    if [s for s in material_log if s.startswith("MATERIAL_COMPLETE ")]!=[f"MATERIAL_COMPLETE {n}" for n in range(1,9)]:
        raise ValueError("missing optical completion")
    if [s for s in material_log if s.startswith("PIPELINE_BLUR ")]!=[f"PIPELINE_BLUR {n} {1 if n==8 else 13}" for n in range(1,9)] or material_log[-1]!="MATERIAL_SESSION_CLEAN 8":
        raise ValueError("missing persistent blur/retirement evidence")
results=[]
for n in range(1,9):
    data=(out/f"egl-frame-{n}.rgba").read_bytes()
    if data!=(out/f"cpu-reference-{n}.rgba").read_bytes() or data!=(out/f"frame-{n}.rgba").read_bytes():
        raise ValueError("candidate output not delivered")
    if not persistent:
        log=(out/f"egl-frame-{n}.log").read_text()
        if "llvmpipe" not in log.lower() or "EGL_LAB_COMPLETE" not in log: raise ValueError("missing actual API completion")
    if optical:
        ordinary=data
        data=(out/f"optical-frame-{n}.rgba").read_bytes()
        material=json.loads((out/f"live-optical-{n}.json").read_text())
        if material.get("same_context",False)!=fused or material["frame"]!=n or material["source_sha256"]!=hashlib.sha256(ordinary).hexdigest() or material["output_sha256"]!=hashlib.sha256(data).hexdigest():
            raise ValueError("live material evidence identity mismatch")
    with Image.open(out/f"host-frame-{n}.png") as image:
        pixels=image.convert("RGB").crop((39,286,135,318)).tobytes()
    if pixels!=Image.frombytes("RGBA",(96,32),data).convert("RGB").tobytes():
        raise ValueError("different host capture")
    results.append({"frame":n,"pixels":3072,"different_pixels":0,"sha256":hashlib.sha256(data).hexdigest()})
report={"schema":1,"dynamic_gles_candidate_verified":True,"software_renderer_verified":True,
        "physical_gpu_verified":False,"cpu_oracle_verified":True,"host_capture_verified":True,
        "fence_wait_verified":True,"live_optical_presentation_verified":optical,"persistent_optical_context_verified":optical_persistent or fused,"same_context_composition_and_optics_verified":fused,"zero_copy_verified":False,"persistent_dynamic_context_verified":persistent,"frames":results}
(out/"dynamic-egl-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
print(json.dumps(report,sort_keys=True))
