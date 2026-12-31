#!/usr/bin/env python3
"""Benchmark FileLane 3D thumbnail tiers with isolated synthetic files.

Run from any folder. Default latest local version is read from a SHA-verified
extension ZIP in dist; --worker can point directly to a separately built EXE.
Never touches existing projects/models. Each sample launches a new process.
No third-party Python modules.
"""
import argparse
import json
import math
import os
from pathlib import Path
import random
import statistics
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from concurrent.futures import ThreadPoolExecutor

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from package_testkit import unpack, png


def sphere(path, nl, nq):
    # Non-degenerate poles and wrapped longitude.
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
                a, b = i*nq+j+1, i*nq+(j+1)%nq+1
                c, d = a+nq, b+nq
                f.write(f"f {a} {c} {b}\nf {b} {c} {d}\n")


def checker_png(dimension):
    def chunk(name, data):
        return (struct.pack(">I", len(data)) + name + data
                + struct.pack(">I", zlib.crc32(name + data)))
    colors = (bytes([65, 167, 170, 255]), bytes([28, 102, 116, 255]))
    rows = b"".join(b"\0" + b"".join(colors[(x*8//dimension + y*8//dimension) % 2]
                                      for x in range(dimension))
                     for y in range(dimension))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", dimension, dimension, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def make_case(path, dimension):
    blob, views, accessors, primitives = bytearray(), [], [], []

    def view(data):
        blob.extend(b"\0" * ((-len(blob)) % 4))
        v = len(views)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
        blob.extend(data)
        return v

    def accessor(rows, kind):
        v = view(b"".join(struct.pack("<" + "f"*len(row), *row) for row in rows))
        item = {"bufferView": v, "componentType": 5126, "count": len(rows), "type": kind}
        if kind == "VEC3":
            item.update(min=list(map(min, zip(*rows))), max=list(map(max, zip(*rows))))
        idx = len(accessors)
        accessors.append(item)
        return idx

    def box(mid, extent, material):
        positions, normals, uvs = [], [], []
        for axis, a, b, sign in [(0, 1, 2, -1), (0, 1, 2, 1), (1, 2, 0, -1),
                                 (1, 2, 0, 1), (2, 0, 1, -1), (2, 0, 1, 1)]:
            corners = []
            for i, j in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
                pos = list(mid)
                pos[axis] += extent[axis] * sign
                pos[a] += i * extent[a]
                pos[b] += j * extent[b]
                corners.append(pos)
            for k in ((0, 1, 2, 0, 2, 3) if sign > 0 else (0, 2, 1, 0, 3, 2)):
                n = [0.0]*3
                n[axis] = sign
                positions.append(corners[k]); normals.append(n)
                uvs.append([(0, 1, 1, 0)[k], (1, 1, 0, 0)[k]])
        primitives.append({"attributes": {"POSITION": accessor(positions, "VEC3"),
                                           "NORMAL": accessor(normals, "VEC3"),
                                           "TEXCOORD_0": accessor(uvs, "VEC2")},
                           "material": material})

    # Equipment case with woven surface, brass buckles and metal handle.
    box((0, 0, 0), (1.25, .8, .32), 0)
    box((0, .50, .33), (1.25, .055, .02), 1)
    for x in [-.79, .79]:
        box((x, .44, .355), (.09, .16, .025), 2)
        box((x, .08, .33), (.08, .71, .012), 1)
    for x in [-.35, .35]:
        box((x, .94, 0), (.065, .18, .075), 3)
    box((0, 1.09, 0), (.40, .07, .075), 3)
    image_view = view(checker_png(dimension))
    def mat(rgb, metal, rough, texture=False):
        body = {"baseColorFactor": rgb+[1], "metallicFactor": metal, "roughnessFactor": rough}
        if texture:
            body["baseColorTexture"] = {"index": 0}
        return {"pbrMetallicRoughness": body}
    obj = {"asset": {"version": "2.0"}, "scene": 0,
           "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}], "meshes": [{"primitives": primitives}],
           "materials": [mat([1, 1, 1], .05, .8, True), mat([.033, .068, .078], .05, .7),
                         mat([.83, .48, .10], .8, .23), mat([.22, .24, .25], .8, .28)],
           "samplers": [{"magFilter": 9728, "minFilter": 9728}],
           "textures": [{"source": 0, "sampler": 0}],
           "images": [{"bufferView": image_view, "mimeType": "image/png"}],
           "bufferViews": views, "accessors": accessors, "buffers": [{"byteLength": len(blob)}]}
    body = json.dumps(obj, separators=(",", ":")).encode()
    body += b" " * ((-len(body)) % 4); blob.extend(b"\0" * ((-len(blob)) % 4))
    path.write_bytes(b"glTF" + struct.pack("<II", 2, 28+len(body)+len(blob))
                     + struct.pack("<I4s", len(body), b"JSON") + body
                     + struct.pack("<I4s", len(blob), b"BIN\0") + blob)


def layered_triangles(path, count, alpha):
    # Few source triangles, near complete projected overlap. Count alone
    # cannot determine whether WARP will be cheaper than hardware.
    vertices = []
    for i in range(count):
        z = -.2 + .4*i/count
        scale = 1 - .2*i/count
        vertices.extend([(-scale, -scale, z), (scale, -scale, z), (0, scale, z)])
    blob = b"".join(struct.pack("<fff", *p) for p in vertices)
    obj = {"asset": {"version": "2.0"}, "scene": 0,
           "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
           "buffers": [{"byteLength": len(blob)}],
           "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": len(blob)}],
           "accessors": [{"bufferView": 0, "componentType": 5126, "count": len(vertices),
                          "type": "VEC3", "min": [-1, -1, -.2], "max": [1, 1, .2]}],
           "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
           "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [.3, .5, .7, alpha],
                                                    "metallicFactor": 0.0,
                                                    "roughnessFactor": .8},
                          "alphaMode": "BLEND" if alpha < 1 else "OPAQUE"}]}
    body = json.dumps(obj, separators=(",", ":")).encode()
    body += b" " * ((-len(body)) % 4)
    path.write_bytes(b"glTF" + struct.pack("<II", 2, 28+len(body)+len(blob))
                     + struct.pack("<I4s", len(body), b"JSON") + body
                     + struct.pack("<I4s", len(blob), b"BIN\0") + blob)


def invoke(worker, source, output, operation, size, backend):
    env = {k: v for k, v in os.environ.items() if not k.startswith("FILELANE_MODEL_PREVIEW_FORCE_")}
    env.update(FILELANE_MODEL_PREVIEW_DIAGNOSTICS="1",
               FILELANE_MODEL_PREVIEW_FORCE_WARP=str(int(backend == "warp")),
               FILELANE_MODEL_PREVIEW_FORCE_HARDWARE=str(int(backend == "hardware")))
    req = dict(protocolVersion=1, operation=operation, path=str(source),
               outputPath=str(output), maxWidth=size, maxHeight=size)
    begin = time.perf_counter()
    reply = subprocess.run([worker], input=(json.dumps(req)+"\n").encode("utf-8"),
                           capture_output=True, timeout=15, env=env, check=True)
    elapsed = (time.perf_counter()-begin)*1000
    assert json.loads(reply.stdout)["ok"], (reply.stdout, reply.stderr)
    backend_name = next((x.strip() for x in reply.stderr.decode(errors="replace").splitlines()
                         if x.startswith("three-d/ANGLE:")), "unreported")
    return round(elapsed, 1), backend_name


def parity(a, b):
    aw, ah, ap = png(a)
    bw, bh, bp = png(b)
    assert (aw, ah) == (bw, bh)
    assert all(len(p) == 4 for p in ap) and all(len(p) == 4 for p in bp)
    assert any(x[3] > 0 for x in ap) and ap[0][3] == bp[0][3] == 0
    return [round(sum(abs(x[k]-y[k]) for x, y in zip(ap, bp))/len(ap), 4) for k in range(4)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--worker", type=Path, help="candidate EXE; default verified local package")
    parser.add_argument("--version", help="local packaged version; default manifest")
    parser.add_argument("--repetitions", type=int, default=5)
    parser.add_argument("--parallel", type=int, default=0, help="also run simultaneous jobs per sample (4 recommended)")
    parser.add_argument("--output", type=Path, help="optional write JSON to a new output path")
    args = parser.parse_args()
    if args.repetitions < 1 or args.parallel < 0 or args.parallel > 8:
        parser.error("repetitions must be positive; parallel must be 0–8")
    if args.output and args.output.exists():
        parser.error("output must be a new file")
    with tempfile.TemporaryDirectory(prefix="filelane-model-tiers-") as directory:
        work = Path(directory)
        worker = args.worker.resolve() if args.worker else unpack("model-preview", work/"worker", args.version)
        sample = ROOT/"extensions/model-preview/sample.obj"
        fixtures = [("tiny", sample, 256, "thumbnail", "warp")]
        for name, n, m in [("6k", 48, 64), ("24k", 100, 120), ("99k", 192, 260), ("248k", 250, 498)]:
            f = work/f"{name}.obj"; sphere(f, n, m)
            fixtures.append((name, f, 256, "thumbnail", "hardware" if name=="248k" else "warp"))
        for dim in [32, 512, 1024, 2048]:
            f = work/f"case{dim}.glb"; make_case(f, dim)
            fixtures.append((f"case{dim}", f, 256, "thumbnail", "hardware" if dim==2048 else "warp"))
        fixtures.extend([("caseLOD0", work/"case32.glb", 64, "thumbnail", "warp"),
                         ("caseLOD2", work/"case32.glb", 1024, "thumbnail", "hardware"),
                         ("casePreview", work/"case32.glb", 640, "preview", "hardware"),
                         ("99kPreview", work/"99k.obj", 640, "preview", "hardware")])
        for name, alpha in [("layered1500", 1.0), ("layered1500alpha", .5)]:
            f = work/f"{name}.glb"; layered_triangles(f, 1500, alpha)
            fixtures.append((name, f, 256, "thumbnail", "hardware"))
        result = {}
        for name, f, size, operation, preferred in fixtures:
            samples = {k: [] for k in ["auto", "hardware", "warp"]}
            diag, paths = {}, {}
            order = list(samples) * args.repetitions
            random.Random(name).shuffle(order)
            for i, backend in enumerate(order):
                out = work/f"{name}-{backend}-{i}.png"
                ms, driver = invoke(worker, f, out, operation, size, backend)
                samples[backend].append(ms); diag[backend] = driver; paths[backend] = out
            row = {"preferred": preferred, "coldMs": samples, "driver": diag,
                   "medianMs": {k: statistics.median(v) for k, v in samples.items()},
                   "gpuWarpPixelMeanAbsDelta": parity(paths["hardware"], paths["warp"]),
                   "autoPreferredPixelMeanAbsDelta": parity(paths["auto"], paths[preferred])}
            assert diag["hardware"] != diag["warp"], "Expected distinct hardware/WARP backends"
            assert diag["auto"] == diag[preferred], (name, diag)
            assert not any(row["autoPreferredPixelMeanAbsDelta"]), (name, row)
            assert max(row["gpuWarpPixelMeanAbsDelta"]) < 2, (name, row)
            if args.parallel:
                row["parallelBatchMs"] = {}
                for backend in samples:
                    values = []
                    for rep in range(3):
                        begin = time.perf_counter()
                        with ThreadPoolExecutor(max_workers=args.parallel) as pool:
                            jobs = [pool.submit(invoke, worker, f, work/f"{name}-{backend}-{rep}-{i}-parallel.png",
                                                operation, size, backend) for i in range(args.parallel)]
                            [job.result() for job in jobs]
                        values.append(round((time.perf_counter()-begin)*1000, 1))
                    row["parallelBatchMs"][backend] = values
            result[name] = row
            print(name, row["medianMs"], row["autoPreferredPixelMeanAbsDelta"], file=sys.stderr, flush=True)
        data = json.dumps(result, indent=2)
        if args.output:
            with args.output.open("x", encoding="utf-8") as output:
                output.write(data+"\n")
        print(data)


if __name__ == "__main__":
    main()
