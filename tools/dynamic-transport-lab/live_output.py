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
    def __init__(self, client, out, env, frames=7, host_input=False, host_keyboard=False):
        self.client, self.out = client, out
        self.env = dict(env, WAYLAND_DISPLAY="supra-optical-output")
        if frames not in (7,8,9): raise ValueError("unsupported frame count")
        self.frames=frames
        self.env["SUPRA_HOST_FRAME_COUNT"] = str(frames)
        for key in list(self.env):
            if key.startswith("SUPRA_SERVER_") or key in ("SUPRA_LAB_CAPTURE_KEYMAP","SUPRA_LAB_KEYMAP"):
                self.env.pop(key)
        self.weston = self.host = self.trace = None
        self.host_input=host_input
        self.host_keyboard=host_keyboard
        self.key_records=None
        self.virtual_display=None
        self.held=False
        self.forwarded=[]
        self.anchor=None
        if host_input and frames not in (8,9): raise ValueError("host input requires eight frames")
        self.optical = os.environ.get("SUPRA_LAB_LIVE_OPTICAL_WORKER")
        self.optical_session = None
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
            backend=["--backend=headless-backend.so"]
            if self.host_input:
                from virtual_display import VirtualDisplay
                self.virtual_display=VirtualDisplay(self.out,self.env)
                self.env=self.virtual_display.start()
                backend=["--backend=x11-backend.so"]
            self.weston = subprocess.Popen(
                ["weston", *backend, "--use-pixman",
                 "--socket=supra-optical-output", "--width=800", "--height=600",
                 "--idle-time=0", "--config="+str(config), "--debug",
                 "--log=" + str(self.out/"weston.log")], env=self.env)
            socket = Path(self.env["XDG_RUNTIME_DIR"])/self.env["WAYLAND_DISPLAY"]
            deadline = time.monotonic()+10
            while not socket.is_socket():
                if self.weston.poll() is not None or time.monotonic()>=deadline:
                    raise RuntimeError("private Weston startup failed")
                time.sleep(.05)
            if self.host_input:
                # A real X11-backed seat starts with its cursor at the
                # center. Keep it outside the central readiness rectangle.
                self.virtual_display.move(799,599)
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
            if self.host_input:
                self.env["SUPRA_SERVER_POINTER"]="1"
                self.env["SUPRA_HOST_POINTER_BRIDGE"]="1"
            if self.host_keyboard:
                self.env["SUPRA_SERVER_KEYBOARD"]="1"
                self.env["SUPRA_LAB_CAPTURE_KEYMAP"]=str(self.out/"host.keymap")
            self.trace = (self.out/"outer.trace").open("w")
            self.host = subprocess.Popen([self.client], env=dict(self.env, WAYLAND_DEBUG="client"),
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                         stderr=self.trace, bufsize=0)
            if self.host_keyboard:
                deadline=time.monotonic()+10
                while "SUPRA_KEYMAP_OK " not in (self.out/"outer.trace").read_text():
                    if self.host.poll() is not None or time.monotonic()>=deadline:
                        raise RuntimeError("host keymap unavailable")
                    time.sleep(.02)
                if not (self.out/"host.keymap").is_file(): raise ValueError("missing keymap capture")
            if self.optical and os.environ.get("SUPRA_LAB_OPTICAL_PERSISTENT") == "1":
                from live_optical import OpticalSession
                self.optical_session = OpticalSession(self.optical, self.out)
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
        if self.optical:
            from live_optical import render
            data = render(self.out, number, self.optical, os.environ["SUPRA_LAB_LIVE_OPTICAL_REFERENCE"], self.optical_session)
        if self.held:
            self.send(b"A")
            self.held=False
        self.send(data)
        self.receive(f"FRAME {number}")
        # Host callback means ready for another frame; capture independently
        # while this actual outer surface remains mapped and unchanged.
        subprocess.run(["bash",str(ROOT/"capture.sh"),str(self.out),str(number)],
                       env=self.env,check=True,timeout=16)
        if self.host_input:
            self.held=True
            if number==2:
                from PIL import Image
                from readback import locate
                with Image.open(self.out/"host-frame-2.png") as host:
                    source=Image.frombytes("RGBA",(96,32),data)
                    self.anchor=locate(host,source)
        else:
            self.send(b"A")
        self.number=number

    def host_events(self,command,forward):
        # No commands synthesized for the inner server. Only callback data
        # observed by the actual outer Wayland client is forwarded.
        from host_input import expected_steps, callback_records
        if not self.host_input or not self.held or self.anchor is None:
            raise ValueError("outer surface not held")
        for action,wanted in expected_steps(command):
            if action[0]=="move":
                self.virtual_display.move(self.anchor[0]+action[1],self.anchor[1]+action[2])
            else:
                self.virtual_display.button(action[1])
            deadline=time.monotonic()+5
            while True:
                self.send(b"P")
                self.receive("PUMP")
                records=callback_records(self.out/"outer.trace")
                prefix=self.forwarded+[wanted]
                if records==prefix: break
                if records!=self.forwarded or time.monotonic()>=deadline:
                    raise ValueError(f"outer callback mismatch: expected {prefix}, got {records}")
                time.sleep(.02)
            event=records[-1]
            forward("host "+event)
            self.forwarded.append(event)

    def host_keys(self,command,forward):
        from keyboard_evidence import steps,callback_records,initial_records
        if not self.host_keyboard or not self.held:
            raise ValueError("host keyboard not available")
        if self.key_records is None:
            self.send(b"P")
            self.receive("PUMP")
            self.key_records=initial_records(self.out/"outer.trace")
        for (name,pressed),expected in steps(command):
            self.virtual_display.key(name,pressed)
            deadline=time.monotonic()+5
            while True:
                self.send(b"P")
                self.receive("PUMP")
                records=callback_records(self.out/"outer.trace")
                prefix=self.key_records+expected
                if records==prefix: break
                if records!=prefix[:len(records)] or len(records)<len(self.key_records) or time.monotonic()>=deadline:
                    raise ValueError(f"outer keyboard mismatch: wanted {prefix}, got {records}")
                time.sleep(.02)
            for event in records[len(self.key_records):]:
                forward("key "+event)
            self.key_records=records

    def finish(self):
        if self.number!=self.frames:
            raise ValueError("incomplete live sequence")
        if self.held:
            self.send(b"A")
            self.held=False
        self.receive(f"RELEASE {self.frames}")
        if self.host.wait(timeout=10)!=0:
            raise RuntimeError("outer client failed")
        self.trace.flush()
        if self.weston.poll() is not None:
            raise RuntimeError("outer compositor died")
        if self.optical_session is not None:
            self.optical_session.finish()
        self.finished=True

    def __exit__(self,typ,value,tb):
        if self.optical_session is not None:
            self.optical_session.close()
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
        if self.virtual_display is not None:
            self.virtual_display.close()


def verify_readback(out,frames=7,host_input=False):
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
    prefix="optical-frame" if os.environ.get("SUPRA_LAB_LIVE_OPTICAL_WORKER") else "frame"
    with Image.open(out/"host-frame-2.png") as host:
        anchor=Image.frombytes("RGBA",(96,32),(out/f"{prefix}-2.rgba").read_bytes())
        x,y=locate(host,anchor)
    results=[]
    for n in range(1,frames+1):
        with Image.open(out/f"host-frame-{n}.png") as host:
            if host.format!="PNG" or host.size!=(800,600):
                raise ValueError("invalid independent capture")
            actual=host.convert("RGB").crop((x,y,x+96,y+32)).tobytes()
        expected=Image.frombytes("RGBA",(96,32),(out/f"{prefix}-{n}.rgba").read_bytes()).convert("RGB").tobytes()
        if actual!=expected:
            raise ValueError(f"outer readback mismatch in frame {n}")
        results.append({"frame":n,"x":x,"y":y,"pixels":96*32,
                        "different_pixels":0,"rgb_sha256":hashlib.sha256(actual).hexdigest()})
    hashes=[item["rgb_sha256"] for item in results]
    if frames==9:
        if hashes[1]!=hashes[3] or len(set(hashes))!=8:
            raise ValueError("live focus reversal must restore exactly the prior overlap")
    elif len(set(hashes))!=frames:
        raise ValueError("fixture must contain distinct frames")
    result={"schema":1,"host":"weston-x11-pixman-private-xvfb" if host_input else "weston-headless-pixman","live_dynamic_wayland_server":True,
            "host_frame_callbacks":frames,"host_buffer_releases":frames,"independent_host_capture":True,
            "physical_presentation_verified":False,"gpu_verified":False,"frames":results}
    (out/"outer-readback-report.json").write_text(json.dumps(result,sort_keys=True)+"\n")
    print(json.dumps(result,sort_keys=True))
