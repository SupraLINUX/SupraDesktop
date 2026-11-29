"""Drive the original client as a separate real Wayland process.
Input pixels are generated here, independent of the Rust renderer.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys


def fixture(n):
    rgba=bytes(v for y in range(96) for x in range(160)
               for v in ((x*3+n*41)%256,(y*5+n*17)%256,(x+y*2+n*23)%256,255))
    rgb=bytes(v for i,v in enumerate(rgba) if i%4!=3)
    return rgba,b"P6\n160 96\n255\n"+rgb


def run(client,out):
    with (out/"client.trace").open("wb") as trace:
        with subprocess.Popen([str(client)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                              stderr=trace,env={**os.environ,"WAYLAND_DEBUG":"client"}) as p:
            try:
                for n in (1,2):
                    rgba,ppm=fixture(n)
                    (out/f"expected-{n}.ppm").write_bytes(ppm)
                    p.stdin.write(rgba);p.stdin.flush()
                    if p.stdout.readline()!=f"FRAME {n}\n".encode():
                        raise ValueError("Missing real client frame callback")
                    p.stdin.write(b"A");p.stdin.flush()
                if p.stdout.readline()!=b"RELEASE 2\n":
                    raise ValueError("Missing real client releases")
                p.stdin.close()
                if p.wait(timeout=5)!=0:
                    raise ValueError("Client failure")
            finally:
                if p.poll() is None: p.kill();p.wait()


def verify(out):
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"nested-output-lab"))
    from evidence import verify_trace
    remap = "SUPRA_SERVER_LIFECYCLE" in os.environ
    trace = (out/"client.trace").read_text(errors="replace")
    if remap:
        from lifecycle_evidence import verify_lifecycle
        verify_lifecycle(trace)
    else:
        verify_trace(trace)
    expected = ["SUPRA_SERVER_FRAME_1_COMPLETE","SUPRA_SERVER_FRAME_2_COMPLETE","SUPRA_SERVER_ROLE_RETIRED"]
    if remap:
        expected.insert(1,"SUPRA_SERVER_REMAP_REQUIRED")
    if (out/"server-renderer.log").read_text().splitlines()!=expected:
        raise ValueError("Incomplete Rust server boundary")
    hashes=[]
    for n in (1,2):
        actual=(out/f"received-{n}.ppm").read_bytes()
        if actual!=fixture(n)[1] or actual!=(out/f"expected-{n}.ppm").read_bytes():
            raise ValueError("Server pixel mismatch")
        hashes.append(hashlib.sha256(actual).hexdigest())
    if hashes[0]==hashes[1]: raise ValueError("Unchanged frames")
    report={"schema_version":1,"real_wayland_client_connected":True,"client_shm_import_verified":True,
        "xdg_initial_commit_ack_verified":True,"cpu_frame_callbacks_verified":2,
        "exact_rgb_pixels":30720,"frame_sha256":hashes,"production_server_verified":False,
        "multi_client_verified":False,"gpu_verified":False}
    if remap:
        report.update({"real_remap_verified": True, "same_buffer_reused_after_release_verified": True})
    (out/"server-ingress-report.json").write_text(json.dumps(report,sort_keys=True)+"\n")
    print(json.dumps(report,sort_keys=True))


if __name__=="__main__":
    if sys.argv[1]=="client": run(Path(sys.argv[2]),Path(sys.argv[3]))
    elif sys.argv[1]=="verify": verify(Path(sys.argv[2]))
    else: raise ValueError("Unknown command")
