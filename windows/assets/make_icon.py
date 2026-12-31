"""Draws the TinyDictation icon: a text cursor between two sound bars. Needs Pillow. Writes icon.png and icon.ico."""
from PIL import Image, ImageDraw

INK, CREAM, MINT = (26, 26, 26, 255), (238, 235, 227, 255), (110, 231, 190, 255)

def draw(n):
    small = n <= 24
    s = 1024
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    pad = 0 if small else 40
    d.rounded_rectangle((pad, pad, s - pad, s - pad), 250, fill=INK)
    # A hairline, so the dark square also shows on a dark taskbar.
    d.rounded_rectangle((pad, pad, s - pad, s - pad), 250, outline=(238, 235, 227, 110), width=64 if small else 22)
    w = 52 if small else 38
    bar = lambda x, h, w, c: d.rounded_rectangle((x - w, s / 2 - h, x + w, s / 2 + h), w, fill=c)
    bar(s / 2, 270, w, MINT)
    serif = 128 if small else 112
    for y in (-270, 270): d.rounded_rectangle((s / 2 - serif, s / 2 + y - w, s / 2 + serif, s / 2 + y + w), w, fill=MINT)
    for side in (-1, 1):
        bar(s / 2 + side * 236, 118, w, CREAM)
    return im.resize((n, n), Image.LANCZOS)

sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [draw(n) for n in sizes]
images[-1].save("icon.png", optimize=True)
images[-1].save("icon.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
if __name__ == "__main__":
    import sys
    if len(sys.argv) > 1: # a sheet to look at
        sheet = Image.new("RGB", (900, 560), (32, 32, 32)); ImageDraw.Draw(sheet).rectangle((0, 280, 900, 560), fill=(240, 240, 240))
        for row in (0, 280):
            x = 20
            for i in images[::-1]:
                sheet.paste(i, (x, row + 12), i); x += i.width + 14
        sheet.save(sys.argv[1])
