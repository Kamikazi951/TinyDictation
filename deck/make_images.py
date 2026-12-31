"""Draws the plugin's still pictures; the moving ones are drawn in src/main.rs. Needs Pillow: python deck/make_images.py"""
import pathlib
from PIL import Image, ImageDraw
here = pathlib.Path(__file__).parent
out = here / "plugin/imgs"
INK, CREAM, MINT, WHITE = (26, 26, 26, 255), (238, 235, 227, 255), (110, 231, 190, 255), (255, 255, 255, 255)
def cursor(n, side, middle, back=(0, 0, 0, 0), half=270, w=44):
    im = Image.new("RGBA", (1024, 1024), back)
    d = ImageDraw.Draw(im)
    box = lambda x, y, dx, dy, c: d.rounded_rectangle((512 + x - dx, 512 + y - dy, 512 + x + dx, 512 + y + dy), min(dx, dy), fill=c)
    box(0, 0, w, half, middle)
    for y in (-half, half): box(0, y, w * 3, w, middle)
    for x in (-1, 1): box(x * half * 0.9, 0, w, half * 0.44, side)
    return im.resize((n, n), Image.LANCZOS)
def both(name, n, *a, **k):
    for size, end in ((n, ""), (n * 2, "@2x")): cursor(size, *a, **k).save(out / f"{name}{end}.png", optimize=True)
both("dictate", 72, CREAM, MINT, INK, half=250, w=38)
both("a-dictate", 20, WHITE, WHITE, half=400, w=62)
both("category", 28, WHITE, WHITE, half=400, w=62)
logo = Image.open(here.parent / "windows/assets/icon.png").convert("RGBA")
for end, n in (("", 256), ("@2x", 512)): logo.resize((n, n), Image.LANCZOS).save(out / f"plugin{end}.png", optimize=True)
