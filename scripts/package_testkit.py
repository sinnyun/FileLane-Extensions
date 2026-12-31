#!/usr/bin/env python3
"""Reusable native ZIP and worker protocol verification for each independently-developed extension."""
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


def test_protocol(worker, slug, original, work):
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
