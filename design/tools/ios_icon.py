#!/usr/bin/env python3
"""The iOS app icon from the Psytify brand SVG (R3 Kiku, see design/assets/brand/LOGO.md).

iOS rounds the icon itself, so the tile is square and full-bleed (the rounded corners of psytify-icon.svg are
dropped) and the PNG has no alpha channel. Writes ios-app/Psytify/Assets.xcassets/AppIcon.appiconset/icon-1024.png.

Usage: python3 -I design/tools/ios_icon.py        Needs Pillow and a rasteriser (see brand.py).
"""
import importlib.util
import re
import sys
from pathlib import Path

from PIL import Image

TOOLS = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("brand", TOOLS / "brand.py")
brand = importlib.util.module_from_spec(spec)
sys.modules["brand"] = brand
spec.loader.exec_module(brand)

OUT = brand.REPO / "ios-app" / "Psytify" / "Assets.xcassets" / "AppIcon.appiconset" / "icon-1024.png"


def main():
    svg = (brand.REPO / "design" / "assets" / "brand" / "psytify-icon.svg").read_text(encoding="utf-8")
    square = re.sub(r' rx="[0-9.]+"', "", svg, count=1)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    brand.render(square, 1024, OUT)
    # Flatten: the App Store rejects an alpha channel in the marketing icon.
    Image.open(OUT).convert("RGB").save(OUT, optimize=True)
    print(f"wrote {OUT.relative_to(brand.REPO)}")


if __name__ == "__main__":
    main()
