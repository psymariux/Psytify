#!/usr/bin/env python3
"""The Psytify DJ: Kaki, the persimmon in headphones (D-059), as a character with hands and feet.

Drawn from the shapes of kaki.py alone, flat lacquer under one hard shadow: no model, no generated picture, no
third-party asset. Writes design/assets/brand/psytify-dj-{listening,speaking,icon}.png and the Android drawable:

    uv run --no-project --with skia-pathops --with pillow --with numpy python design/tools/dj.py
"""
import argparse
import math
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
import pathops
from PIL import Image

import kaki

ANDROID = kaki.REPO / "android-app/app/src/main/res/drawable/psytify_dj_icon.png"
# `primary_container` of design/src/identity/scheme.rs, the ground of the icon.
GROUND = (0x4A, 0x28, 0x1B, 255)
# identity::world, the day lip: the head of the microphone.
LIP = "#D9D1C7"
RIM = 2.6  # the edge round the character, in grid units
# The square of the drawing, in the mark's grid units, with room for the paws, the notes and the shadow.
VIEW = (-22.0, -22.0, 176.0, 176.0)


def mitten(x, y, thumb):
    """A paw: a round mitten with a thumb pointing at `thumb` degrees (0 to the right, -90 up)."""
    a = math.radians(thumb)
    return kaki.U(kaki.ellipse(x, y, 9.6, 9.6), kaki.ellipse(x + 8.4 * math.cos(a), y + 8.4 * math.sin(a), 4.6, 4.6))


def paw(shape, cups=None):
    """A mitten in the fruit's colour: its hard shadow on the fruit and on the `cups`, then itself with its lip."""
    cups = kaki.cups() if cups is None else cups
    cast = kaki.moved(shape, 3, 2.6)
    return "".join([
        kaki.fill(kaki.I(cast, kaki.fruit()), kaki.SHADE),
        kaki.fill(kaki.I(cast, cups), kaki.DEEP),
        kaki.fill(shape, kaki.KAKI),
        kaki.fill(kaki.D(shape, kaki.moved(shape, 0, -3.4)), kaki.SHADE),
    ])


def feet():
    return kaki.U(kaki.ellipse(45, 111.5, 12.5, 7.5), kaki.ellipse(83, 111.5, 12.5, 7.5))


def note(x, y, scale, beamed=False):
    """A quaver, or a beamed pair, its first head at (x, y)."""
    def one(dx):
        head = kaki.transformed(kaki.ellipse(0, 0, 5.2, 3.9), (math.cos(-0.35), math.sin(-0.35), -math.sin(-0.35), math.cos(-0.35), dx, 0))
        stem = kaki.rrect(dx + 3.4, -18, 2.4, 18.4, 1.2)
        return kaki.U(head, stem)
    shape = one(0)
    if beamed:
        shape = kaki.U(shape, one(15), kaki.poly(("M", (3.4, -19)), ("L", (20.8, -22)), ("L", (20.8, -15.5)), ("L", (3.4, -12.5)), ("Z",)))
    else:
        flag = kaki.poly(("M", (5, -18)), ("C", (9, -13), (15, -12), (12.5, -4)), ("C", (13, -9.5), (9, -11), (5, -11)), ("Z",))
        shape = kaki.U(shape, flag)
    return kaki.moved(shape, x, y, scale)


def open_mouth():
    return kaki.poly(("M", (55.5, 88)), ("L", (72.5, 88)), ("C", (73, 97), (69, 101.5), (64, 101.5)), ("C", (59, 101.5), (55, 97), (55.5, 88)), ("Z",))


def listening():
    """Eyes shut, both paws on the cups, a little to one side: the song is good."""
    hands = [mitten(12, 96, -55), mitten(116, 96, -125)]
    silhouette = kaki.U(kaki.silhouette(), feet(), *hands)
    notes = kaki.U(note(126, 26, 1.0), note(-10, 40, 0.82, beamed=True))
    body = [kaki.fill(feet(), kaki.SHADE), kaki.character(), *(paw(hand) for hand in hands)]
    return silhouette, "".join(body), notes, -5.0


def speaking():
    """The mic in one paw, the other waving, the mouth open: only while the voice really plays."""
    wave = mitten(132, 66, -150)
    swish = kaki.U(*(
        kaki.stroke(kaki.poly(("M", a), ("C", b, c, d)), 3.2)
        for a, b, c, d in [((140, 50), (145, 54), (148, 60), (148, 66)), ((135, 79), (140, 79), (144, 77), (146, 74))]
    ))
    hold = mitten(36, 114, -20)
    mic_head = kaki.ellipse(47, 98.5, 9.2, 9.2)
    handle = kaki.stroke(kaki.poly(("M", (43, 104.5)), ("L", (35, 117))), 7)
    face = "".join([
        kaki.fill(kaki.eyes(), kaki.INK),
        kaki.fill(open_mouth(), kaki.INK),
        kaki.fill(kaki.I(kaki.ellipse(64, 101, 6.5, 4.6), open_mouth()), kaki.ROSA),
        kaki.fill(kaki.cheeks(), kaki.ROSA),
    ])
    grille = [kaki.rrect(36, y, 22, 1.5, 0.7) for y in (94.4, 98, 101.6)] + [kaki.rrect(46.3, 88, 1.5, 22, 0.7)]
    mic = "".join([
        kaki.fill(handle, kaki.INK),
        kaki.fill(kaki.I(kaki.moved(mic_head, 2.4, 2), kaki.fruit()), kaki.SHADE),
        kaki.fill(mic_head, LIP),
        kaki.fill(kaki.I(kaki.U(*grille), kaki.ellipse(47, 98.5, 7.2, 7.2)), kaki.INK),
    ])
    silhouette = kaki.U(kaki.silhouette(), feet(), wave, hold, mic_head, handle)
    body = [kaki.fill(feet(), kaki.SHADE), kaki.character(face=face), mic, paw(hold), paw(wave)]
    return silhouette, "".join(body), swish, 3.0


def rim(shape, width):
    """`shape` grown by `width`: the lacquer edge that keeps Kaki apart from a ground of its own colour."""
    return kaki.U(shape, kaki.stroke(shape, width * 2))


def drawing(pose, shadow=True):
    """The pose as an SVG: tilted, on its one hard shadow (dark enough for porcelain, quiet on black lacquer), or with
    none, for a place that casts its own."""
    silhouette, body, marks, tilt = pose()
    a = math.radians(tilt)
    cx, cy = 64.0, 100.0
    rotation = (math.cos(a), math.sin(a), -math.sin(a), math.cos(a), cx - cx * math.cos(a) + cy * math.sin(a), cy - cx * math.sin(a) - cy * math.cos(a))
    contour = rim(silhouette, RIM)
    cast = kaki.moved(kaki.transformed(contour, rotation), 6, 4.3)
    group = f'<g transform="rotate({tilt} {cx} {cy})">'
    parts = [kaki.fill(cast, kaki.INK, opacity=0.18)] if shadow else []
    parts.append(f"{group}{kaki.fill(contour, kaki.URUSHI)}{body}</g>")
    parts += [kaki.fill(rim(marks, 2.0), kaki.URUSHI), kaki.fill(marks, kaki.ACCENT)]
    return kaki.svg("".join(parts), " ".join(f"{v:g}" for v in VIEW))


def raster(text, side, folder, name):
    source, target = folder / f"{name}.svg", folder / f"{name}.png"
    source.write_text(text, encoding="utf-8")
    subprocess.run(["rsvg-convert", "-w", str(side), "-h", str(side), str(source), "-o", str(target)], check=True, timeout=60)
    return Image.open(target).convert("RGBA")


def union_box(images):
    """One crop for every pose, so the character does not move or change size from one to the other."""
    boxes = [image.getbbox() for image in images]
    return (min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes))


def fitted(image, box, side, share):
    """`image` cropped to `box`, scaled to `share` of a transparent square of `side` px, centred."""
    image = image.crop(box)
    k = side * share / max(image.size)
    image = image.resize((round(image.width * k), round(image.height * k)), Image.LANCZOS)
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.alpha_composite(image, ((side - image.width) // 2, (side - image.height) // 2))
    return out


def bleed(image, steps=6):
    """The drawing's colour carried a few pixels out, under alpha 0: a renderer that filters before it multiplies
    by alpha would otherwise mix in the black of the empty pixels, and draw a dotted edge on a light ground."""
    pixels = np.asarray(image).astype(float)
    alpha, colour = pixels[..., 3], pixels[..., :3].copy()
    known = alpha >= 32
    for _ in range(steps):
        near = np.pad(known, 1).astype(float)
        tint = np.pad(colour * known[..., None], ((1, 1), (1, 1), (0, 0)))
        shifts = [(y, x) for y in (-1, 0, 1) for x in (-1, 0, 1) if (y, x) != (0, 0)]
        count = sum(np.roll(near, s, (0, 1)) for s in shifts)[1:-1, 1:-1]
        total = sum(np.roll(tint, s, (0, 1)) for s in shifts)[1:-1, 1:-1]
        grow = ~known & (count > 0)
        colour[grow] = total[grow] / count[grow][:, None]
        known |= grow
    return Image.fromarray(np.dstack([colour, alpha]).round().astype(np.uint8), "RGBA")


def main():
    parser = argparse.ArgumentParser(description="Draw Kaki, the Psytify DJ.")
    parser.add_argument("--out", type=Path, help="write the three PNGs here only, to look at them or to use elsewhere")
    parser.add_argument("--no-shadow", action="store_true", help="without the hard shadow (needs --out)")
    args = parser.parse_args()
    if args.no_shadow and args.out is None:
        parser.error("--no-shadow needs --out: the brand's own pictures keep their shadow")
    out = args.out or kaki.BRAND
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        poses = {name: raster(drawing(pose, not args.no_shadow), 1024, Path(tmp), name)
                 for name, pose in (("listening", listening), ("speaking", speaking))}
    box = union_box(poses.values())
    for name, image in poses.items():
        bleed(fitted(image, box, 512, 0.96)).save(out / f"psytify-dj-{name}.png", optimize=True)
    icons = [(out / "psytify-dj-icon.png", 256)]
    if args.out is None:
        icons.append((ANDROID, 512))
    for path, side in icons:
        icon = Image.new("RGBA", (side, side), GROUND)
        icon.alpha_composite(fitted(poses["listening"], poses["listening"].getbbox(), side, 0.88))
        icon.convert("RGB").save(path, optimize=True)
    print(f"wrote the DJ's three pictures to {out}" + ("" if args.out else f" and {ANDROID.relative_to(kaki.REPO)}"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
