#!/usr/bin/env python3
"""Psytify brand: Kaki, the persimmon in headphones (D-059).

The drawings come from design/tools/kaki.py, their source of truth; this tool reads them (it never rewrites them):

  design/assets/brand/psytify-mark.svg              the mark in three layers (headphones, fruit, crown), light on dark
  design/assets/brand/psytify-mark-mono.svg         the same silhouette as one path, currentColor
  design/assets/brand/psytify-mark-mono-small.svg   the dedicated 16 to 31 px drawing, one path, currentColor
  design/assets/brand/psytify-face.svg              Kaki's face and headphones in colour, without the fruit
  design/assets/brand/psytify-icon.svg, -small.svg  the app icon: the tile is the fruit
  design/assets/brand/psytify-wordmark-on-dark.svg  mark + "Psytify" in Gabarito Black, on dark

From them it writes the derived files:

  design/assets/brand/psytify-mark-small.svg, psytify-wordmark.svg (ink, for light backgrounds),
  psytify-icon-{foreground,background,monochrome}.svg (Android, 108 x 108), design/assets/psytify.svg (the desktop app
  icon) and design/assets/icons/{psytify.ico, psytify-256.png, psytify-512.png, tray/psytify-*.png}.

The Android launcher files come from design/tools/launcher.py, which imports this module. Colours are those of
design/src/identity/world.rs (docs/design/PSYTIFY_DESIGN_CONSTITUTION.md section 3).

Usage: python3 -I design/tools/brand.py
Needs a rasteriser: rsvg-convert, or Node with Playwright (design/tools/rasterize.js).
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

# identity::world: Kaki's ground, glow and accent, and the desktop's text by night and by day.
GROUND = "#F87A3A"  # the Android adaptive background
TEXT = "#F6EFE6"  # the mark on dark
INK = "#201713"  # the mark and the wordmark on light
TITTLE, TITTLE_DAY = "#FF8C56", "#C84400"  # the persimmon on the "i" of the wordmark

SAFE_RADIUS = 32.6  # Android adaptive: 66 dp safe circle is radius 33, keep a little under
TRAY_SIZES = (16, 20, 22, 24, 32, 40, 48, 64)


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
    name = "psytify-icon-small.svg" if small else "psytify-icon.svg"
    return (BRAND / name).read_text(encoding="utf-8")


def inner(name):
    """The drawing inside a source SVG, without its root and title."""
    text = (BRAND / name).read_text(encoding="utf-8")
    return text.split("</title>", 1)[1].rsplit("</svg>", 1)[0].strip()


def fit(paths, centre=(54.0, 54.0)):
    """The box of `paths` and the largest scale that keeps their every point inside the 66 dp safe circle of an
    Android adaptive layer, with that box centred."""
    boxes = [bbox(d) for d in paths]
    box = (min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes))
    lo, hi = 0.3, 1.5
    for _ in range(30):
        mid = (lo + hi) / 2
        if max(max_radius(d, mid, box, centre, centre) for d in paths) <= SAFE_RADIUS:
            lo = mid
        else:
            hi = mid
    return box, math.floor(lo * 1000) / 1000


def adaptive_fg_svg(mono=False):
    """The launcher's foreground: the face and headphones in colour (the kaki ground is the fruit); for the themed
    icon, the mono mark."""
    if mono:
        box, scale = fit([mark_mono()])
        body = path(mark_mono(), TEXT)
    else:
        box, scale = fit(read_paths("psytify-face.svg"))
        body = inner("psytify-face.svg")
    return svg("0 0 108 108", f'<g {place(box, (54.0, 54.0), scale)}>{body}</g>')


def adaptive_bg_svg():
    return svg("0 0 108 108", f'<rect width="108" height="108" fill="{GROUND}"/>')


def wordmark_svg(on_dark):
    """The wordmark: on dark it is the source file; for light backgrounds, in ink with the day accent on the i."""
    text = (BRAND / "psytify-wordmark-on-dark.svg").read_text(encoding="utf-8")
    if on_dark:
        return text
    return text.replace(f'fill="{TEXT}"', f'fill="{INK}"').replace(f'fill="{TITTLE}"', f'fill="{TITTLE_DAY}"')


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
                subprocess.run(["rsvg-convert", "-w", str(j["size"]), "-h", str(j["size"]), j["svg"], "-o", j["out"]], check=True, timeout=60)
        else:
            manifest = Path(self.tmp.name) / "jobs.json"
            manifest.write_text(json.dumps(self.jobs))
            subprocess.run(["node", str(TOOLS / "rasterize.js"), str(manifest)], check=True, timeout=300)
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
    sources = ("psytify-mark.svg", "psytify-mark-mono.svg", "psytify-mark-mono-small.svg", "psytify-face.svg",
               "psytify-icon.svg", "psytify-icon-small.svg", "psytify-wordmark-on-dark.svg")
    for name in sources:
        if not (BRAND / name).exists():
            raise SystemExit(f"missing source {name}: run design/tools/kaki.py first")
    w("psytify-mark-small.svg", mark_small_svg())
    w("psytify-wordmark.svg", wordmark_svg(False))
    icon, small = icon_svg(), icon_svg(small=True)
    (ASSETS / "psytify.svg").write_text(icon, encoding="utf-8")
    w("psytify-icon-foreground.svg", adaptive_fg_svg())
    w("psytify-icon-monochrome.svg", adaptive_fg_svg(mono=True))
    w("psytify-icon-background.svg", adaptive_bg_svg())
    icons = ASSETS / "icons"
    r = Rasterizer()
    r.add(icon, 256, icons / "psytify-256.png")
    r.add(icon, 512, icons / "psytify-512.png")
    for side in TRAY_SIZES:
        r.add(small if side < 32 else icon, side, icons / "tray" / f"psytify-{side}.png")
    parts = Path(r.tmp.name) / "ico"
    for side in ICO_SIZES:
        r.add(small if side <= 32 else icon, side, parts / f"{side}.png")
    r.run()
    ico([(side, (parts / f"{side}.png").read_bytes()) for side in ICO_SIZES], icons / "psytify.ico")
    print("wrote brand/*.svg, psytify.svg, icons/psytify.ico (" + "/".join(map(str, ICO_SIZES)) + "), psytify-256.png, "
          "psytify-512.png and tray/ (" + "/".join(map(str, TRAY_SIZES)) + ")")
    return 0


if __name__ == "__main__":
    sys.exit(main())
