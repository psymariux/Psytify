#!/usr/bin/env python3
"""Psytify brand: the R3 Kiku mark (headphones over a ribbon fringe with a swallowtail, a closed listening eye).

The mark is drawn once, as filled paths on a 128 canvas, and those four files are the hand-authored sources this
tool reads (it never rewrites them):

  design/assets/brand/psytify-mark.svg              the mark in three layers (headphones, fringe, eye), light on dark
  design/assets/brand/psytify-mark-mono.svg         the same silhouette as one path, currentColor
  design/assets/brand/psytify-mark-mono-small.svg   the dedicated 16 to 32 px drawing (bolder lid, one path), currentColor
  design/assets/brand/psytify-wordmark-on-dark.svg  mark + "Psytify" (Geist SemiBold outlined, record tittle), on dark

From them it writes the derived files:

  design/assets/brand/psytify-mark-small.svg, psytify-wordmark.svg (one colour, for light backgrounds),
  psytify-icon.svg, psytify-icon-small.svg, psytify-icon-{foreground,background,monochrome}.svg (Android, 108 x 108),
  design/assets/psytify.svg (the desktop app icon) and design/assets/icons/{psytify.ico, psytify-256.png, psytify-512.png}.

The Android launcher files come from design/tools/launcher.py, which imports this module. Colours are the Psytify
palette only (docs/design/PSYTIFY_DESIGN_CONSTITUTION.md section 3).

Usage: python3 -I design/tools/brand.py
Needs Pillow (not even that for the SVGs) and a rasteriser: rsvg-convert, or Node with Playwright (design/tools/rasterize.js).
"""
import json
import math
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parents[1]
ASSETS = REPO / "design" / "assets"
BRAND = ASSETS / "brand"

# Palette (Constitution section 3). The mark is one colour; the warm accent only dots the "i" of the wordmark on dark.
BACKGROUND = "#0B0B0C"  # app icon tile and Android adaptive background
TEXT = "#EAE9E6"  # the mark on dark
ACCENT = "#B5A08A"  # the record tittle of the wordmark on dark

# The 128 canvas: the full mark and the small mark are centred on this point and scaled by these factors in the tiles.
CENTRE = (64.0, 65.0)  # one unit below the middle: the headphones' cups hang low, this sits the mass at the optical centre
ICON_SCALE = 0.8255  # full mark in the 128 tile: about 68 % of the tile's width
ICON_SMALL_SCALE = 0.78  # small mark in the small tile (16 to 32 px)
TILE_RADIUS = 28.5  # 22.3 % of the tile: the iOS-style squircle approximation used by the icon master
SAFE_RADIUS = 32.6  # Android adaptive: 66 dp safe circle is radius 33, keep a little under


# ---------------------------------------------------------------- reading the sources
def read_paths(name):
    """The path data of every <path d="..."> in a brand SVG, in order."""
    text = (BRAND / name).read_text(encoding="utf-8")
    return re.findall(r'<path\b[^>]*?\sd="([^"]+)"', text)


def mark_layers():
    return read_paths("psytify-mark.svg")


def mark_mono():
    paths = read_paths("psytify-mark-mono.svg")
    assert len(paths) == 1, "psytify-mark-mono.svg must be one path"
    return paths[0]


def mark_mono_small():
    paths = read_paths("psytify-mark-mono-small.svg")
    assert len(paths) == 1, "psytify-mark-mono-small.svg must be one path"
    return paths[0]


def f(v):
    s = f"{v:.3f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


# ---------------------------------------------------------------- geometry
def flatten(d, steps=16):
    """Points along an absolute path (M L H V C Q Z): enough to measure a bounding box or a radius."""
    toks = re.findall(r"[A-Za-z]|-?\d*\.?\d+(?:e-?\d+)?", d)
    pts, i, cmd = [], 0, None
    x = y = sx = sy = 0.0

    def num():
        nonlocal i
        v = float(toks[i])
        i += 1
        return v

    while i < len(toks):
        if re.match(r"[A-Za-z]", toks[i]):
            cmd = toks[i]
            i += 1
        if cmd in ("Z", "z"):
            x, y = sx, sy
            continue
        if cmd == "M":
            x, y = num(), num()
            sx, sy = x, y
            pts.append((x, y))
            cmd = "L"
        elif cmd == "L":
            x, y = num(), num()
            pts.append((x, y))
        elif cmd == "H":
            x = num()
            pts.append((x, y))
        elif cmd == "V":
            y = num()
            pts.append((x, y))
        elif cmd == "C":
            x1, y1, x2, y2, x3, y3 = (num() for _ in range(6))
            for k in range(1, steps + 1):
                t = k / steps
                u = 1 - t
                pts.append((u**3 * x + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t**3 * x3,
                            u**3 * y + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t**3 * y3))
            x, y = x3, y3
        elif cmd == "Q":
            x1, y1, x2, y2 = (num() for _ in range(4))
            for k in range(1, steps + 1):
                t = k / steps
                u = 1 - t
                pts.append((u * u * x + 2 * u * t * x1 + t * t * x2, u * u * y + 2 * u * t * y1 + t * t * y2))
            x, y = x2, y2
        else:
            raise ValueError(f"path command {cmd!r} is not supported")
    return pts


def bbox(d):
    pts = flatten(d)
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return min(xs), min(ys), max(xs), max(ys)


def box_centre(box):
    return (box[0] + box[2]) / 2, (box[1] + box[3]) / 2


def place(box, centre, scale):
    """`transform` that puts the middle of `box` on `centre` at `scale`."""
    bx, by = box_centre(box)
    return f'transform="translate({f(centre[0] - bx * scale)} {f(centre[1] - by * scale)}) scale({f(scale)})"'


def max_radius(d, box_scale, box, centre, about):
    """Largest distance from `about` of any point of `d` after `place(box, centre, box_scale)`."""
    bx, by = box_centre(box)
    ox, oy = centre[0] - bx * box_scale, centre[1] - by * box_scale
    return max(math.hypot(ox + px * box_scale - about[0], oy + py * box_scale - about[1]) for px, py in flatten(d, 24))


# ---------------------------------------------------------------- SVG text
def svg(view, body, title="Psytify"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">\n<title>{title}</title>\n{body}\n</svg>\n'


def path(d, fill):
    return f'<path fill="{fill}" d="{d}"/>'


def mark_small_svg():
    return svg("0 0 128 128", path(mark_mono_small(), TEXT))


def full_box():
    return bbox(mark_mono())


def small_box():
    return bbox(mark_mono_small())


def icon_svg(small=False):
    tile = f'<rect width="128" height="128" rx="{f(TILE_RADIUS)}" fill="{BACKGROUND}"/>'
    if small:
        body = f'<g {place(small_box(), CENTRE, ICON_SMALL_SCALE)}>{path(mark_mono_small(), TEXT)}</g>'
    else:
        body = f'<g {place(full_box(), CENTRE, ICON_SCALE)}>' + "".join(path(d, TEXT) for d in mark_layers()) + "</g>"
    return svg("0 0 128 128", tile + "\n" + body)


def adaptive_scale():
    """Largest scale at which every point of the mark stays inside the 66 dp safe circle of the 108 dp layer."""
    d = mark_mono()
    box = full_box()
    centre = (54.0, 54.0)
    lo, hi = 0.3, 1.5
    for _ in range(30):
        mid = (lo + hi) / 2
        if max_radius(d, mid, box, centre, centre) <= SAFE_RADIUS:
            lo = mid
        else:
            hi = mid
    return math.floor(lo * 1000) / 1000


def adaptive_fg_svg(scale, mono=False):
    colour = TEXT
    body = f'<g {place(full_box(), (54.0, 54.0), scale)}>' + "".join(path(d, colour) for d in mark_layers()) + "</g>"
    if mono:
        body = f'<g {place(full_box(), (54.0, 54.0), scale)}>{path(mark_mono(), colour)}</g>'
    return svg("0 0 108 108", body)


def adaptive_bg_svg():
    return svg("0 0 108 108", f'<rect width="108" height="108" fill="{BACKGROUND}"/>')


def wordmark_svg(on_dark):
    """The wordmark: on dark it is the source file; for light backgrounds every fill becomes the one ink colour."""
    text = (BRAND / "psytify-wordmark-on-dark.svg").read_text(encoding="utf-8")
    if on_dark:
        return text
    return text.replace(f'fill="{TEXT}"', f'fill="{BACKGROUND}"').replace(f'fill="{ACCENT}"', f'fill="{BACKGROUND}"')


def wordmark_view_box():
    m = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', (BRAND / "psytify-wordmark-on-dark.svg").read_text())
    return float(m.group(1)), float(m.group(2))


# ---------------------------------------------------------------- rasterising
class Rasterizer:
    """Collects SVG -> PNG jobs and runs them in one go: rsvg-convert when installed, else Node + Playwright."""

    def __init__(self):
        self.jobs = []
        self.tmp = tempfile.TemporaryDirectory()

    def add(self, svg_text, side, out):
        src = Path(self.tmp.name) / f"job{len(self.jobs)}.svg"
        src.write_text(svg_text, encoding="utf-8")
        self.jobs.append({"svg": str(src), "size": side, "out": str(out)})

    def run(self):
        for job in self.jobs:
            Path(job["out"]).parent.mkdir(parents=True, exist_ok=True)
        if shutil.which("rsvg-convert"):
            for j in self.jobs:
                subprocess.run(["rsvg-convert", "-w", str(j["size"]), "-h", str(j["size"]), j["svg"], "-o", j["out"]], check=True)
        else:
            manifest = Path(self.tmp.name) / "jobs.json"
            manifest.write_text(json.dumps(self.jobs))
            subprocess.run(["node", str(TOOLS / "rasterize.js"), str(manifest)], check=True)
        self.jobs = []


def render(svg_text, side, out):
    r = Rasterizer()
    r.add(svg_text, side, out)
    r.run()


def ico(entries, out):
    head = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    table, data = b"", b""
    for side, blob in entries:
        table += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    out.write_bytes(head + table + data)


ICO_SIZES = (16, 24, 32, 48, 256)


def main():
    w = lambda name, text: (BRAND / name).write_text(text, encoding="utf-8")
    for name in ("psytify-mark.svg", "psytify-mark-mono.svg", "psytify-mark-mono-small.svg", "psytify-wordmark-on-dark.svg"):
        if not (BRAND / name).exists():
            raise SystemExit(f"missing source {name}")
    w("psytify-mark-small.svg", mark_small_svg())
    w("psytify-wordmark.svg", wordmark_svg(False))
    icon, small = icon_svg(), icon_svg(small=True)
    w("psytify-icon.svg", icon)
    w("psytify-icon-small.svg", small)
    (ASSETS / "psytify.svg").write_text(icon, encoding="utf-8")
    scale = adaptive_scale()
    w("psytify-icon-foreground.svg", adaptive_fg_svg(scale))
    w("psytify-icon-monochrome.svg", adaptive_fg_svg(scale, mono=True))
    w("psytify-icon-background.svg", adaptive_bg_svg())
    print(f"adaptive foreground scale {scale}")
    icons = ASSETS / "icons"
    r = Rasterizer()
    r.add(icon, 256, icons / "psytify-256.png")
    r.add(icon, 512, icons / "psytify-512.png")
    parts = Path(r.tmp.name) / "ico"
    for side in ICO_SIZES:
        r.add(small if side <= 32 else icon, side, parts / f"{side}.png")
    r.run()
    ico([(side, (parts / f"{side}.png").read_bytes()) for side in ICO_SIZES], icons / "psytify.ico")
    print("wrote brand/*.svg, psytify.svg, icons/psytify.ico (" + "/".join(map(str, ICO_SIZES)) + "), psytify-256.png, psytify-512.png")
    return 0


if __name__ == "__main__":
    sys.exit(main())
