"""Apply the real integrated optical shader during each live frame transition.

The original scene remains intact for the existing independent Wayland oracle.
The f64 reference is computed before the shader output is encoded/presented.
"""
import hashlib
import json
import math
import os
import select
import struct
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "egl-lab"))
from blur_evidence import srgb


class OpticalSession:
    """Private eight-frame worker; bounded replies and explicit retirement."""
    def __init__(self, worker, out):
        self.out = out
        self.log = (out / "optical-session.log").open("wb")
        self.child = None
        self.next = 1
        try:
            self.child = subprocess.Popen([worker, "--session", str(out)],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, bufsize=0)
            self.expect(b"READY\n")
        except BaseException:
            self.close()
            raise

    def expect(self, expected):
        if not select.select([self.child.stdout], [], [], 10)[0]:
            raise TimeoutError("optical worker reply timeout")
        if self.child.stdout.readline(64) != expected:
            raise RuntimeError("unexpected optical worker reply")

    def command(self, text, reply):
        self.child.stdin.write(text)
        self.child.stdin.flush()
        self.expect(reply)

    def frame(self, number):
        if number != self.next or not 1 <= number <= 8:
            raise ValueError("optical sequence")
        self.command(f"FRAME {number}\n".encode(), f"DONE {number}\n".encode())
        self.next += 1
        return (self.out / "optical-session.log").read_text()

    def finish(self):
        if self.next != 9:
            raise ValueError("incomplete optical session")
        self.command(b"STOP\n", b"CLEAN\n")
        if self.child.wait(timeout=10) != 0:
            raise RuntimeError("optical worker exit failed")
        if (self.out / "optical-session.log").read_text().splitlines()[-1] != "MATERIAL_SESSION_CLEAN 8":
            raise ValueError("missing optical cleanup")

    def close(self):
        if self.child is not None:
            if self.child.poll() is None:
                self.child.kill()
                self.child.wait(timeout=5)
            self.child.stdin.close()
            self.child.stdout.close()
        self.log.close()


def render(out, number, worker, reference, session=None):
    source = out / f"frame-{number}.rgba"
    original = source.read_bytes()
    if original != (out / f"cpu-reference-{number}.rgba").read_bytes():
        raise ValueError("ordinary scene oracle mismatch")
    stem = f"live-optical-{number}"
    subprocess.run([reference, "--egl-live-optical-reference", str(source), str(out), str(number)],
                   check=True, timeout=10)
    raw = out / (stem + ".f32")
    fused=worker=="fused"
    if fused:
        # Worker has already completed both stages on the same texture/context.
        log=(out/"egl-session.log").read_text()
        sequence=list(range(1,number+1))
        taps=[1 if n==8 else 13 for n in sequence]
        if [s for s in log.splitlines() if s.startswith("FUSED_OPTICAL_COMPLETE ")]!=[f"FUSED_OPTICAL_COMPLETE {n} {t}" for n,t in zip(sequence,taps,strict=True)]:
            raise ValueError("incomplete same-context pipeline")
        reference_input=(out/(stem+".pipeline.bin")).read_bytes()
        count=struct.unpack_from("<I",reference_input)[0]
        header=4+4*count+13*4
        profile=(Path(os.environ["SUPRA_LAB_FUSED_PROFILE_DIR"])/f"profile-{number}.bin").read_bytes()
        if profile!=reference_input[:header]+reference_input[header+49152:]:
            raise ValueError("profile differs from live independent reference")
    elif session is None:
        result = subprocess.run([worker, str(out / (stem + ".pipeline.bin")), str(raw)],
                                capture_output=True, check=True, timeout=10)
        log = result.stderr.decode()
        sequence = [1]
        taps = [1 if number == 8 else 13]
    else:
        log = session.frame(number)
        sequence = list(range(1, number+1))
        taps = [1 if n == 8 else 13 for n in sequence]
    (out / (stem + ".log")).write_text(log)
    if not fused and ("llvmpipe" not in log.lower() or
        [s for s in log.splitlines() if s.startswith("MATERIAL_COMPLETE ")] != [f"MATERIAL_COMPLETE {n}" for n in sequence] or
        [s for s in log.splitlines() if s.startswith("PIPELINE_BLUR ")] !=
            [f"PIPELINE_BLUR {n} {t}" for n,t in zip(sequence,taps,strict=True)]):
        raise ValueError("incomplete shader execution")
    actual = struct.unpack("<12288f", raw.read_bytes())
    expected = struct.unpack("<9216d", (out / (stem + ".f64")).read_bytes())
    fixture = struct.unpack("<36877f", (out / (stem + ".bin")).read_bytes())
    rgb = [v for i, v in enumerate(actual) if i % 4 != 3]
    if any(not math.isfinite(v) or not 0 <= v <= 1 for v in actual) or any(a != 1 for a in actual[3::4]):
        raise ValueError("nonfinite or nonopaque material")
    error = max(abs(a-b) for a,b in zip(rgb,expected,strict=True))
    code_error = max(abs(srgb(a)-srgb(b)) for a,b in zip(rgb,expected,strict=True))
    if error > 2e-5 or code_error > 1:
        raise ValueError(f"live optical deviation {error} {code_error}")
    geometry = fixture[13+24576:]
    data = bytes(255 if i % 4 == 3 else srgb(v) for i,v in enumerate(actual))
    outside = [i for i in range(3072) if geometry[i*4+3] == 0]
    if not outside or any(data[4*i:4*i+4] != original[4*i:4*i+4] for i in outside):
        raise ValueError("outside coverage changed")
    if (data == original) != (number == 8):
        raise ValueError("missing optical effect or orphan pane")
    (out / f"optical-frame-{number}.rgba").write_bytes(data)
    report = {"frame":number,"pixels":3072,"same_context":fused,"max_linear_error":error,
              "max_srgb_code_difference":code_error,"outside_pixels":len(outside),
              "source_sha256":hashlib.sha256(original).hexdigest(),
              "output_sha256":hashlib.sha256(data).hexdigest()}
    (out / (stem + ".json")).write_text(json.dumps(report,sort_keys=True)+"\n")
    return data
