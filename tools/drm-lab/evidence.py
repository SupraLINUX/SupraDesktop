"""Distinguish observed virtual DRM operations from hardware or Wayland GPU claims."""
import json
from pathlib import Path
import sys


def verify(out):
    lines=(out/"console.log").read_text(errors="replace").splitlines()
    def unique(key):
        values=[s.split("=",1)[1] for s in lines if s.startswith(key+"=")]
        if len(values)!=1:raise ValueError("Missing/duplicate marker "+key)
        return values[0]
    guest=unique("SUPRA_DRM_GUEST_STATUS")
    result={"schema":1,"guest_status":guest,"gpu_execution_verified":False,
            "physical_gpu_verified":False,"wayland_dmabuf_verified":False,
            "gpu_fence_verified":False}
    if guest in ("BLOCKED","INFRA_INVALID"):
        result.update(prime="NOT_RUN",timeline="NOT_RUN")
    else:
        result.update(driver=unique("SUPRA_DRM_DRIVER"),prime=unique("SUPRA_DRM_PRIME"),timeline=unique("SUPRA_DRM_TIMELINE"))
        caps=list(map(int,unique("SUPRA_DRM_CAPS").split(":")))
        if len(caps)!=4 or result["driver"]!="virtio_gpu":
            raise ValueError("Unexpected DRM identity")
        result["caps"]={"dumb":caps[0],"prime":caps[1],"syncobj":caps[2],"timeline":caps[3]}
        if result["prime"]=="PASS":
            n=int(unique("SUPRA_DRM_PRIME_BYTES"))
            if n<8192 or n>8*1024*1024:raise ValueError("Invalid tested allocation")
            result["prime_bytes_verified"]=n
        if result["timeline"]=="PASS":
            if unique("SUPRA_DRM_TIMELINE_UNSIGNALED_TIMEOUT")!="1" or unique("SUPRA_DRM_TIMELINE_FINAL_POINT")!="2":
                raise ValueError("Wrong timeline evidence")
            result["cpu_signalled_timeline_verified"]=True
    (out/"report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))
    if guest!="PASS" or result["prime"]!="PASS" or result["timeline"]!="PASS":
        raise SystemExit("DRM gate not fully verified")


if __name__=="__main__":verify(Path(sys.argv[1]))
