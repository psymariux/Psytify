#!/usr/bin/env python3
"""The README banner (docs/assets/banner.svg): the name on a porcelain slab, and a sleeve with its record, Kaki
printed on it (D-057, D-059). Every letter is outlined, so it is drawn in the brand's faces wherever it is shown.

    uv run --no-project --with skia-pathops --with fonttools --with uharfbuzz --with pillow --with numpy python design/tools/banner.py
"""
import argparse
import sys
from pathlib import Path

import pathops

import dj
import kaki

OUT = kaki.REPO / "docs/assets/banner.svg"
FONTS = kaki.REPO / "design/assets/fonts"
# The day planes of identity::world, and the record's groove.
PORCELAIN, SLAB, RAISED, LIP, SHADOW = "#EAE6DE", "#FEFDFA", "#F5F0EA", "#D9D1C7", "#D6CEC3"
SOFT, GROOVE = "#66584C", "#3B2A22"
TAGLINE = "A fast, lightweight music player for desktop and Android, written in Rust."


def words(text, size, x, baseline, font="Geist-Medium.ttf"):
    """`text` outlined with its left end at `x`, and its width."""
    glyphs, width = kaki.shape(text, size, FONTS / font)
    path = pathops.Path()
    for glyph in glyphs:
        path.addPath(kaki.moved(glyph, x, baseline))
    return path, width


def title(x, baseline, cap):
    """The word of the wordmark at a capital height of `cap`: the letters, and the persimmon on the i."""
    from fontTools.ttLib import TTFont

    tt = TTFont(kaki.FONT)
    size = cap * tt["head"].unitsPerEm / tt["OS/2"].sCapHeight
    glyphs, _ = kaki.shape("Psyt\u0131fy", size)
    word = [kaki.moved(g, x, baseline) for g in glyphs]
    left, top, right, _ = word[4].bounds
    r = (right - left) * 0.66
    letters = pathops.Path()
    for g in word:
        letters.addPath(g)
    return letters, kaki.tittle((left + right) / 2, top - r * 1.34, r)


def lacquer(shape, fill, lip, dx=8, dy=6, depth=5):
    """A thing on the table: its hard shadow, itself, its lower lip."""
    return "".join([
        kaki.fill(kaki.moved(shape, dx, dy), SHADOW),
        kaki.fill(shape, fill),
        kaki.fill(kaki.D(shape, kaki.moved(shape, 0, -depth)), lip),
    ])


def record(cx, cy, r):
    disc = kaki.ellipse(cx, cy, r)
    rings = [kaki.D(kaki.ellipse(cx, cy, r * k + 0.8), kaki.ellipse(cx, cy, r * k - 0.8)) for k in (0.93, 0.82, 0.71, 0.6)]
    return "".join([
        kaki.fill(kaki.moved(disc, 7, 5), SHADOW),
        kaki.fill(disc, kaki.INK),
        *(kaki.fill(ring, GROOVE) for ring in rings),
        kaki.fill(kaki.ellipse(cx, cy, r * 0.4), kaki.KAKI),
        kaki.fill(kaki.ellipse(cx, cy, 6), SLAB),
    ])


def banner():
    parts = ['<rect width="1280" height="320" fill="%s"/>' % PORCELAIN]
    parts.append(lacquer(kaki.rrect(20, 18, 1232, 278, 22), SLAB, LIP))
    letters, dot = title(68, 156, 96)
    parts += [kaki.fill(letters, kaki.DARK), kaki.fill(dot, kaki.ACCENT)]
    tagline, _ = words(TAGLINE, 19, 72, 222)
    parts.append(kaki.fill(tagline, SOFT))
    x = 72
    for name in ("Linux", "Windows", "Android"):
        label, width = words(name, 15, x + 16, 264, "Geist-SemiBold.ttf")
        key = kaki.rrect(x, 242, width + 32, 34, 14)
        parts += [kaki.fill(key, RAISED), kaki.fill(kaki.D(key, kaki.moved(key, 0, -3)), LIP), kaki.fill(label, kaki.DARK)]
        x += width + 32 + 12
    parts.append(record(1118, 154, 108))
    sleeve = kaki.rrect(868, 40, 228, 228, 4)
    parts.append(lacquer(sleeve, kaki.KAKI, kaki.SHADE, 9, 7, 4))
    inner = dj.drawing(dj.listening)
    view = inner.split('viewBox="', 1)[1].split('"', 1)[0]
    body = inner.split("</title>", 1)[1].rsplit("</svg>", 1)[0].strip()
    parts.append(f'<svg x="868" y="40" width="228" height="228" viewBox="{view}">{body}</svg>')
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="320" viewBox="0 0 1280 320" role="img" '
        f'aria-label="Psytify: {TAGLINE[0].lower() + TAGLINE[1:]}">\n<title>Psytify</title>\n' + "\n".join(parts) + "\n</svg>\n"
    )


def main():
    parser = argparse.ArgumentParser(description="Draw the README banner.")
    parser.add_argument("--out", type=Path, default=OUT, help="where the SVG is written (default: docs/assets/banner.svg)")
    out = parser.parse_args().out
    out.write_text(banner(), encoding="utf-8")
    print(f"wrote {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
