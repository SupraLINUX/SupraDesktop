"""Bounded live output transport and independent Weston pixel oracle.

Only private synthetic CI displays. The parent advances the inner fixture
one transition at a time; no post-hoc replay of files after the server exits.
Reuses the existing C host client and typed trace/capture verifiers.
"""
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1] / "nested-output-lab"
sys.path.insert(0, str(ROOT))


class LiveOutput:
    def __init__(self, client, out, env):
        self.client, self.out = client, out
        self.env = dict(env, WAYLAND_DISPLAY="supra-optical-output")
        self.env["SUPRA_HOST_FRAME_COUNT"] = "7"
        for key in list(self.env):
            if key.startswith("SUPRA_SERVER_"):
                self.env.pop(key)
        self.weston = self.host = self.trace = None
        self.number = 0
        self.finished = False

    def __enter__(self):
        try:
            self.weston = subprocess.Popen(
                ["weston", "--backend=headless-backend.so", "--use-pixman",
                 "--socket=supra-optical-output", "--width=800", "--height=600",
                 "--idle-time=0", "--no-config", "--debug",
                 "--log=" + str(self.out/"weston.log")], env=self.env)
            socket = Path(self.env["XDG_RUNTIME_DIR"])/self.env["WAYLAND_DISPLAY"]
            deadline = time.monotonic()+10
            while not socket.is_socket():
                if self.weston.poll() is not None or time.monotonic()>=deadline:
                    raise RuntimeError("private Weston startup failed")
                time.sleep(.05)
            self.trace = (self.out/"outer.trace").open("w")
            self.host = subprocess.Popen([self.client], env=dict(self.env, WAYLAND_DEBUG="client"),
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                         stderr=self.trace, bufsize=0)
            return self
        except BaseException:
            self.__exit__(None,None,None)
            raise

    def receive(self, expected):
        if not select.select([self.host.stdout],[],[],10)[0]:
            raise TimeoutError("outer frame callback timeout")
        got = self.host.stdout.readline().decode().strip()
        if got != expected:
            raise RuntimeError(f"unexpected host response: {got!r}, expected {expected!r}")

    def send(self, data):
        # unbuffered pipes may write partially; consume exact bytes.
        view = memoryview(data)
        while view:
            count = self.host.stdin.write(view)
            if not count:
                raise RuntimeError("outer pipe closed")
            view = view[count:]

    def submit(self, number):
        if number != self.number+1 or not 1 <= number <= 7:
            raise ValueError("out-of-order frame")
        data = (self.out/f"frame-{number}.rgba").read_bytes()
        if len(data)!=96*32*4 or any(a!=255 for a in data[3::4]):
            raise ValueError("invalid opaque composed frame")
        self.send(data)
        self.receive(f"FRAME {number}")
        # Host callback means ready for another frame; capture independently
        # while this actual outer surface remains mapped and unchanged.
        subprocess.run(["bash",str(ROOT/"capture.sh"),str(self.out),str(number)],
                       env=self.env,check=True,timeout=16)
        self.send(b"A")
        self.number=number

    def finish(self):
        if self.number!=7:
            raise ValueError("incomplete live sequence")
        self.receive("RELEASE 7")
        if self.host.wait(timeout=10)!=0:
            raise RuntimeError("outer client failed")
        self.trace.flush()
        if self.weston.poll() is not None:
            raise RuntimeError("outer compositor died")
        self.finished=True

    def __exit__(self,typ,value,tb):
        for p in (self.host,self.weston):
            if p is not None:
                if p.poll() is None:
                    p.terminate()
                    try:
                        p.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        p.kill()
                        p.wait(timeout=3)
                if p.stdin is not None:
                    p.stdin.close()
                if p.stdout is not None:
                    p.stdout.close()
        if self.trace is not None:
            self.trace.close()


def verify_readback(out):
    from PIL import Image
    from evidence import verify_trace
    from readback import locate
    verify_trace((out/"outer.trace").read_text(),expected_frames=7,width=96,height=32)
    # The two-overlapping-window frame gives a nonuniform anchor; locate
    # it independently, then require identical geometry for the entire
    # live sequence, including the otherwise ambiguous final black frame.
    with Image.open(out/"host-frame-2.png") as host:
        anchor=Image.frombytes("RGBA",(96,32),(out/"frame-2.rgba").read_bytes())
        x,y=locate(host,anchor)
    results=[]
    for n in range(1,8):
        with Image.open(out/f"host-frame-{n}.png") as host:
            if host.format!="PNG" or host.size!=(800,600):
                raise ValueError("invalid independent capture")
            actual=host.convert("RGB").crop((x,y,x+96,y+32)).tobytes()
        expected=Image.frombytes("RGBA",(96,32),(out/f"frame-{n}.rgba").read_bytes()).convert("RGB").tobytes()
        if actual!=expected:
            raise ValueError(f"outer readback mismatch in frame {n}")
        results.append({"frame":n,"x":x,"y":y,"pixels":96*32,
                        "different_pixels":0,"rgb_sha256":hashlib.sha256(actual).hexdigest()})
    if len({item["rgb_sha256"] for item in results})!=7:
        raise ValueError("fixture must contain seven distinct frames")
    result={"schema":1,"host":"weston-headless-pixman","live_dynamic_wayland_server":True,
            "host_frame_callbacks":7,"host_buffer_releases":7,"independent_host_capture":True,
            "physical_presentation_verified":False,"gpu_verified":False,"frames":results}
    (out/"outer-readback-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))
