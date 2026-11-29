"""Four real host readbacks, independently matched to client fixtures."""
import hashlib
import json
from pathlib import Path
import sys
from PIL import Image
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
from evidence import verify_trace
from readback import locate
from scene_evidence import expected


def verify(out):
    verify_trace((out/"output.trace").read_text(errors="replace"),4)
    report=json.loads((out/"multi-report.json").read_text())
    if not report["simultaneous_window_scene_verified"] or report["scene_exact_rgb_pixels"]!=61440:
        raise ValueError("Missing independent scene oracle")
    a,b=(1,-17,0),(2,37,19)
    layers=[[a,b],[b,a],[b],[(3,37,19)]]
    results=[]
    for n,(name,layout) in enumerate(zip(("stacked","reversed","retired","updated"),layers),1):
        data=expected(layout)
        if data!=(out/f"scene-{name}.ppm").read_bytes():
            raise ValueError("Scene mismatch")
        with Image.open(out/f"host-frame-{n}.png") as host, Image.open(out/f"scene-{name}.ppm") as source:
            if host.size!=(800,600) or source.size!=(160,96):
                raise ValueError("Wrong output size")
            x,y=locate(host,source)
            pixels=host.convert("RGB").crop((x,y,x+160,y+96)).tobytes()
            if pixels!=data.split(b"\n",3)[3]:
                raise ValueError("Host pixel mismatch")
            results.append({"name":name,"x":x,"y":y,"pixels":15360,"different_pixels":0,
                            "rgb_sha256":hashlib.sha256(pixels).hexdigest()})
    if len({(r["x"],r["y"]) for r in results})!=1 or len({r["rgb_sha256"] for r in results})!=4:
        raise ValueError("Unstable host placement or repeated scene")
    result={"schema_version":1,"actual_host_multi_window_presentation_verified":True,
            "host_callbacks":4,"host_buffer_releases":4,"exact_rgb_pixels":61440,"host_frames":results,
            "gpu_verified":False,"physical_presentation_verified":False,"production_server_verified":False}
    payload=json.dumps(result,sort_keys=True)+"\n"
    (out/"multi-host-report.json").write_text(payload)
    print(payload,end="")


if __name__=="__main__":
    verify(Path(sys.argv[1]))
