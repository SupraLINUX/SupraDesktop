"""Independent pixel oracle for clipped, opaque real-client windows.
No imports from the Rust renderer or its damage/placement implementation."""
import hashlib
from harness import fixture

W,H=160,96

def expected(layers):
    output=bytearray(W*H*3)
    for n,ox,oy in layers:
        src=fixture(n)[1].split(b"\n",3)[3]
        for y in range(H):
            for x in range(W):
                u,v=x-ox,y-oy
                if 0<=u<W and 0<=v<H:
                    i=(y*W+x)*3
                    j=(v*W+u)*3
                    output[i:i+3]=src[j:j+3]
    return b"P6\n160 96\n255\n"+output

def verify(out):
    a=(1,-17,0)
    b=(2,37,19)
    scenes={"stacked":[a,b],"reversed":[b,a],"retired":[b],"updated":[(3,37,19)]}
    hashes={}
    for name,layers in scenes.items():
        actual=(out/f"scene-{name}.ppm").read_bytes()
        if actual!=expected(layers):
            raise ValueError("Scene mismatch: "+name)
        hashes[name]=hashlib.sha256(actual).hexdigest()
    if len(set(hashes.values()))!=4:
        raise ValueError("Scene changes did not produce distinct output")
    return {"simultaneous_window_scene_verified":True,"stacking_reversal_verified":True,
            "removed_window_pixels_cleared_verified":True,"survivor_clipped_scene_updated_verified":True,
            "scene_exact_rgb_pixels":4*W*H,"scene_sha256":hashes,
            "actual_host_multi_window_presentation_verified":False}
