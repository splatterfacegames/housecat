#!/usr/bin/env python3
"""Render the HouseCat app icon source (1024x1024 PNG).

Run `python3 scripts/make-icon.py && npx tauri icon src-tauri/icons/source.png`
to regenerate the platform icon set.
"""

from __future__ import annotations

import pathlib

from PIL import Image, ImageDraw

SIZE = 1024
NAVY = (15, 31, 56, 255)
BLUE = (56, 189, 248, 255)
CORAL = (251, 113, 133, 255)
CREAM = (255, 247, 237, 255)
INK = (15, 31, 56, 255)
OUT = pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "source.png"


def rounded_background(draw: ImageDraw.ImageDraw) -> None:
    draw.rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), radius=int(SIZE * 0.22), fill=NAVY)


def house_with_ears(draw: ImageDraw.ImageDraw) -> None:
    cx = SIZE / 2
    # A cat face in a house silhouette: the roof doubles as ears and the
    # centered speech-bubble tail hints at translation/localization.
    face = (SIZE * 0.18, SIZE * 0.23, SIZE * 0.82, SIZE * 0.82)
    draw.polygon([(SIZE * 0.19, SIZE * 0.40), (SIZE * 0.24, SIZE * 0.12),
                  (SIZE * 0.43, SIZE * 0.29), (SIZE * 0.57, SIZE * 0.29),
                  (SIZE * 0.76, SIZE * 0.12), (SIZE * 0.81, SIZE * 0.40)], fill=CREAM)
    draw.polygon([(SIZE * 0.24, SIZE * 0.20), (SIZE * 0.28, SIZE * 0.34),
                  (SIZE * 0.39, SIZE * 0.29)], fill=CORAL)
    draw.polygon([(SIZE * 0.76, SIZE * 0.20), (SIZE * 0.72, SIZE * 0.34),
                  (SIZE * 0.61, SIZE * 0.29)], fill=CORAL)
    draw.rounded_rectangle(face, radius=int(SIZE * 0.18), fill=CREAM)
    eye_y = SIZE * 0.48
    for eye_x in (SIZE * 0.37, SIZE * 0.63):
        draw.ellipse((eye_x - SIZE * 0.055, eye_y - SIZE * 0.07,
                      eye_x + SIZE * 0.055, eye_y + SIZE * 0.07), fill=BLUE)
        draw.rectangle((eye_x - SIZE * 0.012, eye_y - SIZE * 0.06,
                        eye_x + SIZE * 0.012, eye_y + SIZE * 0.06), fill=INK)
    draw.polygon([(cx, SIZE * 0.57), (cx - SIZE * 0.035, SIZE * 0.61),
                  (cx + SIZE * 0.035, SIZE * 0.61)], fill=CORAL)
    draw.arc((cx - SIZE * 0.08, SIZE * 0.57, cx, SIZE * 0.68), 0, 180, fill=INK, width=int(SIZE * 0.018))
    draw.arc((cx, SIZE * 0.57, cx + SIZE * 0.08, SIZE * 0.68), 0, 180, fill=INK, width=int(SIZE * 0.018))
    # Small translation mark at the bottom of the face.
    draw.rounded_rectangle((SIZE * 0.38, SIZE * 0.73, SIZE * 0.62, SIZE * 0.78),
                           radius=int(SIZE * 0.02), fill=BLUE)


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
