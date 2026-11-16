"""Génère un dessin de démonstration (trait noir) et son masque de régions.

Régions (canal rouge du masque) : 1 ciel, 2 soleil, 3 mer, 4 rochers.
Usage : python3 scripts/make-demo.py examples/demo
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

W, H = 1600, 1000
HORIZON = 560
out = Path(sys.argv[1] if len(sys.argv) > 1 else "examples/demo")
out.mkdir(parents=True, exist_ok=True)

SKY, SUN, SEA, ROCK = 1, 2, 3, 4

rocks = [
    [(0, 1000), (0, 700), (90, 640), (210, 660), (300, 600), (420, 680), (470, 820), (520, 1000)],
    [(1100, 1000), (1160, 760), (1260, 690), (1380, 720), (1470, 650), (1600, 700), (1600, 1000)],
]
sun = (1080, 330, 150)

mask = Image.new("RGB", (W, H), (SKY, 0, 0))
m = ImageDraw.Draw(mask)
m.rectangle([0, HORIZON, W, H], fill=(SEA, 0, 0))
cx, cy, r = sun
m.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(SUN, 0, 0))
m.rectangle([0, HORIZON, W, H], fill=(SEA, 0, 0))  # le soleil se couche derrière l'horizon
for poly in rocks:
    m.polygon(poly, fill=(ROCK, 0, 0))
mask.save(out / "mask.png")

line = (25, 22, 20)
img = Image.new("RGB", (W, H), (246, 242, 234))
d = ImageDraw.Draw(img)
d.arc([cx - r, cy - r, cx + r, cy + r], 180, 360, fill=line, width=5)
d.line([(0, HORIZON), (W, HORIZON)], fill=line, width=5)
for i in range(14):
    y = HORIZON + 30 + i * i * 2.6
    amp = 3 + i * 0.8
    pts = [(x, y + amp * math.sin(x / (40 + i * 6) + i)) for x in range(0, W + 1, 8)]
    d.line(pts, fill=line, width=2 + i // 5)
for k, y in enumerate((150, 230)):
    x0 = 200 + k * 260
    d.arc([x0, y, x0 + 260, y + 70], 180, 360, fill=line, width=3)
    d.arc([x0 + 150, y - 25, x0 + 360, y + 60], 180, 360, fill=line, width=3)
for poly in rocks:
    d.line(poly + [poly[0]], fill=line, width=6, joint="curve")
    xs = [p[0] for p in poly]
    for j in range(6):
        x = min(xs) + (max(xs) - min(xs)) * (j + 0.5) / 6
        d.line([(x, 1000), (x + 25, 760 + 25 * (j % 3))], fill=line, width=2)
img.save(out / "print.png")
print("Écrit :", out / "print.png", out / "mask.png")
