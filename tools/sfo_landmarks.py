"""SFO landmark architecture as GLB models (called from make_models.main()).

Authored for src/render/landmarks.rs, which tiles / scales them onto the baked KSFO terminal footprints.
Conventions (metres, +Y up):
  * wall-like tiles (sfo_cw_*, sfo_fins, sfo_canopy, sfo_ltr_*): +X runs along the wall, +Z points OUT of the building,
    origin on the wall line at the tile centre, y=0 at the tile's base level.
  * roof sections (sfo_it_roof, sfo_vault, *_gable): +X points across the span (towards the landside), +Z runs along the
    building, origin at the eave level (y=0 is the top of the extruded box) in the middle of the span.
  * ridge / step tiles run along X, cross-section in Z.
Everything is generated from parameters (span, rise, length, truss depth, ...), so other terminals can be dressed the same way.
"""
import math
import numpy as np
from make_models import Model, MATS

MATS.update({
    "sfo_white": ((0.93, 0.94, 0.95, 1), 0.38, 0.30, (0, 0, 0)),
    "sfo_truss": ((0.90, 0.91, 0.93, 1), 0.42, 0.45, (0, 0, 0)),
    "sfo_roof": ((0.86, 0.87, 0.88, 1), 0.58, 0.06, (0, 0, 0)),
    "sfo_concrete": ((0.76, 0.76, 0.74, 1), 0.85, 0.0, (0, 0, 0)),
    "sfo_glass": ((0.055, 0.105, 0.14, 1), 0.05, 0.75, (1.0, 0.82, 0.55)),
    "sfo_skylight": ((0.22, 0.36, 0.45, 1), 0.06, 0.6, (0.75, 0.9, 1.0)),
    "sfo_mullion": ((0.72, 0.74, 0.77, 1), 0.35, 0.85, (0, 0, 0)),
    "sfo_letter": ((0.96, 0.97, 0.99, 1), 0.45, 0.10, (1.0, 1.0, 1.0)),
    "sfo_soffit": ((0.90, 0.88, 0.80, 1), 0.5, 0.0, (1.0, 0.88, 0.62)),
    "sfo_slit": ((0.02, 0.025, 0.03, 1), 0.3, 0.2, (0, 0, 0)),
})


def tube(m, mat, p0, p1, r, seg=6):
    m.cyl(mat, p0, p1, r, seg=seg, cap=True)


# --------------------------------------------------------------------------------------------------
# arched roof sections
# --------------------------------------------------------------------------------------------------
def arch_y(u, rise, a=0.78, b=1.15):
    return rise * np.sin(np.pi * np.clip(u, 0, 1) ** a) ** b


def roof_section(name, W, rise, L=12.0, dmin=0.8, dmax=2.2, panels=24, sky_w=6.0, chord=0.26, truss=True):
    """Barrel/'seagull' roof bay: membrane deck on an arched profile, exposed white lattice rib on top at z=0,
    glazed skylight ridge along the crest. Eave at y=0 on both sides (x=+-W/2)."""
    m = Model(name)
    N = panels
    xs = np.linspace(-W / 2, W / 2, N + 1)
    u = (xs + W / 2) / W
    yd = arch_y(u, rise) + 0.14
    zl = L / 2 + 0.6
    # deck (outward = up)
    zs = np.array([-zl, 0.0, zl])
    P = np.zeros((N + 1, 3, 3))
    for i in range(N + 1):
        for j, z in enumerate(zs):
            P[i, j] = (xs[i], yd[i], z)
    UV = np.zeros((N + 1, 3, 2))
    UV[:, :, 0] = (xs[:, None] + W / 2) / 6.0
    UV[:, :, 1] = zs[None, :] / 6.0
    m.grid("sfo_roof", P, UV, ref=np.array([(0, -50, 0)] * (N + 1)))
    # eave fascia beams
    for sx in (-1, 1):
        m.box("sfo_white", (sx * (W / 2 - 0.15), 0.5, 0), (0.6, 1.0, L + 1.2))
    # longitudinal purlins just under the lattice joints keep bays readable from the side
    # exposed lattice rib at z=0
    if truss:
        d = dmin + (dmax - dmin) * np.sin(np.pi * u)
        B = [(xs[i], yd[i] + 0.05, 0.0) for i in range(N + 1)]
        T = [(xs[i], yd[i] + d[i], 0.0) for i in range(N + 1)]
        for i in range(N):
            tube(m, "sfo_truss", T[i], T[i + 1], chord, 8)
            tube(m, "sfo_truss", B[i], B[i + 1], chord * 0.8, 8)
            if i % 2 == 0:
                tube(m, "sfo_truss", T[i], B[i + 1], chord * 0.4, 6)
            else:
                tube(m, "sfo_truss", B[i], T[i + 1], chord * 0.4, 6)
        for i in range(0, N + 1, 2):
            tube(m, "sfo_truss", T[i], B[i], chord * 0.35, 6)
    # skylight ridge along the crest
    uc = 0.5 ** (1 / 0.78)
    xc = -W / 2 + W * uc
    sk = np.linspace(xc - sky_w / 2, xc + sky_w / 2, 7)
    Pk = np.zeros((7, 2, 3))
    for i, x in enumerate(sk):
        yy = arch_y((x + W / 2) / W, rise) + 0.14 + 0.35 + 0.35 * (1 - ((i - 3) / 3.0) ** 2)
        Pk[i, 0] = (x, yy, -L / 2)
        Pk[i, 1] = (x, yy, L / 2)
    m.grid("sfo_skylight", Pk, ref=np.array([(0, -50, 0)] * 7))
    for sgn in (-1, 1):
        x = xc + sgn * sky_w / 2
        yy = arch_y((x + W / 2) / W, rise) + 0.14
        m.box("sfo_white", (x, yy + 0.25, 0), (0.28, 0.5, L + 0.2))
    yy = [arch_y((x + W / 2) / W, rise) + 0.14 + 0.35 + 0.37 * (1 - ((i - 3) / 3.0) ** 2) for i, x in enumerate(sk)]
    for k in range(1, 4):  # transverse glazing bars
        z = -L / 2 + k * L / 4
        for i in range(6):
            tube(m, "sfo_white", (sk[i], yy[i], z), (sk[i + 1], yy[i + 1], z), 0.05, 5)
    # longitudinal glazing bars
    for i in (1, 3, 5):
        yy = arch_y((sk[i] + W / 2) / W, rise) + 0.14 + 0.37 + 0.37 * (1 - ((i - 3) / 3.0) ** 2)
        tube(m, "sfo_white", (sk[i], yy, -L / 2), (sk[i], yy, L / 2), 0.05, 5)
    return m


def roof_gable(name, W, rise, mullion_step=2.4):
    """Glazed end wall that closes the vault under the arch (faces both +Z and -Z)."""
    m = Model(name)
    N = 24
    xs = np.linspace(-W / 2, W / 2, N + 1)
    u = (xs + W / 2) / W
    yd = arch_y(u, rise) + 0.1
    for off, nz in ((0.0, 1.0), (-0.08, -1.0)):
        for i in range(N):
            a = (xs[i], 0.0, off)
            b = (xs[i + 1], 0.0, off)
            c = (xs[i + 1], yd[i + 1], off)
            d = (xs[i], yd[i], off)
            m.quad("sfo_glass", a, b, c, d, n=(0, 0, nz))
    # mullions + transom
    k = 0
    x = -W / 2 + mullion_step
    while x < W / 2 - 0.5:
        h = arch_y((x + W / 2) / W, rise) + 0.1
        m.box("sfo_mullion", (x, h / 2, 0.0), (0.14, h, 0.3))
        x += mullion_step
    m.box("sfo_mullion", (0, rise * 0.45, 0.0), (W, 0.12, 0.28))
    return m


# --------------------------------------------------------------------------------------------------
# curtain wall, canopy, fins, columns, letters
# --------------------------------------------------------------------------------------------------
def curtain_wall(name, H, L=12.0):
    m = Model(name)
    m.box("sfo_concrete", (0, 0.55, 0), (L, 1.1, 0.5))
    gh = H - 1.1 - 0.7
    m.box("sfo_glass", (0, 1.1 + gh / 2, 0.0), (L, gh, 0.1))
    m.box("sfo_white", (0, H - 0.35, 0.05), (L, 1.05, 0.7))  # head beam / parapet
    for k in range(int(L / 1.5)):
        x = -L / 2 + k * 1.5
        m.box("sfo_mullion", (x, 1.1 + gh / 2, 0.14), (0.1, gh, 0.30))
    yy = 1.1 + 3.9
    while yy < H - 1.0:
        m.box("sfo_mullion", (0, yy, 0.12), (L, 0.12, 0.26))
        yy += 3.9
    return m


def fins(name, Hf=17.0, L=6.0, pitch=0.5, depth=2.2):
    """Brise-soleil: vertical white bars hung on rails in front of the glass."""
    m = Model(name)
    n = int(round(L / pitch))
    for k in range(n):
        x = -L / 2 + (k + 0.5) * pitch
        m.box("sfo_white", (x, Hf / 2, 0.0), (0.17, Hf, 0.62))
    for y in (0.15, Hf * 0.33, Hf * 0.66, Hf - 0.15):
        m.box("sfo_truss", (0, y, 0.0), (L, 0.2, 0.3))
    m.box("sfo_truss", (-L / 2 + 0.1, Hf / 2, -depth / 2), (0.14, 0.14, depth))
    for y in (0.3, Hf - 0.3):
        m.box("sfo_truss", (-L / 2 + 0.1, y, -depth / 2), (0.16, 0.16, depth))
    return m


def canopy(name, L=6.0, D=7.0):
    m = Model(name)
    m.box("sfo_white", (0, 0.0, D / 2), (L, 0.5, D))
    m.box("sfo_white", (0, -0.45, D - 0.15), (L, 1.2, 0.3))   # downturned fascia
    m.box("sfo_soffit", (0, -0.27, D - 1.0), (L, 0.04, 0.8))  # warm soffit light strip
    return m


def column(name, H=13.0):
    m = Model(name)
    prof = [(0.0, 0.6), (0.4, 0.6), (0.55, 0.42), (H - 0.8, 0.40), (H - 0.7, 0.62), (H + 0.3, 0.64)]
    m.revolve("sfo_white", prof, "y", (0, 0, 0), seg=16)
    return m


FONT = {
    "S": [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
    "A": [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
    "N": ["#...#", "##..#", "#.#.#", "#.#.#", "#..##", "#...#", "#...#"],
    "F": ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
    "R": ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
    "C": [".####", "#....", "#....", "#....", "#....", "#....", ".####"],
    "I": [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
    "O": [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
    "T": ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
    "E": ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
    "L": ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
}
LETTER_PX = 0.7
LETTER_PITCH = 6.0 * LETTER_PX
TEXT = "SAN FRANCISCO INTERNATIONAL"


def letter(ch):
    """Block letter built from merged pixel runs, standing on y=0, centred on x=0, back face at z=0."""
    m = Model("sfo_ltr_" + ch)
    p = LETTER_PX
    rows = FONT[ch]
    for r, row in enumerate(rows):
        y = (6 - r) * p + p / 2
        c = 0
        while c < 5:
            if row[c] == "#":
                c2 = c
                while c2 + 1 < 5 and row[c2 + 1] == "#":
                    c2 += 1
                x0 = (c - 2.5) * p
                x1 = (c2 + 1 - 2.5) * p
                m.box("sfo_letter", ((x0 + x1) / 2, y, 0.22), (x1 - x0, p, 0.44))
                c = c2 + 1
            else:
                c += 1
    for x in (-1.5 * p, 1.5 * p):  # stand-offs back to the glass
        m.box("sfo_mullion", (x, 3.5 * p, -0.35), (0.1, 0.1, 0.7))
    return m


# --------------------------------------------------------------------------------------------------
# generic roof dressing: skylight ridge tile + stepped terrace tile
# --------------------------------------------------------------------------------------------------
def ridge(name="sfo_ridge", L=6.0, W=5.0, H=1.7):
    m = Model(name)
    base = 0.45
    m.box("sfo_white", (0, base / 2, 0), (L, base, W))
    prof = [(-W / 2 + 0.2, base), (W / 2 - 0.2, base), (W / 2 - 0.2, base + 0.2), (0.0, H), (-W / 2 + 0.2, base + 0.2)]
    m.prism("sfo_skylight", prof, -L / 2, L / 2, crease=10.0)
    tube(m, "sfo_white", (-L / 2, H + 0.02, 0), (L / 2, H + 0.02, 0), 0.1, 6)
    for x in (-L / 2 + 0.05, 0.0):
        tube(m, "sfo_white", (x, base + 0.2, -W / 2 + 0.2), (x, H, 0), 0.06, 5)
        tube(m, "sfo_white", (x, base + 0.2, W / 2 - 0.2), (x, H, 0), 0.06, 5)
    return m


def step_tile(name="sfo_step", L=6.0):
    m = Model(name)
    m.box("sfo_concrete", (0, 0.65, 0), (L, 1.3, 14.0))
    m.box("sfo_white", (0, 1.35, 0), (L, 0.15, 14.2))
    m.box("sfo_glass", (0, 1.3 + 0.55, 0.0), (L, 1.1, 8.0))
    for k in range(4):
        m.box("sfo_mullion", (-L / 2 + k * 1.5, 1.85, 4.05), (0.1, 1.1, 0.12))
        m.box("sfo_mullion", (-L / 2 + k * 1.5, 1.85, -4.05), (0.1, 1.1, 0.12))
    m.box("sfo_white", (0, 2.55, 0), (L, 0.3, 9.6))
    return m


# --------------------------------------------------------------------------------------------------
# control tower shaft: tapered white concrete cylinder with vertical slits and expansion bands
# --------------------------------------------------------------------------------------------------
def tower_shaft(name="sfo_tower_shaft", H=64.8, r0=6.9, r1=4.7, nslit=16):
    m = Model(name)
    rr = lambda y: r0 + (r1 - r0) * y / H
    prof = [(0.0, r0 + 0.5), (1.5, r0 + 0.25)] + [(y, rr(y)) for y in np.linspace(3.0, H, 14)]
    m.revolve("sfo_concrete", prof, "y", (0, 0, 0), seg=32)
    # protruding expansion bands
    for y in np.arange(9.0, H - 3, 9.0):
        for ya, yb in ((y, y + 0.55),):
            m.revolve("sfo_white", [(ya, rr(ya) + 0.16), (yb, rr(yb) + 0.16)], "y", (0, 0, 0), seg=32)
    # slits
    groups = [(3.2, 20.0), (22.8, 40.0), (42.8, 61.0)]
    for k in range(nslit):
        th = 2 * math.pi * (k + 0.5) / nslit
        for (ya, yb) in groups:
            hw = 0.26
            pts = []
            for (y, s) in ((ya, -1), (ya, 1), (yb, 1), (yb, -1)):
                r = rr(y) + 0.07
                a = th + s * hw / r
                pts.append((r * math.sin(a), y, r * math.cos(a)))
            nrm = (math.sin(th), 0.0, math.cos(th))
            m.quad("sfo_slit", pts[0], pts[1], pts[2], pts[3], n=nrm)
    return m


def build_all():
    out = []
    # IT main-hall roof: 70 m span nominal, 14 m rise, deep exposed trusses; scaled in X to the footprint width
    out.append(roof_section("sfo_it_roof", 70.0, 13.0, L=12.0, dmin=1.0, dmax=3.2, panels=28, sky_w=7.0, chord=0.32))
    out.append(roof_gable("sfo_it_gable", 70.0, 13.0))
    # concourse vault (boarding areas A / G)
    out.append(roof_section("sfo_vault", 44.0, 5.5, L=12.0, dmin=0.5, dmax=1.3, panels=20, sky_w=5.0, chord=0.18))
    out.append(roof_gable("sfo_vault_gable", 44.0, 5.5, mullion_step=2.2))
    for h in (20, 22, 25, 40):
        out.append(curtain_wall("sfo_cw_%d" % h, float(h)))
    out.append(fins("sfo_fins"))
    out.append(canopy("sfo_canopy"))
    out.append(column("sfo_column"))
    for ch in sorted(set(TEXT.replace(" ", ""))):
        out.append(letter(ch))
    out.append(ridge())
    out.append(step_tile())
    out.append(tower_shaft())
    return out
