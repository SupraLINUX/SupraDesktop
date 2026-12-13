"""Apply the real integrated optical shader during each live frame transition.

The original scene remains intact for the existing independent Wayland oracle.
The f64 reference is computed before the shader output is encoded/presented.
"""
import hashlib
import json
import math
import struct
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "egl-lab"))
from blur_evidence import srgb


def render(out, number, worker, reference):
    source = out / f"frame-{number}.rgba"
    original = source.read_bytes()
    if original != (out / f"cpu-reference-{number}.rgba").read_bytes():
        raise ValueError("ordinary scene oracle mismatch")
    stem = f"live-optical-{number}"
    subprocess.run([reference, "--egl-live-optical-reference", str(source), str(out), str(number)],
                   check=True, timeout=10)
    raw = out / (stem + ".f32")
    result = subprocess.run([worker, str(out / (stem + ".pipeline.bin")), str(raw)],
                            capture_output=True, check=True, timeout=10)
    log = result.stderr.decode()
    (out / (stem + ".log")).write_text(log)
    if ("llvmpipe" not in log.lower() or
        [s for s in log.splitlines() if s.startswith("MATERIAL_COMPLETE ")] != ["MATERIAL_COMPLETE 1"] or
        [s for s in log.splitlines() if s.startswith("PIPELINE_BLUR ")] !=
            [f"PIPELINE_BLUR 1 {1 if number == 8 else 13}"]):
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
    report = {"frame":number,"pixels":3072,"max_linear_error":error,
              "max_srgb_code_difference":code_error,"outside_pixels":len(outside),
              "source_sha256":hashlib.sha256(original).hexdigest(),
              "output_sha256":hashlib.sha256(data).hexdigest()}
    (out / (stem + ".json")).write_text(json.dumps(report,sort_keys=True)+"\n")
    return data
