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
    def __init__(self, client, out, env, frames=7):
        self.client, self.out = client, out
        self.env = dict(env, WAYLAND_DISPLAY="supra-optical-output")
        if frames not in (7,8): raise ValueError("unsupported frame count")
        self.frames=frames
        self.env["SUPRA_HOST_FRAME_COUNT"] = str(frames)
        for key in list(self.env):
            if key.startswith("SUPRA_SERVER_"):
                self.env.pop(key)
        self.weston = self.host = self.trace = None
        self.number = 0
        self.finished = False

    def __enter__(self):
        try:
            # Socket availability and frame callbacks do not guarantee
            # completion of desktop-shell's startup animation.
            config = self.out/"weston-private.ini"
            config.write_text("[shell]\nstartup-animation=none\nanimation=none\n"
                              "close-animation=none\nfocus-animation=none\n"
                              "background-image=\nbackground-color=0xff224466\n"
                              "panel-position=none\nlocking=false\n")
            self.weston = subprocess.Popen(
                ["weston", "--backend=headless-backend.so", "--use-pixman",
                 "--socket=supra-optical-output", "--width=800", "--height=600",
                 "--idle-time=0", "--config="+str(config), "--debug",
                 "--log=" + str(self.out/"weston.log")], env=self.env)
            socket = Path(self.env["XDG_RUNTIME_DIR"])/self.env["WAYLAND_DISPLAY"]
            deadline = time.monotonic()+10
            while not socket.is_socket():
                if self.weston.poll() is not None or time.monotonic()>=deadline:
                    raise RuntimeError("private Weston startup failed")
                time.sleep(.05)
            # Observe a stable non-black desktop before starting the first
            # inner client. Preserve every readiness capture, never discard
            # a mismatching frame from the actual seven-frame experiment.
            from PIL import Image
            ready = self.out/"startup"
            ready.mkdir()
            deadline = time.monotonic()+15
            attempts = 0
            while True:
                if self.weston.poll() is not None or time.monotonic()>=deadline:
                    raise RuntimeError("private Weston desktop never became ready")
                attempts += 1
                attempt = ready/str(attempts)
                attempt.mkdir()
                subprocess.run(["bash",str(ROOT/"capture.sh"),str(attempt),"0"],
                               env=self.env,check=True,timeout=16)
                with Image.open(attempt/"host-frame-0.png") as im:
                    pixels = im.convert("RGB")
                    # Flat configured background must fill the central
                    # region, not merely show a non-black startup artifact.
                    region = pixels.crop((200,150,600,450))
                    expected = (34,68,102)
                    if (im.size==(800,600) and
                            region.getextrema()==tuple((v,v) for v in expected)):
                        break
                time.sleep(.1)
            (ready/"report.json").write_text(json.dumps(
                {"attempts":attempts,"background_rgb":[34,68,102],
                 "ready":True},sort_keys=True)+"\n")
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
        if number != self.number+1 or not 1 <= number <= self.frames:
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
        if self.number!=self.frames:
            raise ValueError("incomplete live sequence")
        self.receive(f"RELEASE {self.frames}")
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


def verify_readback(out,frames=7):
    from PIL import Image
    from evidence import verify_trace
    from readback import locate
    verify_trace((out/"outer.trace").read_text(),expected_frames=frames,width=96,height=32)
    readiness=json.loads((out/"startup/report.json").read_text())
    if readiness.get("ready") is not True or readiness.get("background_rgb")!=[34,68,102]:
        raise ValueError("missing host startup readiness")
    with Image.open(out/"startup"/str(readiness["attempts"])/"host-frame-0.png") as initial:
        if initial.size!=(800,600) or initial.convert("RGB").crop((200,150,600,450)).getextrema()!=((34,34),(68,68),(102,102)):
            raise ValueError("invalid startup reference")
    # The two-overlapping-window frame gives a nonuniform anchor; locate
    # it independently, then require identical geometry for the entire
    # live sequence, including the otherwise ambiguous final black frame.
    with Image.open(out/"host-frame-2.png") as host:
        anchor=Image.frombytes("RGBA",(96,32),(out/"frame-2.rgba").read_bytes())
        x,y=locate(host,anchor)
    results=[]
    for n in range(1,frames+1):
        with Image.open(out/f"host-frame-{n}.png") as host:
            if host.format!="PNG" or host.size!=(800,600):
                raise ValueError("invalid independent capture")
            actual=host.convert("RGB").crop((x,y,x+96,y+32)).tobytes()
        expected=Image.frombytes("RGBA",(96,32),(out/f"frame-{n}.rgba").read_bytes()).convert("RGB").tobytes()
        if actual!=expected:
            raise ValueError(f"outer readback mismatch in frame {n}")
        results.append({"frame":n,"x":x,"y":y,"pixels":96*32,
                        "different_pixels":0,"rgb_sha256":hashlib.sha256(actual).hexdigest()})
    if len({item["rgb_sha256"] for item in results})!=frames:
        raise ValueError("fixture must contain distinct frames")
    result={"schema":1,"host":"weston-headless-pixman","live_dynamic_wayland_server":True,
            "host_frame_callbacks":frames,"host_buffer_releases":frames,"independent_host_capture":True,
            "physical_presentation_verified":False,"gpu_verified":False,"frames":results}
    (out/"outer-readback-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))
