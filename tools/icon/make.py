#!/usr/bin/env python3
"""The program's icon in its other forms, from app/assets/icon/shipyard.svg: .ico and .png for the systems, and a mask that the program
colours for the tray (red: the mark, alpha: the tile). The sizes that Linux systems look for go to packaging/icons. Needs cairosvg and pillow.
"""
import io
import pathlib

import cairosvg
from PIL import Image

here = pathlib.Path(__file__).resolve().parents[2] / "app/assets/icon"
svg = (here / "shipyard.svg").read_text()


def draw(size, text=svg):
    big = Image.open(io.BytesIO(cairosvg.svg2png(bytestring=text.encode(), output_width=size * 4, output_height=size * 4))).convert("RGBA")
    return big.resize((size, size), Image.BOX)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
pics = [draw(s) for s in sizes]
pics[-1].save(here / "shipyard.png", optimize=True)
pics[-1].save(here / "shipyard.ico", sizes=[(s, s) for s in sizes], append_images=pics[:-1])
draw(64, svg.replace("#f0800f", "#000000").replace("#14191b", "#ff0000")).save(here / "tray.png", optimize=True)
for size in 48, 64, 128, 256, 512:
    draw(size).save(here.parents[2] / f"packaging/icons/{size}.png", optimize=True)
