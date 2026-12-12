"""Numerical comparison to original f64 SupraGlass reference, not macOS calibration."""
import hashlib,json,math,struct,subprocess,sys
from pathlib import Path

def srgb(v):
    v=max(0,min(1,v))
    return math.floor(255*(12.92*v if v<=0.0031308 else 1.055*v**(1/2.4)-0.055)+0.5)

def main(worker,out):
    args=[worker]
    cases=[]
    for kind in range(4):
        for sigma in (0,1,4,12):
            stem=f"case-{kind}-{sigma}"
            args += [str(out/(stem+".bin")),str(out/(stem+".f32"))]
            cases.append((kind,sigma,stem))
    proc=subprocess.run(args,capture_output=True,timeout=60,check=True)
    log=proc.stderr.decode();(out/"blur-api.log").write_text(log)
    expected_lines=[f"BLUR_COMPLETE {i} {6*sigma+1}" for i,(_,sigma,_) in enumerate(cases,1)]
    if [l for l in log.splitlines() if l.startswith("BLUR_COMPLETE ")]!=expected_lines or "llvmpipe" not in log.lower():
        raise ValueError("incomplete shader evidence")
    results=[]
    for kind,sigma,stem in cases:
        raw=(out/(stem+".f32")).read_bytes()
        actual=struct.unpack("<"+str(96*32*4)+"f",raw)
        expected=struct.unpack("<"+str(96*32*3)+"d",(out/(stem+".f64")).read_bytes())
        rgb=[v for i,v in enumerate(actual) if i%4!=3]
        if any(not math.isfinite(v) or not 0<=v<=1 for v in actual) or any(v!=1 for v in actual[3::4]):
            raise ValueError("invalid floating point output")
        errors=[abs(a-b) for a,b in zip(rgb,expected,strict=True)]
        encoded=max(abs(srgb(a)-srgb(b)) for a,b in zip(rgb,expected,strict=True))
        if max(errors)>3e-6 or encoded>1:raise ValueError(f"blur numerical deviation {stem}: {max(errors)} {encoded}")
        results.append({"pattern":kind,"sigma":sigma,"pixels":3072,"max_linear_error":max(errors),
                        "rmse":math.sqrt(sum(v*v for v in errors)/len(errors)),"max_srgb_code_difference":encoded,
                        "sha256":hashlib.sha256(raw).hexdigest()})
    report={"schema":1,"supra_glass_gaussian_shader_verified":True,"software_renderer_verified":True,
            "linear_fp32_two_pass_verified":True,"physical_gpu_verified":False,"calibrated_macos":False,
            "max_linear_error":max(c["max_linear_error"] for c in results),
            "max_srgb_code_difference":max(c["max_srgb_code_difference"] for c in results),"cases":results}
    (out/"blur-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))
if __name__=="__main__":main(sys.argv[1],Path(sys.argv[2]))
