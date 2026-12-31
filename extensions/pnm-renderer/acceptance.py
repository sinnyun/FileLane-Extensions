# Tests for this one extension, including its independent release-update proof.
from pathlib import Path
import shutil
import extensions as ext
from package_testkit import invoke, png, unpack

SAMPLE = "sample.ppm"

def test_worker(worker, work):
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
