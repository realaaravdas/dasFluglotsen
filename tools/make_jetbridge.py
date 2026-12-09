#!/usr/bin/env python3
"""Passenger boarding bridge (jetway) parts -> assets/models/jb_*.glb

The game assembles a bridge from: jb_rotunda (at the terminal wall), two jb_section tunnels (scaled along Z),
jb_cab (the operator cab + accordion bellows that dock on the aircraft door) and jb_column (lifting column + wheel bogie).
Conventions: tunnel axis is Z, -Z points toward the aircraft, origin at the part centre (column: at its top).
Reuses the Model/MATS machinery of make_models.py.
"""
import math, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_models import Model, OUT, norm  # noqa: E402


def rrect(w, h, r, n=7):
    pts = []
    for (cx, cy, a0) in ((w / 2 - r, h / 2 - r, 0), (-w / 2 + r, h / 2 - r, 90), (-w / 2 + r, -h / 2 + r, 180), (w / 2 - r, -h / 2 + r, 270)):
        for k in range(n):
            a = math.radians(a0 + 90 * k / (n - 1))
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return np.array(pts)


def tube(m, mat, w, h, r, z0, z1, ribs=0, rib=0.012, n=7):
    base = rrect(w, h, r, n)
    zs = np.linspace(z0, z1, max(2, ribs * 2 + 1)) if ribs else np.array([z0, z1])
    P = []
    for i, z in enumerate(zs):
        sc = 1.0 + (rib if (ribs and i % 2 == 1) else 0.0)
        P.append([(p[0] * sc, p[1] * sc, z) for p in base] + [(base[0][0] * sc, base[0][1] * sc, z)])
    P = np.array(P)
    ref = np.array([(0, 0, z) for z in zs])
    m.grid(mat, P, closed=True, ref=ref)


def ring_cap(m, mat, w, h, r, z, wi, hi, n=7):
    """flat annulus between outer and inner rounded rectangles at z (normal along z)."""
    o, i = rrect(w, h, r, n), rrect(wi, hi, max(0.05, r - (w - wi) / 2), n)
    for k in range(len(o)):
        a, b = o[k], o[(k + 1) % len(o)]
        c, d = i[k], i[(k + 1) % len(i)]
        m.quad(mat, (a[0], a[1], z), (b[0], b[1], z), (d[0], d[1], z), (c[0], c[1], z), n=(0, 0, 1))
        m.quad(mat, (a[0], a[1], z), (c[0], c[1], z), (d[0], d[1], z), (b[0], b[1], z), n=(0, 0, -1))


def windows(m, W, H, z0, z1, pane=1.1, y0=0.02, y1=0.92):
    n = max(1, int((z1 - z0) / pane))
    step = (z1 - z0) / n
    for sx in (-1, 1):
        x = sx * (W / 2 + 0.008)
        for k in range(n):
            a, b = z0 + k * step + 0.05, z0 + (k + 1) * step - 0.05
            m.quad("glass", (x, y0, a), (x, y0, b), (x, y1, b), (x, y1, a), n=(sx, 0, 0))
        for k in range(n + 1):
            z = z0 + k * step
            m.box("paint_white", (x + sx * 0.012, (y0 + y1) / 2, z), (0.045, y1 - y0 + 0.1, 0.1))
        for y in (y0 - 0.04, y1 + 0.04):
            m.box("paint_white", (x + sx * 0.012, y, (z0 + z1) / 2), (0.045, 0.08, z1 - z0))


def section():
    m = Model("jb_section")
    W, H, L = 3.0, 2.6, 8.0
    tube(m, "paint_white", W, H, 0.55, -L / 2, L / 2, ribs=16, rib=0.008)
    windows(m, W, H, -L / 2 + 0.3, L / 2 - 0.3)
    for sx in (-1, 1):  # lower skirt band + hazard foot strip
        m.box("paint_grey", (sx * (W / 2 + 0.01), -0.78, 0), (0.04, 0.62, L - 0.2))
        m.box("paint_yellow", (sx * (W / 2 + 0.02), -1.24, 0), (0.04, 0.1, L - 0.2))
    ring_cap(m, "steel", W + 0.1, H + 0.1, 0.6, -L / 2, W - 0.1, H - 0.1)
    tube(m, "steel", W + 0.1, H + 0.1, 0.6, -L / 2, -L / 2 + 0.12)
    tube(m, "steel", W + 0.1, H + 0.1, 0.6, L / 2 - 0.12, L / 2)
    m.box("dark_plastic", (0, -H / 2 - 0.05, 0), (W * 0.8, 0.1, L - 0.4))  # underside plate
    for z in (-2.5, 0.0, 2.5):
        m.box("steel", (0, -H / 2 - 0.15, z), (W * 0.9, 0.12, 0.14))  # cross-members
    m.box("light_white", (0, H / 2 - 0.08, 0), (0.12, 0.04, L - 1.0))  # ceiling light strip (glows at night)
    return m


def cab():
    m = Model("jb_cab")
    W, H = 3.3, 2.9
    tube(m, "paint_white", W, H, 0.7, -1.5, 1.6, ribs=0)
    ring_cap(m, "paint_white", W, H, 0.7, 1.6, W - 0.3, H - 0.3)
    windows(m, W, H, -1.3, 1.3, pane=1.3, y0=0.0, y1=0.95)
    # large operator window on the roof corner + roof gear
    m.quad("glass", (-0.9, H / 2 - 0.35, -1.45), (0.9, H / 2 - 0.35, -1.45), (0.9, H / 2 - 0.02, -1.25), (-0.9, H / 2 - 0.02, -1.25), n=(0, 1, -1))
    m.box("paint_grey", (0.0, H / 2 + 0.12, 0.6), (1.2, 0.24, 1.0))  # A/C unit
    m.cyl("beacon_amber", (0.0, H / 2 + 0.24, -0.6), (0.0, H / 2 + 0.38, -0.6), 0.09, seg=10)
    # accordion bellows toward the aircraft (-Z)
    z = -1.5
    for k in range(7):
        s = 1.0 + (0.03 if k % 2 else 0.0)
        tube(m, "belt_rubber", (W - 0.25) * s, (H - 0.25) * s, 0.65, z - 0.14, z, n=6)
        z -= 0.14
    tube(m, "dark_plastic", W - 0.05, H - 0.05, 0.7, z - 0.22, z)  # canopy rim
    ring_cap(m, "dark_plastic", W - 0.05, H - 0.05, 0.7, z - 0.22, W - 0.5, H - 0.5)
    for sx in (-1, 1):  # canopy side bumpers (yellow/black)
        m.box("paint_yellow", (sx * (W / 2 - 0.1), -0.2, z - 0.1), (0.2, 1.2, 0.22))
    m.box("paint_yellow", (0, -H / 2 + 0.2, z - 0.1), (W - 0.6, 0.18, 0.22))
    m.box("light_white", (0, H / 2 - 0.4, z - 0.2), (0.7, 0.1, 0.06))
    # side door + steps down to the apron (operator access)
    m.box("door", (W / 2 + 0.012, -0.35, 0.9), (0.03, 1.9, 0.9))
    m.box("steel", (W / 2 + 0.35, -1.25, 0.9), (0.7, 0.06, 0.8))
    m.box("steel", (W / 2 + 0.5, -1.75, 0.9), (0.5, 0.06, 0.8))
    return m


def column():
    m = Model("jb_column")
    m.box("paint_yellow", (0, -1.2, 0), (0.62, 2.4, 0.62))  # outer column
    m.box("steel", (0, -2.9, 0), (0.46, 1.6, 0.46))  # inner telescoping stage
    m.box("paint_yellow", (0, -3.7, 0), (2.7, 0.22, 0.5))  # bogie beam
    m.box("dark_plastic", (0, -0.1, 0), (2.9, 0.2, 0.6))  # head frame under the tunnel
    for sx in (-1, 1):
        m.wheel("tyre", "hub", (sx * 1.15, -3.95, 0.0), 0.3, 0.3)
        m.box("steel", (sx * 1.15, -3.78, 0.0), (0.08, 0.3, 0.4))
    m.box("steel", (0.0, -1.3, 0.38), (0.5, 0.9, 0.05))  # ladder plate
    return m


def rotunda():
    m = Model("jb_rotunda")
    R, H = 2.4, 3.4
    prof = [(-H / 2, R), (H / 2, R)]
    m.revolve("paint_white", prof, "y", (0, 0, 0), seg=36)
    m.revolve("paint_grey", [(-H / 2 - 0.1, R * 1.03), (-H / 2 + 0.35, R * 1.03)], "y", (0, 0, 0), seg=36)
    m.revolve("paint_grey", [(H / 2 - 0.3, R * 1.03), (H / 2 + 0.05, R * 1.03)], "y", (0, 0, 0), seg=36)
    m.revolve("paint_grey", [(H / 2, R * 1.0), (H / 2, 0.0)], "y", (0, 0, 0), seg=36)  # roof disk
    m.revolve("steel", [(H / 2 + 0.0, 0.5), (H / 2 + 0.28, 0.4), (H / 2 + 0.3, 0.0)], "y", (0, 0, 0), seg=16)
    # windows around the rotunda drum
    for k in range(10):
        a = math.radians(36 * k + 18)
        x, z = (R + 0.008) * math.sin(a), (R + 0.008) * math.cos(a)
        t = np.array([math.cos(a), 0, -math.sin(a)])
        up = np.array([0, 1.0, 0])
        c = np.array([x, 0.2, z])
        q = [c - t * 0.5 - up * 0.5, c + t * 0.5 - up * 0.5, c + t * 0.5 + up * 0.5, c - t * 0.5 + up * 0.5]
        m.quad("glass", *q, n=(math.sin(a), 0, math.cos(a)))
    # door frame on the wall side (+Z) and an intake collar where the tunnel enters (-Z)
    m.box("steel", (0, -0.45, R + 0.02), (1.6, 2.0, 0.06))
    return m


def main():
    for f in (section, cab, column, rotunda):
        m = f()
        tris = m.write_glb(os.path.join(OUT, m.name + ".glb"))
        print(f"{m.name:12s} {tris} tris")


if __name__ == "__main__":
    main()
