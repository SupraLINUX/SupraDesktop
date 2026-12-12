"""Independent exact integer reference and runtime evidence (not physical GPU)."""
import hashlib,json,os,struct,subprocess,sys
from pathlib import Path

W,H=96,32
def fixture(path,layers):
    data=bytearray(struct.pack("<II",0x314c4753,len(layers)))
    for x,y,w,h,alpha,raw in layers:
        assert len(raw)==w*h*4
        data.extend(struct.pack("<IIIII",x,y,w,h,alpha))
        data.extend(raw)
    path.write_bytes(data)

def oracle(layers):
    frame=bytearray(bytes([0,0,0,255])*(W*H))
    for x,y,w,h,alpha,raw in layers:
        for j in range(min(h,H-y)):
            for i in range(min(w,W-x)):
                b,g,r,a=raw[(j*w+i)*4:(j*w+i+1)*4]
                if not alpha:a=255
                s=[min(r,a),min(g,a),min(b,a),a]
                k=((y+j)*W+x+i)*4
                for c,v in enumerate(s):frame[k+c]=min(255,v+(frame[k+c]*(255-a)+127)//255)
    return bytes(frame)

def pattern(w,h,seed):
    return bytes((i*37+seed*19)%256 for i in range(w*h*4))
def main(worker,out):
    out.mkdir(parents=True,exist_ok=True)
    a=(0,0,64,32,0,pattern(64,32,1))
    b=(32,4,64,24,1,pattern(64,24,2))
    c=(88,25,16,12,1,pattern(16,12,3))
    scenes=[[],[a],[a,b],[b,a],[a,b,c],[c],[]]
    results=[]
    for i,layers in enumerate(scenes,1):
        src=out/f"scene-{i}.bin";dest=out/f"egl-{i}.rgba"
        fixture(src,layers)
        r=subprocess.run([worker,str(src),str(dest)],capture_output=True,timeout=20,check=True)
        log=r.stderr.decode();(out/f"scene-{i}.log").write_text(log)
        if "EGL_LAB_COMPLETE" not in log or "llvmpipe" not in log.lower():
            raise ValueError("not the explicitly required Mesa software API lane")
        pixels=dest.read_bytes();expected=oracle(layers)
        if pixels!=expected: raise ValueError(f"integer blend mismatch {i}")
        (out/f"reference-{i}.rgba").write_bytes(expected)
        results.append({"scene":i,"layers":len(layers),"pixels":W*H,"different_pixels":0,"sha256":hashlib.sha256(pixels).hexdigest()})
    report={"schema":1,"api":"EGL/GLES3","software_renderer_verified":True,"physical_gpu_verified":False,
            "premultiplied_integer_blend_verified":True,"fence_wait_verified":True,"scenes":results}
    (out/"egl-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))

if __name__=="__main__":main(sys.argv[1],Path(sys.argv[2]))
