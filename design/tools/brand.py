#!/usr/bin/env python3
"""Psytify brand: the lava-lamp P. Writes every logo file from exact geometry (no raster sources).

Writes design/assets/brand/*.svg, design/assets/psytify.svg (the app icon) and design/assets/icons/{psytify.ico,
psytify-256.png, psytify-512.png}. The Android launcher files come from design/tools/launcher.py, which imports this.
The geometry lives in brand_directions.py (`d_mark`, the letter engine), kept as the archive of the other directions.

Usage: python3 -I design/tools/brand.py        Needs rsvg-convert and Pillow.
"""
import importlib.util
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parents[1]
ASSETS = REPO / "design" / "assets"
BRAND = ASSETS / "brand"


def _load(name):
    spec = importlib.util.spec_from_file_location(name, TOOLS / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


bd = _load("brand_directions")
f = bd.f

# Palette
ORANGE, PINK, VIOLET = "#FFB02E", "#FF4F7B", "#9B3DFF"  # gradient stops, top to bottom (0, 0.45, 1)
VIOLET_ON_DARK, PINK_ON_DARK = "#B27BFF", "#FF5C8A"
TILE = ("#1B0B3F", "#0A0420")  # app icon tile, top left to bottom right
ADAPTIVE_BG = "#140736"  # Android adaptive background (solid)
GRAD = [(0, ORANGE), (0.45, PINK), (1, VIOLET)]

# The mark's boxes in the 128 canvas (full: head, stem and bubbles; small: no bubbles)
FULL_BOX = (31.0, 11.0, 112.0, 120.0)
SMALL_BOX = (28.0, 8.0, 104.0, 117.0)


def centre(box):
    return (box[0] + box[2]) / 2, (box[1] + box[3]) / 2


def place(box, cx, cy, scale):
    bx, by = centre(box)
    return f'transform="translate({f(cx - bx * scale)} {f(cy - by * scale)}) scale({f(scale)})"'


def lava(id_="lava", stops=GRAD):
    return bd.lin(id_, 0, 8, 0, 120, stops)


def mark_svg(small=False, mono=False):
    box = SMALL_BOX if small else FULL_BOX
    body = bd.d_mark(small, fill="currentColor" if mono else "url(#lava)", gloss=not mono and not small, bubbles=not small)
    return bd.svg("0 0 128 128", f'<g {place(box, 64, 64, 1)}>{body}</g>', "" if mono else lava())


def icon_svg(small=False):
    defs = bd.lin("tile", 0, 0, 128, 128, [(0, TILE[0]), (1, TILE[1])]) + lava()
    box, sc = (SMALL_BOX, 0.78) if small else (FULL_BOX, 0.74)
    return bd.svg("0 0 128 128", bd.tile("tile") + f'<g {place(box, 64, 64, sc)}>{bd.d_mark(small, bubbles=not small, gloss=not small)}</g>', defs)


def adaptive_fg_svg(scale, mono=False):
    body = bd.d_mark(False, fill="#FFFFFF" if mono else "url(#lava)", gloss=not mono)
    return bd.svg("0 0 108 108", f'<g {place(FULL_BOX, 54, 54, scale)}>{body}</g>', "" if mono else lava())


def adaptive_bg_svg():
    return bd.svg("0 0 108 108", f'<rect width="108" height="108" fill="{ADAPTIVE_BG}"/>')


def render(svg_text, side, out):
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as t:
        t.write(svg_text)
        p = t.name
    try:
        subprocess.run(["rsvg-convert", "-w", str(side), "-h", str(side), p, "-o", str(out)], check=True)
    finally:
        Path(p).unlink()


def adaptive_scale(limit=32.6):
    """Largest scale at which every painted pixel of the foreground stays inside the 66 dp safe circle."""
    from PIL import Image

    lo, hi = 0.3, 1.0
    for _ in range(14):
        mid = (lo + hi) / 2
        with tempfile.TemporaryDirectory() as d:
            png = Path(d) / "fg.png"
            render(adaptive_fg_svg(mid), 432, png)
            im = Image.open(png).convert("RGBA")
            a = im.getchannel("A").point(lambda v: 255 if v > 8 else 0)
            w, h = im.size
            r = 0.0
            px = a.load()
            for y in range(h):
                for x in range(w):
                    if px[x, y]:
                        r = max(r, ((x + 0.5 - w / 2) ** 2 + (y + 0.5 - h / 2) ** 2) ** 0.5 / 4)
        lo, hi = (mid, hi) if r <= limit else (lo, mid)
    return round(lo, 3)


def wordmark_svg(on_dark):
    stops = [(0, ORANGE), (0.5, PINK_ON_DARK if on_dark else PINK), (1, VIOLET_ON_DARK if on_dark else VIOLET)]
    bub = []

    def idot(x, y, st):
        bub.extend([("D", x, y, 0.7), ("D", x + 17, y - 22, 0.22), ("D", x + 4, y - 40, 0.13)])
        return []

    st = bd.Style(16, xh=70, idot=idot)
    ops, _ = bd.word("Psytify", st)
    ops += bub
    bb = bd.bbox_of(ops, st.w)
    defs = lava() + bd.lin("lava-w", bb[0], 0, bb[2], 0, stops)
    body = f'<path fill="url(#lava-w)" d="{bd.stroke(ops, st.w)}"/>'
    view, b, _ = bd.lockup(bd.d_mark(), "", body, bb, mark_scale=0.95, gap=8)
    return bd.svg(view, b, defs)


def ico(entries, out):
    head = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    table, data = b"", b""
    for side, blob in entries:
        table += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    out.write_bytes(head + table + data)


def main():
    BRAND.mkdir(parents=True, exist_ok=True)
    for old in ("psytify-wordmark-light.svg",):
        (BRAND / old).unlink(missing_ok=True)
    w = lambda name, text: (BRAND / name).write_text(text)
    w("psytify-mark.svg", mark_svg())
    w("psytify-mark-small.svg", mark_svg(small=True))
    w("psytify-mark-mono.svg", mark_svg(mono=True))
    w("psytify-mark-mono-small.svg", mark_svg(small=True, mono=True))
    w("psytify-wordmark.svg", wordmark_svg(False))
    w("psytify-wordmark-on-dark.svg", wordmark_svg(True))
    icon, small = icon_svg(), icon_svg(small=True)
    w("psytify-icon.svg", icon)
    w("psytify-icon-small.svg", small)
    (ASSETS / "psytify.svg").write_text(icon)
    scale = adaptive_scale()
    w("psytify-icon-foreground.svg", adaptive_fg_svg(scale))
    w("psytify-icon-monochrome.svg", adaptive_fg_svg(scale, mono=True))
    w("psytify-icon-background.svg", adaptive_bg_svg())
    print(f"adaptive foreground scale {scale}")
    icons = ASSETS / "icons"
    render(icon, 256, icons / "psytify-256.png")
    render(icon, 512, icons / "psytify-512.png")
    entries = []
    with tempfile.TemporaryDirectory() as d:
        for side in (16, 24, 32, 48, 64, 128, 256):
            png = Path(d) / f"{side}.png"
            render(small if side <= 32 else icon, side, png)
            entries.append((side, png.read_bytes()))
    ico(entries, icons / "psytify.ico")
    return 0


if __name__ == "__main__":
    sys.exit(main())
