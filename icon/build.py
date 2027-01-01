"""Rebuild the icons in windows/ from the SVG sources.

uv run --no-project --with resvg-py --with pillow python icon/build.py
"""
import io
from pathlib import Path

from PIL import Image
import resvg_py

here = Path(__file__).resolve().parent


def render(name, size):
    png = resvg_py.svg_to_bytes(svg_string=(here / name).read_text(), width=size, height=size)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


def save(name, images):
    images[0].save(here.parent / "windows" / name, sizes=[i.size for i in images], append_images=images[1:])


# The waves blur below 32 px, so small sizes use a microphone-only drawing.
save("air-relay.ico", [render("air-relay-small.svg" if size < 32 else "air-relay.svg", size)
                       for size in (256, 128, 64, 48, 40, 32, 24, 20, 16)])
# Only ever shown in the tray.
save("air-relay-muted.ico", [render("air-relay-muted.svg", size) for size in (64, 48, 40, 32, 24, 20, 16)])
