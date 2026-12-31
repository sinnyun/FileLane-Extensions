"""Run from repository root after building model-preview; does NOT touch user models."""
import json
import math
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path("scripts").resolve()))
from package_testkit import unpack


def sphere(path):
    # 99,320 triangles, non-degenerate poles and wrapped longitude.
    nl, nq = 192, 260
    with path.open("w", encoding="utf8") as f:
        for i in range(1, nl):
            p = i * math.pi / nl
            for j in range(nq):
                q = j * 2 * math.pi / nq
                f.write(f"v {math.sin(p)*math.cos(q):.8f} {math.cos(p):.8f} {math.sin(p)*math.sin(q):.8f}\n")
        f.write("v 0 1 0\nv 0 -1 0\n")
        top = (nl - 1) * nq + 1
        bot = top + 1
        for i in range(nq):
            j = (i + 1) % nq
            f.write(f"f {top} {i+1} {j+1}\nf {bot} {(nl-2)*nq+j+1} {(nl-2)*nq+i+1}\n")
        for i in range(nl - 2):
            for j in range(nq):
                a = i*nq+j+1
                b = i*nq+(j+1)%nq+1
                c,d = a+nq,b+nq
                f.write(f"f {a} {c} {b}\nf {b} {c} {d}\n")
    return 2 * nq * (nl - 1)


def main():
    with tempfile.TemporaryDirectory(prefix="filelane-3d-benchmark-") as directory:
        root = Path(directory)
        worker = unpack("model-preview", root / "worker")
        source = root / "dense-sphere.obj"
        count = sphere(source)
        rows = []
        for mode, w, h in [("thumbnail",256,256),("preview",640,480),("model-v3",0,0),("model-v4",0,0)]:
            samples = []
            for rep in range(3):
                ext = "flmesh" if mode.startswith("model-") else "png"
                dest = root / f"{mode}{rep}.{ext}"
                req = {"protocolVersion":(3 if mode=="model-v3" else 4) if mode.startswith("model-") else 1,
                       "operation":"model" if mode.startswith("model-") else mode, "path":str(source), "outputPath":str(dest)}
                if not mode.startswith("model-"):
                    req.update(maxWidth=w, maxHeight=h)
                t = time.perf_counter()
                r = subprocess.run([worker], input=json.dumps(req)+"\n", capture_output=True,
                                   text=True, timeout=15, check=True)
                samples.append(round((time.perf_counter()-t)*1000,1))
                assert json.loads(r.stdout)["ok"], r.stdout
                if mode.startswith("model-"):
                    with dest.open("rb") as f:
                        tag, n = struct.unpack("<8sI",f.read(12))
                        assert tag==(b"FLMESH01" if mode=="model-v3" else b"FLMESH02") and n==count
                else:
                    assert dest.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"
            rows.append({"mode":mode,"medianMs":statistics.median(samples),
                         "samplesMs":samples,"outputBytes":dest.stat().st_size})
        print(json.dumps({"sourceBytes":source.stat().st_size, "triangleCount":count,
                          "runs":rows},indent=2))


if __name__=="__main__":
    main()
