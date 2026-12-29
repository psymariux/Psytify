#!/usr/bin/env python3
"""The iOS app icon from the Psytify brand SVG (Kaki, see design/assets/brand/LOGO.md).

iOS rounds the icon itself, so the tile is square and full-bleed (psytify-icon-square.svg) and the PNG has no
alpha channel. Writes ios-app/Psytify/Assets.xcassets/AppIcon.appiconset/icon-1024.png.

Usage: python3 -I design/tools/ios_icon.py        Needs Pillow and a rasteriser (see brand.py).
"""
import importlib.util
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
    square = (brand.BRAND / "psytify-icon-square.svg").read_text(encoding="utf-8")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    brand.render(square, 1024, OUT)
    # Flatten: the App Store rejects an alpha channel in the marketing icon.
    Image.open(OUT).convert("RGB").save(OUT, optimize=True)
    print(f"wrote {OUT.relative_to(brand.REPO)}")


if __name__ == "__main__":
    main()
