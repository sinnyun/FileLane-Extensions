# This file belongs to the SVG plugin, never to the host or shared build matrix.
from pathlib import Path
import shutil
import extensions as ext
from package_testkit import invoke, png

SAMPLE = "sample.svg"

def test_worker(worker, work):
    source = work / "矢量样例.svg"
    shutil.copyfile(ext.EXTENSIONS / "svg-renderer" / "sample.svg", source)
    thumb, preview = work / "thumbnail.png", work / "preview.png"
    invoke(worker, source, thumb, width=128, height=128)
    invoke(worker, source, preview, "preview", 640, 320)
    w, h, px = png(thumb)
    assert (w, h) == (128, 64) and len(set(px)) > 16
    assert px[0][3] == 0 and any(p[3] == 255 for p in px), "transparent SVG lost transparency"
    assert png(preview)[:2] == (640, 320)
    # A shape-only pass cannot prove that text survived a font-discovery optimization.
    for family, weight in [("Arial","normal"), ("Times New Roman","bold")]:
        text = work / f"text-{weight}.svg"
        text.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><text x="2" y="30" font-family="{family}" font-weight="{weight}" font-size="24">FileLane</text></svg>',encoding="utf-8")
        out = work / f"text-{weight}.png"
        invoke(worker, text, out, width=120, height=40)
        w,h,pixels = png(out)
        assert (w,h) == (120,40) and sum(p[3]>0 for p in pixels)>100, "Font glyphs were not painted"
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
    return 6
