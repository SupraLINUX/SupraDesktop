"""Persistent context API/resource lifetime oracle, private software runner."""
import hashlib,json,subprocess,sys
from pathlib import Path
from verify import fixture,oracle,pattern

def main(worker,out):
    out.mkdir(parents=True,exist_ok=True)
    scenes=[]
    for n in range(32):
        # Alternate clear, import, overlap, reorder, replace and retirement.
        # Vary content on each cycle to detect a stale texture/name reuse.
        a=(0,0,64,32,0,pattern(64,32,n))
        b=(32,3,48,24,1,pattern(48,24,n+17))
        c=(87,24,16,16,1,pattern(16,16,n+31))
        scenes.append([[],[a],[a,b],[b,a],[a,b,c],[c],[b],[]][n%8])
    args=[worker]
    for n,layers in enumerate(scenes,1):
        source=out/f"scene-{n}.bin";target=out/f"frame-{n}.rgba"
        fixture(source,layers)
        args.extend([str(source),str(target)])
    p=subprocess.run(args,capture_output=True,check=True,timeout=60)
    log=p.stderr.decode()
    (out/"lifecycle.log").write_text(log)
    lines=log.splitlines()
    if len([x for x in lines if x.startswith("EGL_LAB_RENDERER ")])!=1 or "llvmpipe" not in log.lower():
        raise ValueError("expected one software context")
    counts=[f"EGL_LAB_COMPLETE {len(layers)} 12288" for layers in scenes]
    if [x for x in lines if x.startswith("EGL_LAB_COMPLETE ")]!=counts: raise ValueError("missing frame fence/readback evidence")
    total=sum(map(len,scenes))
    if lines[-1]!=f"EGL_LAB_CONTEXT_CLEAN 32 {total} 32": raise ValueError("missing final GL resource retirement")
    extensions=[x.split()[1:] for x in lines if x.startswith("EGL_LAB_EXTENSIONS ")]
    if len(extensions)!=1: raise ValueError("missing capability inventory")
    results=[]
    for n,layers in enumerate(scenes,1):
        actual=(out/f"frame-{n}.rgba").read_bytes()
        expected=oracle(layers)
        if actual!=expected: raise ValueError(f"stale resource or wrong composition at frame {n}")
        results.append(hashlib.sha256(actual).hexdigest())
    report={"schema":1,"persistent_context_verified":True,"software_renderer_verified":True,
            "physical_gpu_verified":False,"frames":32,"source_texture_retirements":total,
            "completed_fences":32,"persistent_target_objects_retired":True,
            "compared_pixels":32*96*32,"different_pixels":0,"frame_sha256":results,
            "advertised_dma_buf_import":"EGL_EXT_image_dma_buf_import" in extensions[0],
            "advertised_native_fence_sync":"EGL_ANDROID_native_fence_sync" in extensions[0],
            "dma_buf_import_verified":False,"native_fence_export_verified":False}
    (out/"lifecycle-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))

if __name__=="__main__":main(sys.argv[1],Path(sys.argv[2]))
