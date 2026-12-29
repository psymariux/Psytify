#!/usr/bin/env python3
"""The Psytify brand: Kaki, the persimmon in headphones (D-059). Draws the sources of the mark, from shapes alone:
no model, no generated picture, no third-party asset. The mascot (dj.py) is built from the same shapes.

    uv run --no-project --with skia-pathops --with fonttools --with uharfbuzz python design/tools/kaki.py

Writes under design/assets/brand/ (then run brand.py, launcher.py, ios_icon.py and `icons.py --mark-only`):

  psytify-mark.svg              the mark in three layers (headphones, fruit, crown), one colour, light on dark
  psytify-mark-mono.svg         the same three paths joined into one, currentColor
  psytify-mark-mono-small.svg   the 16 to 31 px drawing, one path, currentColor
  psytify-mark-color.svg        Kaki in full colour
  psytify-face.svg              Kaki's face and headphones without the fruit: the Android adaptive foreground
  psytify-icon.svg              the app icon: the tile is the fruit
  psytify-icon-small.svg        the app icon for 16 to 32 px
  psytify-icon-square.svg       the app icon with square corners, for iOS, which rounds it itself
  psytify-wordmark-on-dark.svg  mark + "Psytify" in Gabarito Black, a persimmon for the dot of the i

Every shape lives on a 128 canvas and every colour is one of design/src/identity/world.rs.
"""
import argparse
import sys
from pathlib import Path

import pathops
from pathops import LineCap, LineJoin, PathOp

REPO = Path(__file__).resolve().parents[2]
BRAND = REPO / "design" / "assets" / "brand"
FONT = REPO / "design" / "assets" / "fonts" / "Gabarito-Black.ttf"

# identity::world: Kaki (ground, shade, ink, deep, mark, glow, accent), Foglia (ground, accent), Rosa (ground),
# Sabbia (the planes' text and slab).
KAKI, SHADE, INK, DEEP = "#F87A3A", "#D0531B", "#1E0A03", "#4E1804"
URUSHI, GLOW, ACCENT = "#821B05", "#FF8C56", "#C84400"
LEAF, LEAF_DARK, ROSA = "#7CCA6B", "#39792A", "#F590A8"
LIGHT, DARK = "#F6EFE6", "#201713"  # the desktop's text by night and by day

K = 0.5522847498  # the cubic that draws a quarter circle
TILE_RADIUS = 29.0
TILE_LIP = 6.0


# ---------------------------------------------------------------- paths
def poly(*cmds):
    """A path from ('M', p), ('L', p), ('C', c1, c2, p) and ('Z',)."""
    path = pathops.Path()
    pen = path.getPen()
    open_ = False
    for cmd in cmds:
        if cmd[0] == "M":
            if open_:
                pen.endPath()
            pen.moveTo(cmd[1])
            open_ = True
        elif cmd[0] == "L":
            pen.lineTo(cmd[1])
        elif cmd[0] == "C":
            pen.curveTo(*cmd[1:])
        else:
            pen.closePath()
            open_ = False
    if open_:
        pen.endPath()
    return path


def ellipse(cx, cy, rx, ry=None):
    ry = ry or rx
    return poly(
        ("M", (cx + rx, cy)),
        ("C", (cx + rx, cy + ry * K), (cx + rx * K, cy + ry), (cx, cy + ry)),
        ("C", (cx - rx * K, cy + ry), (cx - rx, cy + ry * K), (cx - rx, cy)),
        ("C", (cx - rx, cy - ry * K), (cx - rx * K, cy - ry), (cx, cy - ry)),
        ("C", (cx + rx * K, cy - ry), (cx + rx, cy - ry * K), (cx + rx, cy)),
        ("Z",),
    )


def rrect(x, y, w, h, r):
    r = min(r, w / 2, h / 2)
    k = r * (1 - K)
    return poly(
        ("M", (x + r, y)), ("L", (x + w - r, y)),
        ("C", (x + w - k, y), (x + w, y + k), (x + w, y + r)),
        ("L", (x + w, y + h - r)),
        ("C", (x + w, y + h - k), (x + w - k, y + h), (x + w - r, y + h)),
        ("L", (x + r, y + h)),
        ("C", (x + k, y + h), (x, y + h - k), (x, y + h - r)),
        ("L", (x, y + r)),
        ("C", (x, y + k), (x + k, y), (x + r, y)),
        ("Z",),
    )


def stroke(path, width, cap=LineCap.ROUND_CAP):
    """The outline of a line of `width` along `path`, as a shape."""
    out = pathops.Path(path)
    out.stroke(width, cap, LineJoin.ROUND_JOIN, 4)
    out.convertConicsToQuads()
    out.simplify()
    return out


def U(first, *rest):
    for other in rest:
        first = pathops.op(first, other, PathOp.UNION)
    return first


def D(first, *rest):
    for other in rest:
        first = pathops.op(first, other, PathOp.DIFFERENCE)
    return first


def I(a, b):
    return pathops.op(a, b, PathOp.INTERSECTION)


class _Affine:
    def __init__(self, pen, matrix):
        self.pen, self.m = pen, matrix

    def _t(self, p):
        a, b, c, d, e, f = self.m
        return (a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f)

    def moveTo(self, p):
        self.pen.moveTo(self._t(p))

    def lineTo(self, p):
        self.pen.lineTo(self._t(p))

    def curveTo(self, *pts):
        self.pen.curveTo(*[self._t(p) for p in pts])

    def qCurveTo(self, *pts):
        self.pen.qCurveTo(*[None if p is None else self._t(p) for p in pts])

    def closePath(self):
        self.pen.closePath()

    def endPath(self):
        self.pen.endPath()


def transformed(path, matrix):
    out = pathops.Path()
    path.draw(_Affine(out.getPen(), matrix))
    return out


def moved(path, dx, dy, scale=1.0):
    return transformed(path, (scale, 0, 0, scale, dx, dy))


def _n(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


class _SvgPen:
    def __init__(self):
        self.out = []

    def _p(self, p):
        return f"{_n(p[0])} {_n(p[1])}"

    def moveTo(self, p):
        self.out.append("M" + self._p(p))

    def lineTo(self, p):
        self.out.append("L" + self._p(p))

    def curveTo(self, a, b, c):
        self.out.append(f"C{self._p(a)} {self._p(b)} {self._p(c)}")

    def qCurveTo(self, *pts):
        mid = lambda a, b: ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        if pts[-1] is None:  # a TrueType contour with no on-curve point: it starts between the last and the first
            start = mid(pts[-2], pts[0])
            self.moveTo(start)
            pts = (*pts[:-1], start)
        for i in range(len(pts) - 1):
            ctrl, end = pts[i], pts[i + 1]
            if i < len(pts) - 2:
                end = mid(ctrl, end)
            self.out.append(f"Q{self._p(ctrl)} {self._p(end)}")

    def closePath(self):
        self.out.append("Z")

    def endPath(self):
        pass


def data(path):
    """The path's `d`: absolute M, L, Q, C and Z only, which brand.py and Android read."""
    pen = _SvgPen()
    path.draw(pen)
    return "".join(pen.out)


def fill(path, colour, opacity=None):
    alpha = "" if opacity is None else f' fill-opacity="{opacity}"'
    return f'<path fill="{colour}"{alpha} d="{data(path)}"/>'


def svg(body, view="0 0 128 128"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">\n<title>Psytify</title>\n{body}\n</svg>\n'


# ---------------------------------------------------------------- the character
def fruit():
    """A fuyu persimmon from the front: wide, square shouldered, a small dimple on top, flat below."""
    return poly(
        ("M", (64, 45)),
        ("C", (74, 40), (101, 40), (107.5, 58)),
        ("C", (112.5, 72), (111.5, 93), (99, 102.5)),
        ("C", (89, 110), (73, 110.5), (64, 108)),
        ("C", (55, 110.5), (39, 110), (29, 102.5)),
        ("C", (16.5, 93), (15.5, 72), (20.5, 58)),
        ("C", (27, 40), (54, 40), (64, 45)),
        ("Z",),
    )


def crown(lobes=True):
    """The calyx: two broad sepals out, two round lobes down (or a plain edge), a stub of stem."""
    down = [
        ("C", (81, 53), (84, 58.5), (83, 63)),
        ("C", (82, 66.5), (77.5, 67.5), (74, 66)),
        ("C", (69, 63.5), (65.5, 59), (64, 55)),
        ("C", (62.5, 59), (59, 63.5), (54, 66)),
        ("C", (50.5, 67.5), (46, 66.5), (45, 63)),
        ("C", (44, 58.5), (47, 53), (52.5, 49)),
    ] if lobes else [("C", (70, 52), (58, 52), (52.5, 49))]
    leaves = poly(
        ("M", (64, 34.5)),
        ("C", (73, 31), (89, 31.5), (99, 41.5)),
        ("C", (100.5, 43.5), (99.5, 45.5), (97, 46)),
        ("C", (90, 49), (82, 50), (75.5, 49)),
        *down,
        ("C", (46, 50), (38, 49), (31, 46)),
        ("C", (28.5, 45.5), (27.5, 43.5), (29, 41.5)),
        ("C", (39, 31.5), (55, 31), (64, 34.5)),
        ("Z",),
    )
    stem = poly(
        ("M", (60, 36)), ("L", (60.8, 26.5)), ("C", (61, 24), (62.5, 23), (64.5, 23)),
        ("L", (67, 23.4)), ("C", (69, 23.8), (69.6, 25.5), (69.2, 27.5)), ("L", (67.8, 36)), ("Z",),
    )
    return U(leaves, stem)


def shine(top):
    """The light along the two broad sepals."""
    return I(D(top, moved(top, 0, 3.4)), rrect(0, 0, 128, 48.5, 0.1))


def arch(cx, cy, rx, ry, width):
    """The headband: the upper half of an ellipse."""
    line = poly(
        ("M", (cx - rx, cy)),
        ("C", (cx - rx, cy - ry * K), (cx - rx * K, cy - ry), (cx, cy - ry)),
        ("C", (cx + rx * K, cy - ry), (cx + rx, cy - ry * K), (cx + rx, cy)),
    )
    return stroke(line, width, LineCap.BUTT_CAP)


def band(width=10.5):
    return arch(64, 72, 48.5, 60, width)


def cups():
    return U(rrect(3.5, 59, 24, 42, 11.5), rrect(100.5, 59, 24, 42, 11.5))


def cushions():
    return U(rrect(21.5, 63, 10, 34, 5), rrect(96.5, 63, 10, 34, 5))


def cup_moat():
    return U(rrect(1, 56.5, 29, 47, 14), rrect(98, 56.5, 29, 47, 14))


def lid(cx, cy, r, width, side=0):
    """A closed, listening eye: a deep downward arc; with `side` -1 or 1, one lash winged at that corner."""
    out = stroke(poly(("M", (cx - r, cy - 1)), ("C", (cx - r * 0.55, cy + r * 0.92), (cx + r * 0.55, cy + r * 0.92), (cx + r, cy - 1))), width)
    if side:
        x = cx + side * r
        out = U(out, stroke(poly(("M", (x - side * 0.8, cy)), ("L", (x + side * r * 0.52, cy + r * 0.34))), width * 0.72))
    return out


def smile(cx, cy, r, width):
    return stroke(poly(("M", (cx - r, cy)), ("C", (cx - r * 0.55, cy + r * 0.9), (cx + r * 0.55, cy + r * 0.9), (cx + r, cy))), width)


def eyes():
    return U(lid(46, 75, 9.4, 5.4, -1), lid(82, 75, 9.4, 5.4, 1))


def mouth():
    return smile(64, 90.5, 6.4, 4.6)


def cheeks():
    return U(ellipse(37.5, 89, 6, 3.7), ellipse(90.5, 89, 6, 3.7))


def silhouette():
    return U(fruit(), crown(), band(), cups())


def headphones():
    """Band, cushions and lacquered cups, with the cups' lip."""
    return "".join([fill(cushions(), INK), fill(cups(), URUSHI), fill(D(cups(), moved(cups(), 0, -4)), DEEP)])


def character(face=None):
    """Kaki in full colour. `face` replaces the listening face (dj.py)."""
    body = fruit()
    top = crown()
    out = [
        fill(band(), URUSHI),
        fill(body, KAKI),
        fill(D(body, moved(body, 0, -5.5)), SHADE),
        fill(I(moved(top, 3.2, 2.6), body), SHADE),
        fill(top, LEAF_DARK),
        fill(shine(top), LEAF),
        face if face is not None else fill(eyes(), INK) + fill(mouth(), INK) + fill(cheeks(), ROSA),
        fill(I(moved(cups(), 4, 3), body), SHADE),
        headphones(),
    ]
    return "".join(out)


# ---------------------------------------------------------------- the mark
def mark_layers():
    """Headphones, fruit (with the face cut out) and crown: three shapes that do not touch, drawn in turn by the
    opening animation."""
    moat = cup_moat()
    top = crown()
    phones = U(D(band(), moat), cups())
    body = D(fruit(), moat, U(stroke(top, 7), top), eyes(), mouth())
    return [phones, body, D(top, moat)]


def mark_small():
    """16 to 31 px: a heavier band and cups, wider gaps, bolder lids, no mouth; the calyx is only its stalk, which
    is what stays legible at that size."""
    moat = U(rrect(-3, 52, 36, 56, 17), rrect(95, 52, 36, 56, 17))
    lids = U(lid(46, 75, 10.5, 10.5), lid(82, 75, 10.5, 10.5))
    phones = U(D(band(13), moat), rrect(0, 56, 28, 48, 13), rrect(100, 56, 28, 48, 13))
    stalk = rrect(58, 26, 12, 22, 5)
    return U(phones, D(fruit(), moat, lids), stalk)


# ---------------------------------------------------------------- the app icon and the adaptive foreground
def icon(small=False, radius=TILE_RADIUS):
    """The tile is the fruit: the crown on top, the headphones holding its sides, the listening face."""
    tile = rrect(0, 0, 128, 128, radius)
    if small:
        top = moved(crown(), -14, -22, 1.22)
        cup = U(rrect(-12, 56, 32, 52, 14), rrect(108, 56, 32, 52, 14))
        look = [fill(U(lid(45, 80, 12, 10.5), lid(83, 80, 12, 10.5)), INK)]
    else:
        top = moved(crown(), -9, -9.2, 1.14)
        cup = U(rrect(-12, 58, 30, 52, 14), rrect(110, 58, 30, 52, 14))
        look = [
            fill(U(lid(45.5, 82, 11, 6.8, -1), lid(82.5, 82, 11, 6.8, 1)), INK),
            fill(smile(64, 99.5, 7.5, 5.6), INK),
            fill(U(ellipse(35, 99, 7, 4.3), ellipse(93, 99, 7, 4.3)), ROSA),
        ]
    parts = [fill(tile, KAKI), fill(D(tile, moved(tile, 0, -TILE_LIP)), SHADE)]
    if not small:
        headband = arch(64, 80, 56.5, 71, 9)
        parts += [fill(I(moved(headband, 3, 2.5), tile), SHADE), fill(I(headband, tile), URUSHI)]
    parts += [fill(I(moved(top, 4, 3.2), tile), SHADE), fill(I(top, tile), LEAF_DARK)]
    if not small:
        parts.append(fill(I(moved(shine(crown()), -9, -9.2, 1.14), tile), LEAF))
    cushion = U(rrect(12, cup.bounds[1] + 5, 12, 42, 6), rrect(104, cup.bounds[1] + 5, 12, 42, 6))
    parts += look + [
        fill(I(moved(cup, 4, 3), tile), SHADE),
        fill(I(cushion, tile), INK),
        fill(I(cup, tile), URUSHI),
        fill(I(D(cup, moved(cup, 0, -5)), tile), DEEP),
    ]
    return "".join(parts)


def face():
    """The icon's drawing without its tile, the cups whole: what the Android launcher lays on a kaki ground."""
    top = crown()
    parts = [
        fill(band(), URUSHI),
        fill(moved(top, 3.2, 2.6), SHADE),
        fill(top, LEAF_DARK),
        fill(shine(top), LEAF),
        fill(eyes(), INK),
        fill(mouth(), INK),
        fill(cheeks(), ROSA),
        headphones(),
    ]
    return "".join(parts)


# ---------------------------------------------------------------- the wordmark
def shape(text, size, font_file=FONT):
    """`text` in Gabarito Black (or `font_file`) at `size` units per em, shaped with its kerning: each glyph's outline
    at its place on a baseline at y = 0, and the advance width."""
    import uharfbuzz as hb
    from fontTools.pens.recordingPen import DecomposingRecordingPen
    from fontTools.ttLib import TTFont

    font = hb.Font(hb.Face(hb.Blob.from_file_path(str(font_file))))
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(font, buf, {"kern": True, "liga": False})
    tt = TTFont(font_file)
    glyphs, names = tt.getGlyphSet(), tt.getGlyphOrder()
    k = size / tt["head"].unitsPerEm
    out, x = [], 0.0
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        path = pathops.Path()
        outline = DecomposingRecordingPen(glyphs)  # composite glyphs come apart into contours
        glyphs[names[info.codepoint]].draw(outline)
        outline.replay(_Affine(path.getPen(), (k, 0, 0, -k, (x + pos.x_offset) * k, -pos.y_offset * k)))
        out.append(path)
        x += pos.x_advance
    return out, x * k


def tittle(cx, cy, r):
    """A persimmon for the dot of the i: the fruit and, a gap above it, two leaves."""
    body = moved(fruit(), cx - 64 * r / 47, cy - 76 * r / 47, r / 47)
    leaves = moved(crown(lobes=False), cx - 64 * r / 40, cy - 47 * r / 40 - r * 0.62, r / 40)
    return U(D(body, stroke(leaves, r * 0.3)), leaves)


def wordmark():
    """The lockup, on a 240 tall canvas: the mark, then the word; returns the SVG and the word's crop."""
    height, pad, cap, baseline = 240.0, 22.0, 108.0, 172.0
    from fontTools.ttLib import TTFont

    tt = TTFont(FONT)
    size = cap * tt["head"].unitsPerEm / tt["OS/2"].sCapHeight
    glyphs, advance = shape("Psyt\u0131fy", size)
    # The mark: 1.46 units a grid unit, its middle level with the middle of the capitals.
    k = 1.46
    mark_x, mark_y = pad - 3.5 * k, (baseline - cap / 2) - 58.5 * k
    word_x = pad + 121 * k + 34
    word = [moved(g, word_x, baseline) for g in glyphs]
    stem = word[4].bounds  # the dotless i: left, top, right, bottom
    width_of_stem = stem[2] - stem[0]
    r = width_of_stem * 0.66
    dot = tittle((stem[0] + stem[2]) / 2, stem[1] - r * 1.34, r)
    letters = pathops.Path()
    for g in word:
        letters.addPath(g)
    right = word_x + advance
    width = round(right + pad, 1)
    mark = "".join(fill(moved(p, mark_x, mark_y, k), LIGHT) for p in mark_layers())
    # brand.rs and icons.py read the lockup by these two groups: the mark, then the letters and the tittle.
    group = '<g transform="translate(0 0) scale(1)">'
    body = f"{group}{mark}</g>\n{group}{fill(letters, LIGHT)}\n{fill(dot, GLOW)}</g>"
    lx, ly, lr, lb = letters.bounds
    top = min(dot.bounds[1], ly)
    crop = (int(lx - 3), int(top - 3), int(lr - lx + 7), int(lb - top + 7))
    return svg(body, f"0 0 {_n(width)} {_n(height)}"), crop


def main():
    parser = argparse.ArgumentParser(description="Draw the sources of the Psytify mark.")
    parser.add_argument("--out", type=Path, default=BRAND, help="where the SVGs are written (default: design/assets/brand)")
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    write = lambda name, text: (out / name).write_text(text, encoding="utf-8")
    layers = mark_layers()
    write("psytify-mark.svg", svg("\n".join(fill(p, LIGHT) for p in layers)))
    write("psytify-mark-mono.svg", svg(f'<path fill="currentColor" d="{"".join(data(p) for p in layers)}"/>'))
    write("psytify-mark-mono-small.svg", svg(fill(mark_small(), "currentColor")))
    write("psytify-mark-color.svg", svg(character()))
    write("psytify-face.svg", svg(face()))
    write("psytify-icon.svg", svg(icon()))
    write("psytify-icon-small.svg", svg(icon(small=True)))
    write("psytify-icon-square.svg", svg(icon(radius=0.01)))
    lockup, crop = wordmark()
    write("psytify-wordmark-on-dark.svg", lockup)
    print(f"wrote 9 SVGs to {out}; WORD_VIEW = {crop}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
