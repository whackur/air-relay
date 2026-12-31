"""Rebuild windows/air-relay.ico from the SVG sources.

uv run --no-project --with resvg-py --with pillow python icon/build.py
"""
import io
from pathlib import Path

from PIL import Image
import resvg_py

here = Path(__file__).resolve().parent


def render(size):
    # The waves blur below 32 px, so small sizes use a microphone-only drawing.
    name = "air-relay-small.svg" if size < 32 else "air-relay.svg"
    png = resvg_py.svg_to_bytes(svg_string=(here / name).read_text(), width=size, height=size)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


images = [render(size) for size in (256, 128, 64, 48, 40, 32, 24, 20, 16)]
images[0].save(here.parent / "windows/air-relay.ico", sizes=[i.size for i in images], append_images=images[1:])
