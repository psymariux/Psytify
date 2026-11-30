#!/usr/bin/env python3
"""Psytify brand marks: the ribbon-P ("Nastro") as exact geometry, no raster.

Writes design/assets/brand/*.svg, design/assets/psytify.svg (the app icon) and the desktop icon PNG/ICO.
Needs: fontTools (outlines Inter SemiBold, SIL OFL, already in design/assets/fonts), rsvg-convert, Pillow.

Usage: python3 -I design/tools/brand.py
"""
import math
import struct
import subprocess
import sys
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

REPO = Path(__file__).resolve().parents[2]
ASSETS = REPO / "design" / "assets"
BRAND = ASSETS / "brand"

# Palette (see design/assets/brand/LOGO.md)
VIOLET = "#7B5CFF"
PINK = "#FF5CA8"
INK = "#1B1530"
WHITE = "#FFFFFF"

# Construction: the ribbon is one stroke of width W made of semicircles about two centres D apart.
D = 14.0  # half the pitch of the spiral
W = 16.0  # stroke width
H = 102.0  # total height of the mark in the 128 box


def f(v: float) -> str:
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def ribbon(scale: float = 1.0, cx: float = 64.0, cy: float = 64.0, shift: tuple[float, float] = (0, 0)):
    """Filled outline of the mark. Returns (path_d, skeleton points) centred on (cx, cy).

    Every subpath is counter-clockwise so overlaps merge under nonzero fill.
    """
    h = W / 2
    a, b = -D / 2, D / 2
    # (centre x, radius, upper half?) : seg1 left->right below, seg2 right->left above
    segs = [(b, 1.5 * D, False), (a, 2.5 * D, True)]
    top = -2.5 * D - h
    xmin, xmax = -3 * D - h, 2 * D + h
    yb = top + H - h  # stem end (centre of the round cap)
    # place the bbox centre at (cx, cy)
    ox = cx - (xmin + xmax) / 2 * scale + shift[0]
    oy = cy - (top + H / 2) * scale + shift[1]

    def P(x, y):
        return x * scale + ox, y * scale + oy

    s = scale
    out = []

    def circle(x, y, r):
        px, py = P(x, y)
        r *= s
        return f"M{f(px - r)} {f(py)}a{f(r)} {f(r)} 0 1 0 {f(2 * r)} 0a{f(r)} {f(r)} 0 1 0 {f(-2 * r)} 0Z"

    for c, r, up in segs:
        ro, ri = (r + h) * s, (r - h) * s
        if up:
            sx, ex, six, eix = c + (r + h), c - (r + h), c + (r - h), c - (r - h)
        else:
            sx, ex, six, eix = c - (r + h), c + (r + h), c - (r - h), c + (r - h)
        x, y = P(sx, 0)
        d = f"M{f(x)} {f(y)}"
        x, y = P(ex, 0)
        d += f"A{f(ro)} {f(ro)} 0 0 0 {f(x)} {f(y)}"
        x, y = P(eix, 0)
        d += f"L{f(x)} {f(y)}"
        x, y = P(six, 0)
        d += f"A{f(ri)} {f(ri)} 0 0 1 {f(x)} {f(y)}Z"
        out.append(d)
    out.append(circle(-D, 0, h))  # inner end of the curl
    x0, y0 = P(-3 * D - h, 0)
    x1, y1 = P(-3 * D + h, yb)
    out.append(f"M{f(x0)} {f(y0)}V{f(y1)}H{f(x1)}V{f(y0)}Z")
    out.append(circle(-3 * D, yb, h))

    # skeleton for safe-zone checks: points of the centre line plus the stroke radius
    pts = []
    for c, r, up in segs:
        for i in range(0, 181, 3):
            t = math.radians(i)
            px = c + r * math.cos(t) * (1 if up else -1)
            py = -r * math.sin(t) if up else r * math.sin(t)
            pts.append(P(px, py))
    for i in range(0, 41):
        pts.append(P(-3 * D, yb * i / 40))
    return "".join(out), pts, h * s


def max_radius(pts, h, cx, cy):
    return max(math.hypot(x - cx, y - cy) for x, y in pts) + h


def grad(id_: str, x1, y1, x2, y2, c1=VIOLET, c2=PINK) -> str:
    return (
        f'<linearGradient id="{id_}" gradientUnits="userSpaceOnUse" x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}">'
        f'<stop offset="0" stop-color="{c1}"/><stop offset="1" stop-color="{c2}"/></linearGradient>'
    )


def svg(view: str, body: str, title: str) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">\n'
        f"<title>{title}</title>\n{body}\n</svg>\n"
    )


def mark_svg() -> str:
    d, _, _ = ribbon()
    return svg(
        "0 0 128 128",
        f"<defs>{grad('psytify-g', 24, 12, 104, 116)}</defs>\n"
        f'<path fill="url(#psytify-g)" d="{d}"/>',
        "Psytify",
    )


def mono_svg() -> str:
    d, _, _ = ribbon()
    return svg("0 0 128 128", f'<path fill="currentColor" d="{d}"/>', "Psytify")


ICON_SCALE = 0.66
ICON_SHIFT = (0.0, 1.0)
ICON_BG = ("#6F4BFF", "#FF5CA8")  # top-left to bottom-right


def icon_svg() -> str:
    d, _, _ = ribbon(ICON_SCALE, shift=ICON_SHIFT)
    return svg(
        "0 0 128 128",
        "<defs>" + grad("psytify-bg", 0, 0, 128, 128, *ICON_BG) + "</defs>\n"
        '<rect width="128" height="128" rx="29" fill="url(#psytify-bg)"/>\n'
        f'<path fill="{WHITE}" d="{d}"/>',
        "Psytify",
    )


ADAPTIVE_SCALE = 0.50


def adaptive_svgs():
    d, pts, h = ribbon(ADAPTIVE_SCALE, 54, 54, shift=ICON_SHIFT)
    r = max_radius(pts, h, 54, 54)
    fg = svg("0 0 108 108", f'<path fill="{WHITE}" d="{d}"/>', "Psytify")
    bg = svg(
        "0 0 108 108",
        "<defs>" + grad("psytify-bg", 0, 0, 108, 108, *ICON_BG) + '</defs>\n<rect width="108" height="108" fill="url(#psytify-bg)"/>',
        "Psytify",
    )
    return fg, bg, r


def text_path(font: TTFont, text: str, size: float, x: float, y: float, track: float, kern: dict) -> tuple[str, float]:
    gs = font.getGlyphSet()
    cmap = font.getBestCmap()
    upm = font["head"].unitsPerEm
    k = size / upm
    parts = []
    pen_x = x
    prev = None
    for ch in text:
        name = cmap[ord(ch)]
        if prev and (prev + ch) in kern:
            pen_x += kern[prev + ch] * size
        pen = SVGPathPen(gs, ntos=f)
        gs[name].draw(TransformPen(pen, (k, 0, 0, -k, pen_x, y)))
        parts.append(pen.getCommands())
        pen_x += gs[name].width * k + track * size
        prev = ch
    return "".join(parts), pen_x - track * size


def wordmark_svg(text_fill: str) -> str:
    font = TTFont(ASSETS / "fonts" / "Inter-SemiBold.ttf")
    d, _, _ = ribbon()
    size = 76.0
    kern = {"Ps": 0.0, "sy": 0.0, "yt": 0.045, "ti": 0.012, "if": 0.012, "fy": 0.04}
    t, end = text_path(font, "Psytify", size, 128 + 6, 85.0, -0.012, kern)
    width = end + 8
    return svg(
        f"0 0 {f(width)} 128",
        f"<defs>{grad('psytify-g', 24, 12, 104, 116)}</defs>\n"
        f'<path fill="url(#psytify-g)" d="{d}"/>\n'
        f'<path fill="{text_fill}" d="{t}"/>',
        "Psytify",
    )


def png(svg_path: Path, side: int, out: Path) -> None:
    subprocess.run(["rsvg-convert", "-w", str(side), "-h", str(side), str(svg_path), "-o", str(out)], check=True)


def ico(entries: list[tuple[int, bytes]], out: Path) -> None:
    head = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    table, data = b"", b""
    for side, blob in entries:
        table += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    out.write_bytes(head + table + data)


def main() -> int:
    BRAND.mkdir(parents=True, exist_ok=True)
    (BRAND / "psytify-mark.svg").write_text(mark_svg())
    (BRAND / "psytify-mark-mono.svg").write_text(mono_svg())
    (BRAND / "psytify-wordmark.svg").write_text(wordmark_svg(INK))
    (BRAND / "psytify-wordmark-light.svg").write_text(wordmark_svg(WHITE))
    icon = icon_svg()
    (BRAND / "psytify-icon.svg").write_text(icon)
    (ASSETS / "psytify.svg").write_text(icon)
    fg, bg, r = adaptive_svgs()
    (BRAND / "psytify-icon-foreground.svg").write_text(fg)
    (BRAND / "psytify-icon-background.svg").write_text(bg)
    print(f"adaptive foreground max radius {r:.1f} (safe zone 33)")
    icons = ASSETS / "icons"
    png(BRAND / "psytify-icon.svg", 256, icons / "psytify-256.png")
    png(BRAND / "psytify-icon.svg", 512, icons / "psytify-512.png")
    tmp = icons / ".ico-tmp.png"
    entries = []
    for side in (16, 24, 32, 48, 64, 128, 256):
        png(BRAND / "psytify-icon.svg", side, tmp)
        entries.append((side, tmp.read_bytes()))
    tmp.unlink()
    ico(entries, icons / "psytify.ico")
    return 0


if __name__ == "__main__":
    sys.exit(main())
