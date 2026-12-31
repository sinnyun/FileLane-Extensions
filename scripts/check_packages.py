#!/usr/bin/env python3
"""Native acceptance: unpack the exact distributable and exercise the stdin/PNG contract."""
from __future__ import annotations

import argparse
import binascii
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import struct
import subprocess
import tempfile
import zipfile
import zlib

import extensions as ext


def png(path: Path):
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    chunks = {}
    i = 8
    while i < len(data):
        size, tag = struct.unpack(">I4s", data[i:i + 8])
        body = data[i + 8:i + 8 + size]
        crc = struct.unpack(">I", data[i + 8 + size:i + 12 + size])[0]
        assert crc == binascii.crc32(tag + body), "PNG CRC mismatch"
        chunks.setdefault(tag, []).append(body)
        i += 12 + size
    assert i == len(data) and b"IEND" in chunks
    width, height, depth, color, compression, filtering, interlace = struct.unpack(">IIBBBBB", chunks[b"IHDR"][0])
    assert (compression, filtering, interlace) == (0, 0, 0)
    assert depth == 8, depth
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[color]
    stride = width * channels
    raw = zlib.decompress(b"".join(chunks[b"IDAT"]))
    assert len(raw) == (stride + 1) * height
    previous = bytearray(stride)
    output = []
    def paeth(a, b, c):
        p = a + b - c
        da, db, dc = abs(p - a), abs(p - b), abs(p - c)
        return a if da <= db and da <= dc else b if db <= dc else c
    for row in range(height):
        scan = raw[row * (stride + 1):(row + 1) * (stride + 1)]
        method = scan[0]
        values = bytearray(scan[1:])
        assert method in (0, 1, 2, 3, 4)
        for col in range(stride):
            a = values[col - channels] if col >= channels else 0
            b = previous[col]
            c = previous[col - channels] if col >= channels else 0
            predictor = (0, a, b, (a + b) // 2, paeth(a, b, c))[method]
            values[col] = (values[col] + predictor) & 255
        previous = values
        output.extend(tuple(values[col:col+channels]) for col in range(0, stride, channels))
    return width, height, output


def package_path(slug, version=None):
    m, _ = ext.manifest(slug)
    return ext.DIST / slug / f'{m["id"]}-{version or m["version"]}-{ext.PLATFORM}.zip'


def unpack(slug, directory, version=None):
    package = package_path(slug, version)
    expected = package.with_suffix(".zip.sha256").read_text(encoding="utf-8").split()[0]
    assert ext.digest(package) == expected
    with zipfile.ZipFile(package) as zf:
        assert zf.testzip() is None
        names = zf.namelist()
        assert len(names) == len(set(names))
        for name in names:
            p = PurePosixPath(name)
            assert not p.is_absolute() and ".." not in p.parts and ":" not in name and "\\" not in name
        assert "manifest.json" in names and "bin/worker.exe" in names and "THIRD_PARTY.txt" in names
        m = json.loads(zf.read("manifest.json"))
        assert m["schemaVersion"] == 1 and m["version"] == (version or ext.manifest(slug)[0]["version"])
        assert m["worker"]["entry"] == "bin/worker.exe"
        zf.extractall(directory)
    worker = directory / m["worker"]["entry"]
    ext.verify_pe(worker)
    return worker


def invoke(worker, source, output, operation="thumbnail", width=128, height=128, expected=True, **override):
    original_sha = ext.digest(source) if source.is_file() else None
    request = {"protocolVersion": 1, "operation": operation, "path": str(source.resolve()),
               "outputPath": str(output.resolve()), "maxWidth": width, "maxHeight": height,
               **override}
    result = subprocess.run([worker], input=json.dumps(request) + "\n", encoding="utf-8",
                            text=True, capture_output=True, timeout=15, check=True)
    lines = result.stdout.strip().splitlines()
    assert len(lines) == 1, result.stdout
    answer = json.loads(lines[0])
    assert answer["ok"] is expected, answer
    if expected:
        assert output.is_file() and png(output)[0] <= width and png(output)[1] <= height
    else:
        assert isinstance(answer["error"], str) and answer["error"].strip()
    assert original_sha is None or ext.digest(source) == original_sha, "Renderer changed the source"
    return answer


def test_svg(worker, work):
    source = work / "矢量样例.svg"
    shutil.copyfile(ext.EXTENSIONS / "svg-renderer" / "sample.svg", source)
    thumb, preview = work / "thumbnail.png", work / "preview.png"
    invoke(worker, source, thumb, width=128, height=128)
    invoke(worker, source, preview, "preview", 640, 320)
    w, h, px = png(thumb)
    assert (w, h) == (128, 64) and len(set(px)) > 16
    assert px[0][3] == 0 and any(p[3] == 255 for p in px), "transparent SVG lost transparency"
    assert png(preview)[:2] == (640, 320)
    invalid = work / "invalid.svg"
    invalid.write_text("<svg broken>", encoding="utf-8")
    failed = work / "invalid.png"
    invoke(worker, invalid, failed, expected=False)
    assert not failed.exists()
    external = work / "external.svg"
    external.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="secret.png" width="10" height="10"/></svg>', encoding="utf-8")
    invoke(worker, external, failed, expected=False)
    assert not failed.exists()
    print("SVG: actual gradient/path/text/transparent pixels, 128x64 thumbnail and 640x320 preview; broken or external image reference rejected")
    return 4


def test_pnm(worker, work):
    formats = {
        "P1.pbm": b"P1\n2 2\n0 1\n1 0\n",
        "P2.pgm": b"P2\n2 2\n255\n0 127 255 64\n",
        "P3.ppm": b"P3\n2 2\n255\n255 0 0 0 255 0 0 0 255 255 255 255\n",
        "P4.pbm": b"P4\n2 2\n\x40\x80",
        "P5.pgm": b"P5\n2 2\n255\n\x00\x7f\xff\x40",
        "P6.pnm": b"P6\n2 2\n255\n\xff\x00\x00\x00\xff\x00\x00\x00\xff\xff\xff\xff",
        "P7.pam": b"P7\nWIDTH 2\nHEIGHT 2\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n\xff\x00\x00\xff\x00\xff\x00\xff\x00\x00\xff\x00\xff\xff\xff\xff",
    }
    for name, data in formats.items():
        source = work / name
        source.write_bytes(data)
        output = work / (name + ".png")
        invoke(worker, source, output, "preview")
        w, h, pixels = png(output)
        assert (w, h) == (2, 2) and len(set(pixels)) > 1, name
        if name == "P7.pam":
            assert pixels[2][-1] == 0
    source = work / "中文测试图片.ppm"
    shutil.copyfile(ext.EXTENSIONS / "pnm-renderer" / "sample.ppm", source)
    thumb = work / "thumbnail.png"
    invoke(worker, source, thumb, "thumbnail", 4, 4)
    assert png(thumb)[:2] == (4, 2)
    assert len(set(png(thumb)[2])) >= 3
    invalid = work / "invalid.ppm"
    invalid.write_bytes(b"P6\n65535 65535\n255\n\x00")
    failed = work / "invalid.png"
    invoke(worker, invalid, failed, expected=False)
    assert not failed.exists()
    print("PNM: real P1-P7 decode/pixel checks, Unicode source, alpha, aspect fit; oversized invalid image rejected")
    return 9


def test_protocol(worker, slug, work):
    original = ext.EXTENSIONS / slug / ("sample.svg" if slug == "svg-renderer" else "sample.ppm")
    source = (work / original.name)
    shutil.copyfile(original, source)
    absent = work / "never-created.png"
    invoke(worker, source, absent, expected=False, protocolVersion=2)
    invoke(worker, source, absent, expected=False, operation="background")
    invoke(worker, source, absent, width=2049, expected=False)
    invoke(worker, source, absent, expected=False, outputPath="relative.png")
    invoke(worker, source, absent, expected=False, path=str(work / "missing"))
    assert not absent.exists()
    existing = work / "existing.png"
    existing.write_bytes(b"keep")
    invoke(worker, source, existing, expected=False)
    assert existing.read_bytes() == b"keep"
    print(f"{slug}: protocol, invalid operation, dimensions, missing input, relative path, no overwrite all rejected")
    return 6


def test_update(work):
    old_worker = unpack("pnm-renderer", work / "old", "1.0.0")
    new_worker = unpack("pnm-renderer", work / "new", "1.1.0")
    source = work / "checker.ppm"
    # Small but high-frequency input; nearest and triangle produce visibly different resized pixels.
    source.write_bytes(b"P6\n96 64\n255\n" + bytes(v for y in range(64) for x in range(96) for v in ((255 if (x+y)%2 else 0),)*3))
    old, new = work / "old.png", work / "new.png"
    invoke(old_worker, source, old, "preview", 13, 11)
    invoke(new_worker, source, new, "preview", 13, 11)
    assert png(old)[:2] == png(new)[:2]
    assert png(old)[2] != png(new)[2]
    assert any(0 < p[0] < 255 for p in png(new)[2])
    print("PNM real v1.0.0 -> v1.1.0 update ships a different preview raster (same ID and package protocol)")
    return 1


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("slug", nargs="?", choices=ext.list_slugs())
    parser.add_argument("--update", action="store_true")
    args = parser.parse_args()
    count = 0
    for slug in [args.slug] if args.slug else ext.list_slugs():
        with tempfile.TemporaryDirectory(prefix="FileLane-worker-acceptance-") as directory:
            work = Path(directory)
            worker = unpack(slug, work / "installed")
            count += (test_svg if slug == "svg-renderer" else test_pnm)(worker, work)
            count += test_protocol(worker, slug, work)
    if args.update:
        with tempfile.TemporaryDirectory(prefix="FileLane-worker-update-") as directory:
            count += test_update(Path(directory))
    print(f"PASS {count} checks; packages unpacked into isolated temporary directories. FileLane host was not compiled.")


if __name__ == "__main__":
    main()
