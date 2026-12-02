"""Derives the bundled Vulpes logo images from the master file.

The master (`Logo/Vulpes-Engine-logo.png` at the repository root) is the
orange rounded square on a black margin. This script removes the margin:
every pixel inside the square has a red channel near 255 (orange and white
both do; at least 245 in the master), the margin is black, so the red
channel over 245 is the coverage (alpha) of the square, including its
anti-aliased edge. The colour of edge pixels is un-premultiplied against
black, the result is cropped to the square, centred on a transparent
square canvas and resized.

Run from the repository root (needs Pillow):

    python crates/vulpes-ui/assets/logo/make_icons.py
"""

from pathlib import Path

from PIL import Image

MASTER = Path("Logo/Vulpes-Engine-logo.png")
OUT_DIR = Path(__file__).resolve().parent
SIZES = (256, 64)
# Red channel of fully covered pixels (orange and white) in the master.
FULL_RED = 245.0


def cut_out(master: Image.Image) -> Image.Image:
    rgb = master.convert("RGB")
    out = Image.new("RGBA", rgb.size)
    src = rgb.load()
    dst = out.load()
    for y in range(rgb.height):
        for x in range(rgb.width):
            r, g, b = src[x, y]
            t = min(1.0, r / FULL_RED)
            if t < 0.03:
                dst[x, y] = (0, 0, 0, 0)
                continue
            dst[x, y] = tuple(min(255, round(c / t)) for c in (r, g, b)) + (round(t * 255),)
    return out.crop(out.getbbox())


def square(img: Image.Image) -> Image.Image:
    side = max(img.size)
    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    canvas.paste(img, ((side - img.width) // 2, (side - img.height) // 2))
    return canvas


def main() -> None:
    logo = square(cut_out(Image.open(MASTER)))
    for size in SIZES:
        path = OUT_DIR / f"vulpes-logo-{size}.png"
        logo.resize((size, size), Image.LANCZOS).save(path, optimize=True)
        print(f"wrote {path.name}")


if __name__ == "__main__":
    main()
