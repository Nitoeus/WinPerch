"""Draws assets/icon.ico and assets/logo.png (needs Pillow).

Logo: an arrowhead-like "A"; the bar of the A is the glass dock.
"""
import pathlib
from PIL import Image, ImageChops, ImageDraw

OUT = pathlib.Path(__file__).resolve().parent.parent / "assets"
S = 2048
TOP, MID, LOW = (72, 226, 236), (38, 122, 250), (58, 42, 196)


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def background():
    small = Image.new("RGB", (256, 256))
    for y in range(256):
        for x in range(256):
            t = (x * 0.45 + y) / (255 * 1.45)
            small.putpixel((x, y), mix(TOP, MID, t / 0.5) if t < 0.5 else mix(MID, LOW, (t - 0.5) / 0.5))
    return small.resize((S, S), Image.BICUBIC).convert("RGBA")


def mask(draw):
    m = Image.new("L", (S, S), 0)
    draw(ImageDraw.Draw(m))
    return m


def leg(a, b, width):
    def draw(d):
        d.line([a, b], fill=255, width=width)
        for x, y in (a, b):
            d.ellipse([x - width / 2, y - width / 2, x + width / 2, y + width / 2], fill=255)
    return mask(draw)


def paint(img, shape, color, alpha=1.0):
    layer = Image.new("RGBA", (S, S), color + (0,))
    layer.putalpha(shape.point(lambda v: round(v * alpha)))
    img.alpha_composite(layer)


def logo(simple):
    """simple: without dots and bold at small sizes."""
    u = S / 100
    img = background()
    w = round((13 if simple else 10.5) * u)
    top, foot, half = (50 * u, 25 * u), (58 if simple else 57) * u, 22 * u
    left, right = leg(top, (50 * u - half, foot), w), leg(top, (50 * u + half, foot), w)
    # The right wing is slightly shaded, like folded paper.
    paint(img, ImageChops.subtract(right, left), (205, 232, 255), 0.82)
    paint(img, left, (255, 255, 255))
    h, y = (12 if simple else 13) * u, (77 if simple else 76) * u
    bar = [19 * u, y - h / 2, 81 * u, y + h / 2]
    paint(img, mask(lambda d: d.rounded_rectangle(bar, h / 2, fill=255)), (255, 255, 255), 1.0 if simple else 0.34)
    if not simple:
        for i, x in enumerate((34, 50, 66)):
            dot = 3.4 * u
            paint(img, mask(lambda d: d.ellipse([x * u - dot, y - dot, x * u + dot, y + dot], fill=255)), (255, 255, 255))
    edge = 0 if simple else 3 * u
    img.putalpha(mask(lambda d: d.rounded_rectangle([edge, edge, S - 1 - edge, S - 1 - edge], 23 * u, fill=255)))
    return img


full, small = logo(False), logo(True)
OUT.mkdir(exist_ok=True)
full.resize((512, 512), Image.LANCZOS).save(OUT / "logo.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [(small if n <= 32 else full).resize((n, n), Image.LANCZOS) for n in sizes]
images[-1].save(OUT / "icon.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
