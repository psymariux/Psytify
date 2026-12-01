#!/usr/bin/env python3
"""Four logo directions for Psytify (A mascot, B op-art, C folded ribbon, D lava lamp).

Everything is exact geometry: strokes are expanded to filled paths (lines, circular arcs, round caps), all
subpaths clockwise so overlaps merge under nonzero fill. The wordmarks are hand-built letters, no font.
Writes design/assets/brand/directions/{A,B,C,D}/*.svg.   Usage: python3 -I design/tools/brand_directions.py
"""
import math
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "assets" / "brand" / "directions"


def f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


# ---------------------------------------------------------------- stroke engine
# ops: ("L", x0, y0, x1, y1) | ("A", cx, cy, r, a0, a1) (degrees, y down, a1 > a0 = clockwise) | ("D", cx, cy, k)
def pt(cx, cy, r, a):
    t = math.radians(a)
    return cx + r * math.cos(t), cy + r * math.sin(t)


def dot_d(x, y, r):
    return f"M{f(x - r)} {f(y)}a{f(r)} {f(r)} 0 1 1 {f(2 * r)} 0a{f(r)} {f(r)} 0 1 1 {f(-2 * r)} 0Z"


def poly_d(pts):
    area = sum(pts[i][0] * pts[(i + 1) % len(pts)][1] - pts[(i + 1) % len(pts)][0] * pts[i][1] for i in range(len(pts)))
    if area < 0:
        pts = pts[::-1]
    return "M" + "L".join(f"{f(x)} {f(y)}" for x, y in pts) + "Z"


def op_ends(op):
    if op[0] == "T":
        return [(op[1], op[2]), (op[1], op[3])]
    if op[0] == "L":
        return [(op[1], op[2]), (op[3], op[4])]
    if op[0] == "A":
        _, cx, cy, r, a0, a1 = op
        return [pt(cx, cy, r, a0), pt(cx, cy, r, a1)]
    return []


def stroke(ops, w, caps=True):
    """Filled outline of the stroked centre line."""
    h = w / 2
    out = []
    for op in ops:
        if op[0] == "L":
            _, x0, y0, x1, y1 = op
            dx, dy = x1 - x0, y1 - y0
            n = math.hypot(dx, dy)
            if n < 1e-9:
                continue
            nx, ny = -dy / n * h, dx / n * h
            out.append(poly_d([(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]))
        elif op[0] == "A":
            _, cx, cy, r, a0, a1 = op
            ro, ri = r + h, r - h
            big = 1 if a1 - a0 > 180 else 0
            ox0, oy0 = pt(cx, cy, ro, a0)
            ox1, oy1 = pt(cx, cy, ro, a1)
            d = f"M{f(ox0)} {f(oy0)}A{f(ro)} {f(ro)} 0 {big} 1 {f(ox1)} {f(oy1)}"
            if ri > 0.01:
                ix1, iy1 = pt(cx, cy, ri, a1)
                ix0, iy0 = pt(cx, cy, ri, a0)
                d += f"L{f(ix1)} {f(iy1)}A{f(ri)} {f(ri)} 0 {big} 0 {f(ix0)} {f(iy0)}Z"
            else:
                d += f"L{f(cx)} {f(cy)}Z"
            out.append(d)
        elif op[0] == "D":
            _, cx, cy, k = op
            out.append(dot_d(cx, cy, k * w))
        elif op[0] == "T":
            _, x, y0, y1 = op
            out.append(poly_d([(x - h, y0), (x + h, y0), (x + h, y1), (x, y1 - w * 0.55), (x - h, y1)]))
            if caps:
                out.append(dot_d(x, y0, h))
            continue
        if caps:
            for x, y in op_ends(op):
                out.append(dot_d(x, y, h))
    return "".join(out)


# ---------------------------------------------------------------- hand-built letters
class Style:
    def __init__(self, w, xh=64.0, gap=None, **kw):
        self.w = w
        self.xh = xh
        self.gap = w * 0.55 if gap is None else gap
        self.cap = xh * 1.42
        self.asc = xh * 1.42
        self.desc = xh * 0.34
        self.kw = kw


def letter(ch, sx, st):
    """Return (ops, right edge of the glyph box) for letter `ch` whose left stem centre is at x = sx.

    Baseline outer edge is y = 0, x-height outer edge is y = -xh.
    """
    w, xh = st.w, st.xh
    h = w / 2
    yb, yt = -h, -xh + h
    r = (xh - w) / 2
    ops = []
    if ch == "P":
        top = -st.cap + h
        rb = (st.cap * 0.60 - w) / 2
        lp = rb * 0.35
        ops += [("T", sx, top, 0) if "P" in st.kw.get("tails", "") else ("L", sx, top, sx, yb), ("L", sx, top, sx + lp, top), ("A", sx + lp, top + rb, rb, -90, 90),
                ("L", sx + lp, top + 2 * rb, sx, top + 2 * rb)]
        right = sx + lp + rb + h
    elif ch == "s":
        rs = (xh - w) / 4
        cx = sx + rs
        ops += [("A", cx, yt + rs, rs, -265, -20), ("A", cx, yb - rs, rs, -85, 160)]
        right = cx + rs + h
    elif ch == "y":
        ru = r * 0.86
        rx = sx + 2 * ru
        ydesc = st.desc
        rh = r * 0.8
        ytail = ydesc - h - rh  # centre of the hook arc
        ops += [("L", sx, yt, sx, yb - ru), ("A", sx + ru, yb - ru, ru, 0, 180)]
        if st.kw.get("drip"):
            dr = 0.6 * w
            ops += [("L", rx, yt, rx, ydesc - 2 * dr - 0.4 * w - h), ("D", rx, ydesc - dr, 0.6)]
        elif "y" in st.kw.get("tails", ""):
            ops += [("T", rx, yt, ydesc)]
        elif st.kw.get("curl"):
            ops += [("L", rx, yt, rx, ytail)]
            ops += st.kw["curl"](rx, ytail, rh, st)
        else:
            ops += [("L", rx, yt, rx, ytail), ("A", rx - rh, ytail, rh, 0, 125)]
        right = rx + h
    elif ch == "t":
        ytop = -xh * 1.34 + h
        rt = r * 0.8
        ops += [("L", sx, ytop, sx, yb - rt), ("A", sx + rt, yb - rt, rt, 55, 180), ("L", sx - r * 0.5, yt, sx + r * 1.0, yt)]
        right = sx + max(r * 1.0, rt * (1 + math.cos(math.radians(55)))) + h
    elif ch == "i":
        ops += [("T", sx, yt, 0) if "i" in st.kw.get("tails", "") else ("L", sx, yt, sx, yb)]
        dot = st.kw.get("idot")
        ops += dot(sx, -xh - w * 0.95, st) if dot else [("D", sx, -xh - w * 0.95, 0.62)]
        right = sx + h
    elif ch == "f":
        ytop = -st.asc + h
        rf = r * 0.85
        ops += [("T", sx, ytop + rf, 0) if "f" in st.kw.get("tails", "") else ("L", sx, ytop + rf, sx, yb), ("A", sx + rf, ytop + rf, rf, 180, 305), ("L", sx - r * 0.5, yt, sx + r * 0.95, yt)]
        right = sx + r * 0.95 + h
    else:
        raise ValueError(ch)
    return ops, right


def word(text, st, x0=0.0):
    ops, sx, right = [], x0 + st.w / 2, x0
    for ch in text:
        if ch in "tf":
            sx += max(0.0, (st.xh - st.w) / 2 * 0.5 - st.w / 2) + st.w * 0.3
        o, right = letter(ch, sx, st)
        ops += o
        sx = right + st.gap + st.w / 2
    return ops, right


def bbox_of(ops, w):
    xs, ys = [], []
    for op in ops:
        if op[0] == "D":
            xs += [op[1] - op[3] * w, op[1] + op[3] * w]
            ys += [op[2] - op[3] * w, op[2] + op[3] * w]
        else:
            for x, y in op_ends(op):
                xs.append(x)
                ys.append(y)
            if op[0] == "A":
                _, cx, cy, r, a0, a1 = op
                for a in range(int(a0), int(a1) + 1, 5):
                    x, y = pt(cx, cy, r, a)
                    xs.append(x)
                    ys.append(y)
    return min(xs) - w / 2, min(ys) - w / 2, max(xs) + w / 2, max(ys) + w / 2


def svg(view, body, defs=""):
    d = f"<defs>{defs}</defs>\n" if defs else ""
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">\n<title>Psytify</title>\n{d}{body}\n</svg>\n'


def lin(id_, x1, y1, x2, y2, stops):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<linearGradient id="{id_}" gradientUnits="userSpaceOnUse" x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}">{s}</linearGradient>'


def tile(fill_id, rx=29, size=128):
    return f'<rect width="{size}" height="{size}" rx="{rx}" fill="url(#{fill_id})"/>'


def lockup(mark_body, mark_defs, text_body, text_bbox, mark_scale=1.0, mark_box=128.0, gap=14.0, mark_dy=0.0):
    """Mark on the left (a mark_box square scaled), text on the right, vertically centred. Returns (view, body, defs)."""
    mx0 = 0.0
    tx0 = mark_box * mark_scale + gap
    x0, y0, x1, y1 = text_bbox
    mh = mark_box * mark_scale
    height = max(mh, (y1 - y0) + 8)
    my = (height - mh) / 2
    ty = height / 2 - (y0 + y1) / 2 + mark_dy
    width = tx0 + (x1 - x0) + 8
    body = (f'<g transform="translate(0 {f(my)}) scale({f(mark_scale)})">{mark_body}</g>\n'
            f'<g transform="translate({f(tx0 - x0)} {f(ty)})">{text_body}</g>')
    return f"0 0 {f(width)} {f(height)}", body, mark_defs


# ================================================================ A: Nastro, the ribbon creature
A_VIOLET, A_DEEP, A_PINK, A_INK, A_SUN = "#7B5CFF", "#5A3DE0", "#FF5CA8", "#1B1530", "#FFD43D"


A_LIGHT = "#A58BFF"


def a_creature(small=False):
    """Nastro, renewed: the ribbon P as a friendly creature. Head = bowl, ribbon body = stem, pink tail flicks like a tape end."""
    o = []
    if small:
        hx, hy, hr, sx, sw = 66, 46, 38, 41, 26
        stem = [("L", sx, 50, sx, 90)]
        tail = [("L", sx, 82, sx, 100), ("A", 55, 100, 14, 0, 180), ("L", 69, 100, 69, 94)]
        tw = 20
    else:
        hx, hy, hr, sx, sw = 64, 46, 34, 43, 26
        stem = [("L", sx, 50, sx, 92)]
        tail = [("L", sx, 84, sx, 100), ("A", 57, 100, 14, 0, 180), ("L", 71, 100, 71, 96)]
        tw = 18
    o.append(f'<path fill="{A_PINK}" d="{stroke(tail, tw)}"/>')
    o.append(f'<g fill="{A_DEEP}" transform="translate(2.5 4)"><circle cx="{hx}" cy="{hy}" r="{hr}"/><path d="{stroke(stem, sw)}"/></g>')
    o.append(f'<g fill="{A_VIOLET}"><circle cx="{hx}" cy="{hy}" r="{hr}"/><path d="{stroke(stem, sw)}"/></g>')
    if small:
        for ex in (hx - 14, hx + 14):
            o.append(f'<circle cx="{ex}" cy="{hy - 2}" r="13" fill="#fff"/><circle cx="{ex + 3}" cy="{hy - 4}" r="6.8" fill="{A_INK}"/>')
        return "\n".join(o)
    o.append(f'<path fill="{A_LIGHT}" d="{stroke([("A", hx, hy, hr - 7, 205, 250)], 5)}"/>')
    for ex in (hx - 12.5, hx + 12.5):
        o.append(f'<circle cx="{ex}" cy="{hy - 4}" r="11.5" fill="#fff"/>')
        o.append(f'<circle cx="{ex + 3.2}" cy="{hy - 6}" r="5.8" fill="{A_INK}"/>')
        o.append(f'<circle cx="{ex + 5}" cy="{hy - 8.2}" r="1.8" fill="#fff"/>')
    o.append(f'<path fill="{A_INK}" d="{stroke([("A", hx, hy + 9, 8, 25, 155)], 4)}"/>')
    o.append(f'<circle cx="{hx - 23}" cy="{hy + 7}" r="4.5" fill="{A_PINK}"/><circle cx="{hx + 23}" cy="{hy + 7}" r="4.5" fill="{A_PINK}"/>')
    return "\n".join(o)


def a_files():
    out = {}
    cre, cres = a_creature(), a_creature(small=True)
    out["mark.svg"] = svg("0 0 128 128", f'<g transform="translate(-1 -3)">{cre}</g>')
    out["mark-small.svg"] = svg("0 0 128 128", f'<g transform="translate(-2 -3)">{cres}</g>')
    bg = lin("bg", 0, 0, 128, 128, [(0, "#FFE866"), (1, "#FFB82E")])
    t = lambda body, sc, cx, cy: f'<g transform="translate({f(64 - cx * sc)} {f(64 - cy * sc)}) scale({sc})">{body}</g>'
    out["icon.svg"] = svg("0 0 128 128", tile("bg") + t(cre, 0.74, 65, 67.5), bg)
    out["icon-small.svg"] = svg("0 0 128 128", tile("bg") + t(cres, 0.8, 66, 66), bg)
    # wordmark: hand-built letters; the i-dot is a pink eye-dot, the y tail curls like the ribbon
    acc, curls = [], []

    def idot(x, y, st):
        acc.append(("D", x, y, 0.66))
        return []

    def curl(rx, ytail, rh, st):
        acc.append(("A", rx - rh, ytail, rh, 0, 125))
        return []

    st = Style(12.5, idot=idot, curl=curl)
    ops, _ = word("Psytify", st)
    bb = bbox_of(ops + acc + curls, st.w)
    for name, ink in (("wordmark-dark.svg", "#FFFFFF"), ("wordmark-light.svg", A_INK)):
        body = f'<path fill="{ink}" d="{stroke(ops, st.w)}"/><path fill="{A_PINK}" d="{stroke(acc, st.w)}"/>'
        view, b, d = lockup(cre, "", body, bb, mark_scale=0.9, gap=6, mark_dy=0)
        out[name] = svg(view, b)
    return out


# ================================================================ B: op-art vortex P
B_COLORS = ["#FF3D9A", "#FF8A3D", "#FFD23D", "#3DE0C2", "#5B35F5"]
B_BG = ("#1D0B4B", "#0B0420")


def b_silhouette(k, ax, ay, hx=64, hy=46, hr=34, sx=44, sw=28, sy1=108):
    """The P blob (round head + capsule stem) scaled by k about (ax, ay)."""
    X = lambda x: ax + (x - ax) * k
    Y = lambda y: ay + (y - ay) * k
    return dot_d(X(hx), Y(hy), hr * k) + stroke([("L", X(sx), Y(hy), X(sx), Y(sy1 - sw / 2))], sw * k)


def b_vortex(steps, anchor=(68, 56), ks=(1, .8, .6, .42, .26), colors=None, sy1=108):
    colors = colors or B_COLORS
    return "".join(f'<path fill="{c}" d="{b_silhouette(k, *anchor, sy1=sy1)}"/>' for k, c in zip(ks[:steps], colors))


def b_core(glint=True):
    s = b_vortex(5, (68, 54), (1, .78, .58, .4, .24))
    if glint:
        s += '<circle cx="74" cy="48.5" r="3.2" fill="#FFFFFF"/>'
    return s


def b_core_small():
    return b_vortex(3, (68, 54), (1, .6, .3), colors=[B_COLORS[0], B_COLORS[2], B_COLORS[4]])


def b_files():
    out = {}
    tr = 'transform="translate(0 4)"'
    out["mark.svg"] = svg("0 0 128 128", f"<g {tr}>{b_core()}</g>")
    out["mark-small.svg"] = svg("0 0 128 128", f"<g {tr}>{b_core_small()}</g>")
    bg = lin("bg", 0, 0, 128, 128, [(0, B_BG[0]), (1, B_BG[1])])
    sc = 0.72
    place = f'transform="translate({f(64 - 64 * sc)} {f(64 - 60 * sc)}) scale({sc})"'
    out["icon.svg"] = svg("0 0 128 128", tile("bg") + f"<g {place}>{b_core()}</g>", bg)
    sc2 = 0.82
    place2 = f'transform="translate({f(64 - 64 * sc2)} {f(64 - 60 * sc2)}) scale({sc2})"'
    out["icon-small.svg"] = svg("0 0 128 128", tile("bg") + f"<g {place2}>{b_core_small()}</g>", bg)
    st = Style(19, xh=66)
    ops, _ = word("Psytify", st)
    bb = bbox_of(ops, st.w)
    levels = [(1.0, B_COLORS[0]), (0.72, B_COLORS[1]), (0.46, B_COLORS[2]), (0.22, B_COLORS[3])]
    body = "".join(f'<path fill="{c}" d="{stroke(ops, st.w * k)}"/>' for k, c in levels)
    view, b, d = lockup(f"<g {tr}>{b_core()}</g>", "", body, bb, mark_scale=0.9, gap=8)
    out["wordmark-dark.svg"] = svg(view, b)
    out["wordmark-light.svg"] = out["wordmark-dark.svg"]
    return out


# ================================================================ C: folded ribbon sticker
C_FRONT, C_BOWL, C_BOWL_LOW, C_SHADE, C_HI = "#FF5CA8", "#FF86BE", "#E8458F", "#B82A78", "#FFC6E0"
C_STICK, C_DROP = "#FFFFFF", "#2A1380"
C_BG = ("#7B5CFF", "#3B1FC4")


def poly(pts, fill):
    return f'<path fill="{fill}" d="{poly_d(pts)}"/>'


def c_geo():
    return dict(x0=27, x1=49, sx=38, top=19, bot=122, ty=30, cx=62, cy=58, rb=28, by=86, wr=22)


def c_ribbon(detail=True):
    """A ribbon folded into a P: stem, mitred corner, arc that turns from light to dark, end crossing over the stem."""
    g = c_geo()
    x0, x1, top, bot, cx, cy, rb, by, wr = g["x0"], g["x1"], g["top"], g["bot"], g["cx"], g["cy"], g["rb"], g["by"], g["wr"]
    o = []
    o.append(poly([(x0, top), (x1, top), (x1, bot), ((x0 + x1) / 2, bot - 12), (x0, bot)], C_FRONT))
    o.append(poly([(x0, top), (cx, top), (cx, top + wr), (x1, top + wr)], C_BOWL))
    o.append(f'<path fill="{C_BOWL}" d="{stroke([("A", cx, cy, rb, -90, 0)], wr, caps=False)}"/>')
    o.append(f'<path fill="{C_BOWL_LOW}" d="{stroke([("A", cx, cy, rb, 0, 90)], wr, caps=False)}"/>')
    if detail:
        o.append(poly([(x0, by + wr / 2), (x1, by + wr / 2), (x1, by + wr / 2 + 9), (x0, by + wr / 2 + 9)], C_SHADE))
    o.append(poly([(cx, by - wr / 2), (cx, by + wr / 2), (x0, by + wr / 2), (x0, by - wr / 2)], C_BOWL_LOW))
    if detail:
        o.append(poly([(x0, by - wr / 2), (cx, by - wr / 2), (cx, by - wr / 2 + 3), (x0, by - wr / 2 + 3)], "#F36AA9"))
        o.append(poly([(x0, top), (cx, top), (cx, top + 3.5), (x0, top + 3.5)], C_HI))
        o.append(f'<path fill="{C_HI}" d="{stroke([("A", cx, cy, rb + 8, -90, -15)], 3, caps=False)}"/>')
    return "\n".join(o)


def mink_rect(x0, y0, x1, y1, e):
    return (poly_d([(x0 - e, y0), (x1 + e, y0), (x1 + e, y1), (x0 - e, y1)]) + poly_d([(x0, y0 - e), (x1, y0 - e), (x1, y1 + e), (x0, y1 + e)])
            + "".join(dot_d(x, y, e) for x in (x0, x1) for y in (y0, y1)))


def c_sticker(ext=7):
    g = c_geo()
    x0, x1, top, bot, cx, cy, rb, by, wr = g["x0"], g["x1"], g["top"], g["bot"], g["cx"], g["cy"], g["rb"], g["by"], g["wr"]
    return (mink_rect(x0, top, x1, bot, ext) + mink_rect(x0, top, cx, top + wr, ext) + mink_rect(x0, by - wr / 2, cx, by + wr / 2, ext)
            + stroke([("A", cx, cy, rb, -90, 90)], wr + 2 * ext, caps=False))


def c_mark(detail=True, shadow=True):
    s = ""
    if shadow:
        s += f'<path fill="{C_DROP}" transform="translate(3 4)" d="{c_sticker()}"/>'
    s += f'<path fill="{C_STICK}" d="{c_sticker()}"/>'
    return s + c_ribbon(detail)


def c_files():
    out = {}
    place = lambda sc, cx=61, cy=70: f'transform="translate({f(64 - cx * sc)} {f(64 - cy * sc)}) scale({sc})"'
    out["mark.svg"] = svg("0 0 128 128", f'<g transform="translate(-2 -4)">{c_mark()}</g>')
    out["mark-small.svg"] = svg("0 0 128 128", f'<g transform="translate(-2 -4)">{c_mark(False, False)}</g>')
    bg = lin("bg", 0, 0, 128, 128, [(0, C_BG[0]), (1, C_BG[1])])
    out["icon.svg"] = svg("0 0 128 128", tile("bg") + f"<g {place(0.66)}>{c_mark()}</g>", bg)
    out["icon-small.svg"] = svg("0 0 128 128", tile("bg") + f"<g {place(0.74)}>{c_mark(False, False)}</g>", bg)
    st = Style(19, xh=66, tails="Piyf")
    ops, _ = word("Psytify", st)
    bb = bbox_of(ops, st.w)
    bx0, by0, bx1, by1 = bb
    mark = f'<g transform="translate(-2 -4)">{c_mark()}</g>'
    for name, edge, shadow, ink in (("wordmark-dark.svg", "#FFFFFF", C_DROP, C_FRONT), ("wordmark-light.svg", "#1B1530", "#FFB3D6", C_FRONT)):
        body = (f'<path fill="{shadow}" transform="translate(3 4)" d="{stroke(ops, st.w + 13)}"/>'
                f'<path fill="{edge}" d="{stroke(ops, st.w + 13)}"/>'
                f'<path fill="{ink}" d="{stroke(ops, st.w)}"/>')
        view, b, d = lockup(mark, "", body, (bx0 - 7, by0 - 7, bx1 + 9, by1 + 7), mark_scale=0.95, gap=2)
        out[name] = svg(view, b)
    return out


# ================================================================ D: lava-lamp P
D_STOPS = [(0, "#FFB02E"), (0.45, "#FF4F7B"), (1, "#9B3DFF")]
D_BG = ("#1B0B3F", "#0A0420")
D_BLOB = ("M32.5 56C31.5 74 34 84 32 96C30 106 36 116 47 116C59 116 66 106 63 96C61 88 59 84 60 76L60 56Z")
D_HOLE = "M72 33C82 33 88 40 87 49C86 58 78 62 71 59C64 56 60 50 62 43C64 36 67 33 72 33Z"


D_SMALL_STEM = "M28 50L28 100C28 110 36 117 45 117C54 117 62 110 62 100L62 50Z"
D_SMALL_HOLE = dot_d(73, 46, 13.5)


def d_mark(small=False, fill="url(#lava)", gloss=True, bubbles=True):
    """A fat P that looks poured: a round head, a bulging stem, a gooey join, a teardrop counter and rising bubbles.

    `small` is the 16 to 32 px drawing: a bolder head, a bigger round counter, a plain stem, no bubbles, no gloss.
    """
    g = fill
    if small:
        head = f"{dot_d(66, 46, 38)}{D_SMALL_HOLE}"
        return (f'<path fill="{g}" fill-rule="evenodd" d="{head}"/><path fill="{g}" d="{D_SMALL_STEM}"/>'
                f'<path fill="{g}" d="M56 80L56 100L62 100C62 90 66 82 76 80.5L76 78Z"/>')
    head = f'{dot_d(66, 46, 35)}{D_HOLE}'
    o = [f'<path fill="{g}" fill-rule="evenodd" d="{head}"/>', f'<path fill="{g}" d="{D_BLOB}"/>']
    o.append(f'<path fill="{g}" d="M56 76L56 98L60 98C60 88 64 80.5 74 79.5L74 76Z"/>')
    if bubbles:
        o.append(f'<circle cx="98" cy="100" r="8" fill="{g}"/><circle cx="86" cy="114" r="4.5" fill="{g}"/><circle cx="104" cy="82" r="3.2" fill="{g}"/>')
    if gloss:
        o.append('<path fill="#FFFFFF" fill-opacity="0.3" d="M42 38C42 27 52 20 62 20C54 25 49 31 48 40C47 46 44 48 42 38Z"/>')
        o.append('<circle cx="38" cy="102" r="3.5" fill="#FFFFFF" fill-opacity="0.3"/>')
    return "\n".join(o)


def d_defs(x1=0, y1=8, x2=0, y2=120):
    return lin("lava", x1, y1, x2, y2, D_STOPS)


def d_files():
    out = {}
    out["mark.svg"] = svg("0 0 128 128", d_mark(), d_defs())
    out["mark-small.svg"] = svg("0 0 128 128", d_mark(True), d_defs())
    bg = lin("bg", 0, 0, 128, 128, [(0, D_BG[0]), (1, D_BG[1])])
    sc = 0.7
    pl = f'transform="translate({f(64 - 66 * sc)} {f(64 - 64 * sc)}) scale({sc})"'
    defs = bg + lin("lava", 0, 8, 0, 120, D_STOPS)
    out["icon.svg"] = svg("0 0 128 128", tile("bg") + f"<g {pl}>{d_mark()}</g>", defs)
    sc = 0.8
    pl = f'transform="translate({f(64 - 66 * sc)} {f(64 - 64 * sc)}) scale({sc})"'
    out["icon-small.svg"] = svg("0 0 128 128", tile("bg") + f"<g {pl}>{d_mark(True)}</g>", defs)
    bub = []

    def idot(x, y, st):
        bub.extend([("D", x, y, 0.7), ("D", x + 17, y - 22, 0.22), ("D", x + 4, y - 40, 0.13)])
        return []

    st = Style(16, xh=70, idot=idot)
    ops, _ = word("Psytify", st)
    ops += bub
    bb = bbox_of(ops, st.w)
    for name in ("wordmark-dark.svg", "wordmark-light.svg"):
        gid = lin("lava-w", bb[0], 0, bb[2], 0, [(0, "#FFB02E"), (0.5, "#FF4F7B"), (1, "#8B2CFF")])
        body = f'<path fill="url(#lava-w)" d="{stroke(ops, st.w)}"/>'
        view, b, d = lockup(d_mark(), d_defs(), body, bb, mark_scale=0.95, gap=8)
        out[name] = svg(view, b, d_defs() + gid.replace(f'x1="{f(bb[0])}"', f'x1="{f(bb[0])}"'))
    return out


def main() -> int:
    for key, fn in (("A", a_files), ("B", b_files), ("C", c_files), ("D", d_files)):
        d = OUT / key
        d.mkdir(parents=True, exist_ok=True)
        for name, text in fn().items():
            (d / name).write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
