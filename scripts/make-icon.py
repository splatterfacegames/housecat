#!/usr/bin/env python3
"""Render the HouseCat app icon source (1024x1024 PNG).

Run `python3 scripts/make-icon.py && npx tauri icon src-tauri/icons/source.png`
to regenerate the platform icon set.
"""

from __future__ import annotations

import pathlib

from PIL import Image, ImageDraw

SIZE = 1024
BLUE = (26, 115, 232, 255)
WHITE = (255, 255, 255, 255)
OUT = pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "source.png"


def rounded_background(draw: ImageDraw.ImageDraw) -> None:
    draw.rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), radius=int(SIZE * 0.22), fill=BLUE)


def house_with_ears(draw: ImageDraw.ImageDraw) -> None:
    cx = SIZE / 2
    roof_apex = SIZE * 0.24
    roof_base = SIZE * 0.52
    left = SIZE * 0.20
    right = SIZE * 0.80
    body_bottom = SIZE * 0.80

    # Roof
    draw.polygon([(cx, roof_apex), (right, roof_base), (left, roof_base)], fill=WHITE)
    # Cat ears riding the roof line
    draw.polygon(
        [(left + SIZE * 0.02, roof_base), (left + SIZE * 0.03, SIZE * 0.33), (left + SIZE * 0.19, roof_base)],
        fill=WHITE,
    )
    draw.polygon(
        [(right - SIZE * 0.02, roof_base), (right - SIZE * 0.03, SIZE * 0.33), (right - SIZE * 0.19, roof_base)],
        fill=WHITE,
    )
    # Body
    draw.rectangle((left + SIZE * 0.06, roof_base, right - SIZE * 0.06, body_bottom), fill=WHITE)
    # Window / door cut-out reading as a cat's eye
    draw.ellipse(
        (cx - SIZE * 0.09, roof_base + SIZE * 0.05, cx + SIZE * 0.09, roof_base + SIZE * 0.21),
        fill=BLUE,
    )
    draw.rectangle(
        (cx - SIZE * 0.022, roof_base + SIZE * 0.055, cx + SIZE * 0.022, roof_base + SIZE * 0.205),
        fill=WHITE,
    )


def main() -> None:
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    rounded_background(draw)
    house_with_ears(draw)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    image.save(OUT)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
