#!/usr/bin/env python3
"""Draws the icon: a line of mountains over mountains. `mark` in crates/shell/src/views/welcome.rs draws the same shape.

    pip install cairosvg pillow
    python3 art/icon.py
"""
import io, os
import cairosvg
from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
LINE = [(16, 168), (92, 48), (138, 118), (166, 78), (240, 176)]
FILL = [(92, 118), (134, 180), (156, 150), (204, 206), (40, 206)]


def path(p):
    return "M" + "L".join(f"{x} {y}" for x, y in p)


def svg(share, line=24, down=0):
    """`share`: how much of the plate the mark takes."""
    # The middle of the drawing is not that of its box.
    s, cx, cy = share, 128, 126 - down
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <defs>
    <linearGradient id="plate" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2f4088"/><stop offset="1" stop-color="#0f1430"/></linearGradient>
    <linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".42"/><stop offset=".5" stop-color="#fff" stop-opacity=".06"/><stop offset="1" stop-color="#fff" stop-opacity=".16"/></linearGradient>
  </defs>
  <rect x="8" y="8" width="240" height="240" rx="58" fill="url(#plate)"/>
  <rect x="10" y="10" width="236" height="236" rx="56" fill="none" stroke="url(#rim)" stroke-width="4"/>
  <g transform="translate(128 128) scale({s}) translate({-cx} {-cy})" stroke-linejoin="round" stroke-linecap="round">
    <path d="{path(FILL)}Z" fill="#9db6ff" stroke="#9db6ff" stroke-width="20"/>
    <path d="{path(LINE)}" fill="none" stroke="#fff" stroke-width="{line}"/>
  </g>
</svg>
'''


def png(s, n):
    big = cairosvg.svg2png(bytestring=s.encode(), output_width=n * 4, output_height=n * 4)
    return Image.open(io.BytesIO(big)).convert("RGBA").resize((n, n), Image.LANCZOS)


if __name__ == "__main__":
    whole, small = svg(0.66), svg(0.8, 26)
    with open(os.path.join(ROOT, "docs/art/icon.svg"), "w") as f:
        f.write(whole)
    png(whole, 256).save(os.path.join(ROOT, "docs/images/icon.png"))
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    all_ = [png(small if n <= 32 else whole, n) for n in sizes]
    all_[-1].save(os.path.join(ROOT, "crates/shell/res/darial.ico"), sizes=[(n, n) for n in sizes], append_images=all_[:-1])
