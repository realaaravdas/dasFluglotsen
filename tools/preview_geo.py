#!/usr/bin/env python3
"""Top-down sanity preview of a baked airport: python3 tools/preview_geo.py KSFO out.png [half_extent_m]"""
import struct, sys, os
from PIL import Image, ImageDraw
import numpy as np
icao, out = sys.argv[1], sys.argv[2]
E = float(sys.argv[3]) if len(sys.argv) > 3 else 3500.0
root = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "real")
S = 1400
lc = Image.open(os.path.join(root, icao + "_lc.png")).convert("RGBA")
R = 6000.0
box = ((-E + R) / (2 * R) * lc.width, (-E + R) / (2 * R) * lc.height, (E + R) / (2 * R) * lc.width, (E + R) / (2 * R) * lc.height)
lc = np.stack([np.array(ch.crop(tuple(int(b) for b in box)).resize((S, S), Image.BILINEAR)) for ch in lc.split()], axis=2)
img = np.zeros((S, S, 3), np.uint8); img[:] = (150, 175, 120)
img[lc[:, :, 0] > 128] = (40, 90, 40); img[lc[:, :, 2] > 128] = (170, 170, 165); img[lc[:, :, 3] > 128] = (200, 190, 120); img[lc[:, :, 1] > 128] = (60, 110, 170)
im = Image.fromarray(img); d = ImageDraw.Draw(im)
f = lambda x, z: ((x + E) / (2 * E) * S, (z + E) / (2 * E) * S)
b = open(os.path.join(root, icao + ".geo"), "rb").read(); o = 8
n, = struct.unpack_from("<I", b, o); o += 4
cols = {0: (120, 120, 125), 1: (230, 80, 80), 2: (90, 90, 100), 3: (180, 120, 60), 4: (140, 140, 40)}
for _ in range(n):
    k, h, c = struct.unpack_from("<BfI", b, o); o += 9
    pts = [struct.unpack_from("<ff", b, o + 8 * i) for i in range(c)]; o += 8 * c
    if max(abs(p[0]) for p in pts) < E * 1.5: d.polygon([f(*p) for p in pts], fill=cols[k])
n, = struct.unpack_from("<I", b, o); o += 4
lcols = {0: (40, 40, 40), 1: (60, 60, 60), 2: (250, 250, 250), 3: (255, 255, 255), 4: (200, 40, 200), 5: (255, 255, 0), 6: (200, 200, 200), 7: (10, 10, 10)}
for _ in range(n):
    k, w, c = struct.unpack_from("<BfI", b, o); o += 9
    pts = [struct.unpack_from("<ff", b, o + 8 * i) for i in range(c)]; o += 8 * c
    d.line([f(*p) for p in pts], fill=lcols[k], width=max(1, int(w / (2 * E) * S)))
im.save(out)
