"""Independent actual import oracle; distinguish BLOCKED from failure."""
import json,re,hashlib,sys
from pathlib import Path
out=Path(sys.argv[1])
lines=(out/"console.log").read_text(errors="replace").splitlines()
blocked=[x for x in lines if x.startswith("SUPRA_EGL_DMABUF_BLOCKED=")]
if blocked:
    report={"schema":1,"status":"BLOCKED","reason":blocked[-1].split("=",1)[1],"dma_buf_egl_import_verified":False,"physical_gpu_verified":False}
else:
    pixels=[x.split("=",1)[1] for x in lines if x.startswith("SUPRA_EGL_DMABUF_PIXELS=")]
    completed=[x.split("=",1)[1] for x in lines if x.startswith("SUPRA_EGL_DMABUF_COMPLETE=")]
    expected=bytes(v%256 for y in range(32) for x in range(64) for v in (x*3+y*17+29,x*13+y*3+11,x*5+y*7+3,255))
    if len(pixels)!=1 or len(completed)!=1 or not re.fullmatch(r"[0-9]+:2048:1",completed[0]):
        raise ValueError("incomplete EGL import evidence")
    actual=bytes.fromhex(pixels[0])
    if actual!=expected:raise ValueError("actual imported DMA-BUF content differs")
    if not any("llvmpipe" in s.lower() for s in lines if s.startswith("SUPRA_EGL_DMABUF_RENDERER=")):
        raise ValueError("wrong renderer")
    if lines.count("SUPRA_DRM_GUEST_STATUS=PASS")!=1:raise ValueError("missing complete guest")
    report={"schema":1,"status":"PASS","dma_buf_egl_import_verified":True,"software_renderer_verified":True,
            "physical_gpu_verified":False,"producer_fd_and_gem_retired":True,"egl_image_sibling_verified":True,
            "gl_fence_wait_verified":True,"native_fence_export_verified":False,"zero_copy_verified":False,
            "compared_pixels":2048,"different_pixels":0,"rgba_sha256":hashlib.sha256(actual).hexdigest()}
(out/"egl-dmabuf-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
print(json.dumps(report,sort_keys=True))
if report["status"]!="PASS":sys.exit(1)
