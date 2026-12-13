"""Extract only Gaussian weights, material parameters and CPU geometry.
No original scene or CPU-filtered backdrop is supplied to the fused worker.
"""
from pathlib import Path
import struct
import sys

source, out = map(Path, sys.argv[1:])
for n in range(1,9):
    variant = 0 if n == 8 else 2
    data = (source / f"material-0-{variant}.pipeline.bin").read_bytes()
    count = struct.unpack_from("<I",data)[0]
    header = 4+4*count+13*4
    plane = 96*32*4*4
    if count != (1 if n == 8 else 13) or len(data) != header+2*plane:
        raise ValueError("fixture extent")
    (out / f"profile-{n}.bin").write_bytes(data[:header]+data[header+plane:])
