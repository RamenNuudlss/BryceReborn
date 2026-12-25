"""Draws the program's icon (our own art): python tools/icon.py <out.ico> <out.png>"""
import sys
from PIL import Image, ImageDraw, ImageFilter

S = 1024


def draw():
    sky = Image.new("RGB", (S, S))
    d = ImageDraw.Draw(sky)
    stops = [(0.0, (24, 34, 92)), (0.38, (108, 78, 150)), (0.62, (244, 146, 104)), (0.72, (255, 206, 140))]
    for y in range(S):
        t = y / S
        for (a, ca), (b, cb) in zip(stops, stops[1:] + [(1.01, stops[-1][1])]):
            if a <= t < b:
                k = (t - a) / (b - a)
                d.line([(0, y), (S, y)], fill=tuple(round(p + (q - p) * k) for p, q in zip(ca, cb)))
                break
    glow = Image.new("L", (S, S), 0)
    ImageDraw.Draw(glow).ellipse([560, 330, 900, 670], fill=235)
    sky.paste((255, 226, 170), mask=glow.filter(ImageFilter.GaussianBlur(70)))
    d.ellipse([640, 410, 820, 590], fill=(255, 248, 226))
    hz = 740
    # The far range, then the peak in lit and shaded facets.
    d.polygon([(0, hz), (0, 640), (150, 560), (300, 650), (720, 640), (860, 570), (1024, 650), (1024, hz)], fill=(120, 84, 138))
    top = (430, 170)
    lit = [((430, 170), (520, 400), (600, 330), (238, 220, 214)), ((520, 400), (600, 330), (760, 560), (214, 160, 150)),
           ((430, 170), (520, 400), (470, 560), (206, 178, 190)), ((520, 400), (470, 560), (640, hz), (176, 118, 130)),
           ((520, 400), (760, 560), (640, hz), (198, 138, 134)), ((760, 560), (640, hz), (930, hz), (166, 108, 122)),
           ((470, 560), (430, hz), (640, hz), (142, 92, 118))]
    dark = [((430, 170), (470, 560), (330, 430), (112, 104, 158)), ((430, 170), (330, 430), (290, 390), (142, 136, 184)),
            ((330, 430), (290, 390), (120, 640), (84, 76, 134)), ((330, 430), (470, 560), (430, hz), (76, 62, 116)),
            ((330, 430), (430, hz), (210, hz), (62, 52, 106)), ((330, 430), (120, 640), (210, hz), (70, 60, 116)),
            ((120, 640), (210, hz), (60, hz), (54, 46, 98))]
    for a, b, c, f in lit + dark:
        d.polygon([a, b, c], fill=f, outline=f)
    # Snow on the top.
    d.polygon([top, (365, 292), (408, 330), (440, 300), (470, 352), (512, 300), (520, 280)], fill=(250, 250, 255))
    d.polygon([top, (365, 292), (408, 330), (440, 300)], fill=(206, 212, 240))
    # The water gives it all back, darker and in stripes.
    seen = sky.crop((0, hz - (S - hz), S, hz)).transpose(Image.FLIP_TOP_BOTTOM)
    seen = Image.blend(seen, Image.new("RGB", seen.size, (22, 40, 98)), 0.45)
    sky.paste(seen, (0, hz))
    for i, y in enumerate(range(hz + 14, S, 34)):
        w = 60 + i * 26
        d.line([(730 - w, y), (730 + w, y)], fill=(255, 224, 176), width=6 + i)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([24, 24, S - 25, S - 25], 200, fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(sky, mask=mask)
    return out


big = draw()
sizes = [256, 128, 64, 48, 40, 32, 24, 20, 16]
frames = [big.resize((n, n), Image.LANCZOS) for n in sizes]
frames[0].save(sys.argv[1], format="ICO", sizes=[(n, n) for n in sizes], append_images=frames[1:])
frames[0].save(sys.argv[2])
