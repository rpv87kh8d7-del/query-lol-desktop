#!/usr/bin/env python3
"""Makes every app icon from src-tauri/icons/logo.svg and logo-small.svg.

    pip install cairosvg pillow
    python3 scripts/build-icons.py

Sizes up to 40 px use logo-small.svg, which stays readable there. The app's
header and start page show the two SVG files themselves.
"""
import io
import re
import struct
from pathlib import Path

import cairosvg
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "src-tauri" / "icons"


def draw(size: int) -> Image.Image:
    source = ICONS / ("logo-small.svg" if size <= 40 else "logo.svg")
    png = cairosvg.svg2png(url=str(source), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def draw_mac(size: int) -> Image.Image:
    """On Apple's grid: an 824 px body in a 1024 px canvas."""
    body = draw(round(size * 824 / 1024))
    canvas = Image.new("RGBA", (size, size))
    margin = (size - body.width) // 2
    canvas.paste(body, (margin, margin))
    return canvas


def write_ico(path: Path, sizes: tuple[int, ...]) -> None:
    """In the order given: Tauri shows the first one in the window and the tray,
    and Pillow would sort them. All but 256 px as bitmaps, as Windows expects."""
    parts = []
    for size in sizes:
        one = io.BytesIO()
        draw(size).save(one, "ICO", sizes=[(size, size)], bitmap_format="png" if size == 256 else "bmp")
        entry, data = one.getvalue()[6:22], one.getvalue()[22:]
        parts.append((entry, data))
    offset = 6 + 16 * len(parts)
    head = struct.pack("<HHH", 0, 1, len(parts))
    for entry, data in parts:
        head += entry[:12] + struct.pack("<I", offset)
        offset += len(data)
    path.write_bytes(head + b"".join(data for _, data in parts))


for f in ICONS.glob("*.png"):
    if f.name == "128x128@2x.png":
        size = 256
    elif m := re.search(r"(\d+)x\d+", f.name):
        size = int(m[1])
    else:
        size = {"icon.png": 512, "StoreLogo.png": 50}[f.name]
    draw(size).save(f)

write_ico(ICONS / "icon.ico", (32, 16, 24, 48, 64, 256))

icns = [draw_mac(s) for s in (16, 32, 64, 128, 256, 512, 1024)]
icns[-1].save(ICONS / "icon.icns", append_images=icns[:-1])

draw(64).save(ROOT / "public" / "favicon.png")
print("Icons made from logo.svg and logo-small.svg")
