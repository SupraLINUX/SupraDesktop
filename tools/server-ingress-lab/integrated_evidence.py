"""Validate the entire integrated path after the independent raw ingress gate."""
import json
from pathlib import Path
import sys
from PIL import Image

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
from evidence import verify_trace
from readback import compare


def verify(out):
    verify_trace((out/"output.trace").read_text(errors="replace"))
    ingress=json.loads((out/"server-ingress-report.json").read_text())
    if not ingress["client_shm_import_verified"] or ingress["cpu_frame_callbacks_verified"]!=2:
        raise ValueError("Missing independent ingress evidence")
    frames=[]
    changed=[]
    for n in (1,2):
        with Image.open(out/f"received-{n}.ppm") as raw, Image.open(out/f"nested-frame-{n}.ppm") as optical, Image.open(out/f"host-frame-{n}.png") as host:
            if raw.size!=(160,96) or optical.size!=(160,96):
                raise ValueError("Unexpected fixture dimensions")
            before=raw.convert("RGB")
            after=optical.convert("RGB")
            count=0
            for y in range(96):
                for x in range(160):
                    if before.getpixel((x,y))!=after.getpixel((x,y)):
                        if not (25<=x<109 and 18<=y<72):
                            raise ValueError("Optics changed pixels outside pane")
                        count+=1
            if not count:
                raise ValueError("No optical effect")
            changed.append(count)
            frames.append((host.copy(),optical.copy()))
    report={"schema_version":1,"real_client_optical_host_readback_verified":True,
            "raw_ingress_rgb_sha256":ingress["frame_sha256"],"changed_inside_pane":changed,
            "full_cpu_oracle_match_verified":True,"host_frames":compare(*frames),
            "physical_presentation_verified":False,"gpu_verified":False,
            "production_server_verified":False,"multi_client_verified":False}
    data=json.dumps(report,sort_keys=True)+"\n"
    (out/"integrated-report.json").write_text(data)
    print(data,end="")


if __name__=="__main__":
    verify(Path(sys.argv[1]))
