"""Draws the pictures of the installer: the pill on a quiet page. Run after changing the look."""
from PIL import Image, ImageDraw
import pathlib
here = pathlib.Path(__file__).parent
PAPER, INK, MINT = (248, 246, 241), (26, 26, 26), (110, 231, 190)
def pill(d, x, y, k, heights, step):
    w, h = (len(heights) * step + 34) * k, 40 * k
    d.rounded_rectangle([x - w / 2, y - h / 2, x + w / 2, y + h / 2], h / 2, fill=INK)
    for i, b in enumerate(heights):
        at = x + (i - (len(heights) - 1) / 2) * step * k
        d.rounded_rectangle([at - 2 * k, y - b * k / 2, at + 2 * k, y + b * k / 2], 2 * k, fill=MINT)
for n in (1, 2):
    big = Image.new("RGB", (164 * 4, 314 * 4), PAPER)
    pill(ImageDraw.Draw(big), 82 * 4, 157 * 4, 4, [5, 9, 16, 23, 18, 11, 20, 14, 7], 8)
    big.resize((164 * n, 314 * n), Image.LANCZOS).save(here / f"side-{n}.bmp")
    icon = Image.open(here.parent / "windows/assets/icon.png").convert("RGBA").resize((55 * n, 55 * n), Image.LANCZOS)
    small = Image.new("RGB", (55 * n, 55 * n), "white"); small.paste(icon, (0, 0), icon); small.save(here / f"corner-{n}.bmp")
