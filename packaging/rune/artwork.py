"""Draw the Windows installer artwork from the app icon. Needs Pillow and Windows fonts.

The image is twice the size NSIS asks for, so it stays sharp on scaled displays.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

here = Path(__file__).parent
icon = Image.open(here / "../../src-tauri/icons/icon.png").convert("RGBA")
TOP, BOTTOM = (28, 36, 52), (15, 20, 30)
GOLD, INK, DIM = (255, 202, 92), (238, 242, 248), (150, 163, 184)


def font(name, size):
    return ImageFont.truetype(f"C:/Windows/Fonts/{name}.ttf", size)


# Welcome and finish pages.
w, h = 328, 628
side = Image.new("RGB", (w, h))
draw = ImageDraw.Draw(side)
for y in range(h):
    t = y / (h - 1)
    draw.line([(0, y), (w, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)))
ninja = icon.resize((220, 220), Image.LANCZOS)
side.paste(ninja, ((w - 220) // 2, 120), ninja)
draw.text((w / 2, 392), "JSONinja", font=font("segoeuib", 52), fill=INK, anchor="mm")
draw.text((w / 2, 440), "Rune Beta", font=font("segoeui", 30), fill=GOLD, anchor="mm")
draw.text((w / 2, 588), "DAB Worx Inc.", font=font("segoeui", 22), fill=DIM, anchor="mm")
side.save(here / "installer-side.bmp")
