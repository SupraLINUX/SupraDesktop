"""Independent f64 material comparison and coverage/identity checks."""
import hashlib,json,math,struct,subprocess,sys
from pathlib import Path
from blur_evidence import srgb
out=Path(sys.argv[2])
integrated=len(sys.argv)==4 and sys.argv[3]=="integrated"
if len(sys.argv) not in (3,4) or (len(sys.argv)==4 and not integrated):
    raise ValueError("usage: worker directory [integrated]")
suffix=".pipeline" if integrated else ""
args=[sys.argv[1]]
cases=[(kind,variant,f"material-{kind}-{variant}") for kind in range(2) for variant in range(4)]
for _,_,stem in cases:args.extend([str(out/(stem+suffix+".bin")),str(out/(stem+suffix+".f32"))])
proc=subprocess.run(args,capture_output=True,timeout=60,check=True)
log=proc.stderr.decode();(out/("material"+suffix+"-api.log")).write_text(log)
if [s for s in log.splitlines() if s.startswith("MATERIAL_COMPLETE ")]!=[f"MATERIAL_COMPLETE {n}" for n in range(1,9)] or "llvmpipe" not in log.lower():
    raise ValueError("missing real API completion")
if integrated:
    expected_blur=[f"PIPELINE_BLUR {i} {1 if variant==0 else 13}" for i,(_,variant,_) in enumerate(cases,1)]
    if [s for s in log.splitlines() if s.startswith("PIPELINE_BLUR ")]!=expected_blur:
        raise ValueError("missing integrated blur pass evidence")
results=[]
for kind,variant,stem in cases:
    raw=(out/(stem+suffix+".f32")).read_bytes()
    actual=struct.unpack("<12288f",raw)
    expected=struct.unpack("<9216d",(out/(stem+".f64")).read_bytes())
    src=struct.unpack("<36877f",(out/(stem+".bin")).read_bytes())
    origin=src[13:13+12288];geometry=src[13+24576:]
    if integrated:
        wire=(out/(stem+suffix+".bin")).read_bytes()
        count=struct.unpack_from("<I",wire)[0]
        if count!=(1 if variant==0 else 13):
            raise ValueError("unexpected integrated kernel")
        payload=wire[4+4*count:]
        full=(out/(stem+".bin")).read_bytes()
        if payload!=full[:52+49152]+full[52+98304:]:
            raise ValueError("integrated input differs or contains CPU-filtered backdrop")
    rgb=[v for i,v in enumerate(actual) if i%4!=3]
    if any(not math.isfinite(v) or not 0<=v<=1 for v in actual) or any(v!=1 for v in actual[3::4]):
        raise ValueError("invalid output")
    errors=[abs(a-b) for a,b in zip(rgb,expected,strict=True)]
    encoded=max(abs(srgb(a)-srgb(b)) for a,b in zip(rgb,expected,strict=True))
    if max(errors)>2e-5 or encoded>1:raise ValueError(f"material deviation {stem}: {max(errors)} {encoded}")
    outside=[i for i in range(3072) if geometry[i*4+3]==0]
    inside=[i for i in range(3072) if geometry[i*4+3]>0]
    if not outside or not inside:raise ValueError("missing coverage cases")
    if any(actual[i*4:i*4+4]!=origin[i*4:i*4+4] for i in outside):raise ValueError("outside material changed")
    changed=sum(actual[i*4:i*4+3]!=origin[i*4:i*4+3] for i in inside)
    if (variant==0 and max(errors)>2e-6) or (variant!=0 and changed==0):raise ValueError("identity/effect mismatch")
    results.append({"pattern":kind,"variant":variant,"pixels":3072,"outside_pixels":len(outside),"inside_changed":changed,"max_linear_error":max(errors),"max_srgb_code_difference":encoded,"sha256":hashlib.sha256(raw).hexdigest()})
report={"schema":1,"material_shader_verified":True,"per_channel_refraction_verified":True,
        "fresnel_tint_reflection_verified":True,"coverage_verified":True,
        "software_renderer_verified":True,"physical_gpu_verified":False,"calibrated_macos":False,
        "geometry_and_blur_cpu_supplied":not integrated,"geometry_cpu_supplied":True,
        "integrated_gpu_blur_verified":integrated,"cases":results,"max_linear_error":max(r["max_linear_error"] for r in results),
        "max_srgb_code_difference":max(r["max_srgb_code_difference"] for r in results)}
(out/("material"+suffix+"-report.json")).write_text(json.dumps(report,sort_keys=True)+"\n");print(json.dumps(report,sort_keys=True))
