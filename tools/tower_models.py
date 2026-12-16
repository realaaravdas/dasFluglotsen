"""Control-tower cab furniture + shell as GLB models (called from make_models.main()).

All static pieces are authored in *cab-local* coordinates for a reference cab radius R0 = 9 m (metres, +Y up,
forward / runway side = -Z, origin = cab floor centre). The renderer draws them with an (s,1,s) scale, s = r / R0,
so everything proportional to the cab radius follows. Console bays are authored in *bay-local* coordinates:
origin on the floor at the bay's arc centre (radius E0 = 0.84*R0), outward (window side) = -Z, operator = +Z.
Draw a bay with yaw = bay bearing in degrees (same convention as the aircraft / vehicles)."""
import math
import numpy as np
from make_models import Model, MATS, norm
from vehicles import loft, stripe, rbody

R0 = 9.0
N_PANE = 20
E0 = 0.84 * R0          # console arc radius  (7.56)

MATS.update({
    "carpet_a": ((0.395, 0.41, 0.44, 1), 0.97, 0.0, (0, 0, 0)),
    "carpet_b": ((0.38, 0.395, 0.425, 1), 0.97, 0.0, (0, 0, 0)),
    "carpet_c": ((0.405, 0.415, 0.445, 1), 0.97, 0.0, (0, 0, 0)),
    "carpet_d": ((0.335, 0.345, 0.385, 1), 0.96, 0.0, (0, 0, 0)),     # slightly cooler / darker tile (batch variation)
    "carpet_e": ((0.440, 0.438, 0.445, 1), 0.96, 0.0, (0, 0, 0)),     # lighter, warmer tile
    "carpet_worn": ((0.300, 0.312, 0.345, 1), 0.88, 0.0, (0, 0, 0)),  # trodden-down tile on the main walkways
    "floor_dark": ((0.05, 0.055, 0.06, 1), 0.9, 0.1, (0, 0, 0)),
    "wall_paint": ((0.74, 0.75, 0.74, 1), 0.8, 0.0, (0, 0, 0)),
    "wall_panel": ((0.46, 0.49, 0.53, 1), 0.55, 0.15, (0, 0, 0)),
    "trim_dark": ((0.09, 0.10, 0.12, 1), 0.5, 0.4, (0, 0, 0)),
    "mullion": ((0.13, 0.14, 0.16, 1), 0.4, 0.6, (0, 0, 0)),
    "ceil_tile": ((0.80, 0.81, 0.80, 1), 0.95, 0.0, (0, 0, 0)),
    "ceil_grid": ((0.62, 0.64, 0.66, 1), 0.5, 0.4, (0, 0, 0)),
    "light_panel": ((0.95, 0.97, 1.0, 1), 0.3, 0.0, (0.85, 0.92, 1.0)),
    "light_warm": ((1.0, 0.9, 0.7, 1), 0.3, 0.0, (1.0, 0.82, 0.55)),
    "light_cyan": ((0.2, 0.85, 1.0, 1), 0.3, 0.0, (0.2, 0.8, 1.0)),
    "light_blue": ((0.3, 0.5, 1.0, 1), 0.3, 0.0, (0.2, 0.4, 1.0)),
    "console_top": ((0.21, 0.225, 0.255, 1), 0.22, 0.1, (0, 0, 0)),
    "console_body": ((0.50, 0.53, 0.57, 1), 0.55, 0.2, (0, 0, 0)),
    "console_kick": ((0.025, 0.025, 0.03, 1), 0.8, 0.0, (0, 0, 0)),
    "monitor_shell": ((0.20, 0.21, 0.24, 1), 0.45, 0.5, (0, 0, 0)),
    "bezel": ((0.015, 0.015, 0.02, 1), 0.3, 0.3, (0, 0, 0)),
    "keyboard": ((0.06, 0.065, 0.075, 1), 0.6, 0.1, (0, 0, 0)),
    "keycap": ((0.20, 0.21, 0.23, 1), 0.6, 0.0, (0, 0, 0)),
    "strip_white": ((0.92, 0.92, 0.88, 1), 0.7, 0.0, (0, 0, 0)),
    "strip_blue": ((0.55, 0.75, 0.95, 1), 0.7, 0.0, (0, 0, 0)),
    "strip_pink": ((0.95, 0.65, 0.72, 1), 0.7, 0.0, (0, 0, 0)),
    "strip_yellow": ((0.96, 0.88, 0.45, 1), 0.7, 0.0, (0, 0, 0)),
    "ink": ((0.04, 0.04, 0.05, 1), 0.8, 0.0, (0, 0, 0)),
    "chair_mesh": ((0.06, 0.07, 0.09, 1), 0.95, 0.0, (0, 0, 0)),
    "chair_seat": ((0.10, 0.14, 0.20, 1), 0.9, 0.0, (0, 0, 0)),
    "chair_plastic": ((0.04, 0.045, 0.05, 1), 0.55, 0.1, (0, 0, 0)),
    "wood_walnut": ((0.36, 0.23, 0.14, 1), 0.5, 0.0, (0, 0, 0)),
    "granite": ((0.09, 0.10, 0.11, 1), 0.18, 0.2, (0, 0, 0)),
    "cream": ((0.90, 0.89, 0.85, 1), 0.5, 0.0, (0, 0, 0)),
    "ceramic": ((0.95, 0.95, 0.93, 1), 0.2, 0.0, (0, 0, 0)),
    "terracotta": ((0.60, 0.29, 0.17, 1), 0.85, 0.0, (0, 0, 0)),
    "soil": ((0.10, 0.07, 0.045, 1), 0.95, 0.0, (0, 0, 0)),
    "leaf_a": ((0.30, 0.62, 0.27, 1), 0.7, 0.0, (0, 0, 0)),
    "leaf_b": ((0.40, 0.70, 0.30, 1), 0.7, 0.0, (0, 0, 0)),
    "rack_plate": ((0.55, 0.57, 0.60, 1), 0.4, 0.7, (0, 0, 0)),
    "rack_body": ((0.10, 0.11, 0.13, 1), 0.45, 0.4, (0, 0, 0)),
    "jug_blue": ((0.30, 0.58, 0.90, 1), 0.1, 0.0, (0.05, 0.12, 0.2)),
    "hair": ((0.12, 0.09, 0.07, 1), 0.85, 0.0, (0, 0, 0)),
    "shirt_white": ((0.88, 0.89, 0.91, 1), 0.8, 0.0, (0, 0, 0)),
    "red_gloss": ((0.80, 0.07, 0.06, 1), 0.3, 0.1, (0, 0, 0)),
    "light_red_dim": ((0.8, 0.1, 0.08, 1), 0.3, 0.0, (0.5, 0.05, 0.04)),
    "door_steel": ((0.34, 0.37, 0.40, 1), 0.42, 0.35, (0, 0, 0)),
    "stair_void": ((0.012, 0.012, 0.014, 1), 0.95, 0.0, (0, 0, 0)),
    "safety_yellow": ((0.92, 0.72, 0.10, 1), 0.6, 0.0, (0, 0, 0)),
})


# ---------------------------------------------------------------------------------------------------------------
#  helpers
# ---------------------------------------------------------------------------------------------------------------
def rot_mat(rx=0.0, ry=0.0, rz=0.0):
    """Rotation: pitch about X, then yaw about Y, then roll about Z (degrees), as R = Ry Rx Rz."""
    rx, ry, rz = map(math.radians, (rx, ry, rz))
    Rx = np.array([[1, 0, 0], [0, math.cos(rx), -math.sin(rx)], [0, math.sin(rx), math.cos(rx)]])
    Ry = np.array([[math.cos(ry), 0, math.sin(ry)], [0, 1, 0], [-math.sin(ry), 0, math.cos(ry)]])
    Rz = np.array([[math.cos(rz), -math.sin(rz), 0], [math.sin(rz), math.cos(rz), 0], [0, 0, 1]])
    return Ry @ Rx @ Rz


BEVEL = 0.0065      # default edge radius (m) of boxes: catches a highlight like a real moulded / folded edge


def obox(m, mat, c, s, rx=0.0, ry=0.0, rz=0.0, bevel=None):
    """Oriented box centred at c, size s=(x,y,z); engine-style rotation (pitch, yaw, roll in degrees).
    Edges are rounded by `bevel` metres (default BEVEL, automatically limited by the box size; 0 = sharp): each edge becomes a
    strip whose vertex normals swing from one face normal to the other, each corner a triangle, so edges shade as soft radii."""
    R = rot_mat(rx, ry, rz)
    h = np.array([s[0] / 2, s[1] / 2, s[2] / 2], float)
    c = np.asarray(c, float)
    b = BEVEL if bevel is None else bevel
    b = min(b, 0.22 * 2 * float(h.min()))
    if 2 * float(h.min()) < 0.014:
        b = 0.0
    uv4 = [(0, 0), (1, 0), (1, 1), (0, 1)]
    if b <= 1e-5:
        hx, hy, hz = h
        faces = [
            ((-hx, -hy, hz), (hx, -hy, hz), (hx, hy, hz), (-hx, hy, hz), (0, 0, 1)),
            ((hx, -hy, -hz), (-hx, -hy, -hz), (-hx, hy, -hz), (hx, hy, -hz), (0, 0, -1)),
            ((hx, -hy, hz), (hx, -hy, -hz), (hx, hy, -hz), (hx, hy, hz), (1, 0, 0)),
            ((-hx, -hy, -hz), (-hx, -hy, hz), (-hx, hy, hz), (-hx, hy, -hz), (-1, 0, 0)),
            ((-hx, hy, hz), (hx, hy, hz), (hx, hy, -hz), (-hx, hy, -hz), (0, 1, 0)),
            ((-hx, -hy, -hz), (hx, -hy, -hz), (hx, -hy, hz), (-hx, -hy, hz), (0, -1, 0)),
        ]
        for a, bb, d, e, n in faces:
            P = [c + R @ np.array(p) for p in (a, bb, d, e)]
            m.add_tris(mat, P, [R @ np.array(n)] * 4, uv4, [0, 1, 2, 0, 2, 3])
        return
    E = np.eye(3)

    def W(v):
        return c + R @ np.asarray(v, float)

    def Nw(v):
        return R @ np.asarray(v, float)

    # flat faces, shrunk by b along both tangential axes
    for ax in range(3):
        t1, t2 = [k for k in range(3) if k != ax][:2]
        for sg in (-1, 1):
            pts = []
            for (u1, u2) in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                v = np.zeros(3)
                v[ax] = sg * h[ax]
                v[t1] = u1 * (h[t1] - b)
                v[t2] = u2 * (h[t2] - b)
                pts.append(W(v))
            nrm = Nw(E[ax] * sg)
            m.add_tris(mat, pts, [nrm] * 4, uv4, [0, 1, 2, 0, 2, 3])
    # edge strips between neighbouring faces
    for a1 in range(3):
        for a2 in range(a1 + 1, 3):
            a3 = 3 - a1 - a2
            for s1 in (-1, 1):
                for s2 in (-1, 1):
                    pts, nrms = [], []
                    for (face, t) in ((1, -1), (1, 1), (2, 1), (2, -1)):
                        v = np.zeros(3)
                        if face == 1:
                            v[a1] = s1 * h[a1]
                            v[a2] = s2 * (h[a2] - b)
                            nrms.append(Nw(E[a1] * s1))
                        else:
                            v[a1] = s1 * (h[a1] - b)
                            v[a2] = s2 * h[a2]
                            nrms.append(Nw(E[a2] * s2))
                        v[a3] = t * (h[a3] - b)
                        pts.append(W(v))
                    m.add_tris(mat, pts, nrms, uv4, [0, 1, 2, 0, 2, 3])
    # corner triangles
    for sx in (-1, 1):
        for sy in (-1, 1):
            for sz in (-1, 1):
                sgn = (sx, sy, sz)
                pts, nrms = [], []
                for ax in range(3):
                    v = np.array([sgn[k] * (h[k] - b) for k in range(3)], float)
                    v[ax] = sgn[ax] * h[ax]
                    pts.append(W(v))
                    nrms.append(Nw(E[ax] * sgn[ax]))
                m.add_tris(mat, pts, nrms, [(0, 0), (1, 0), (0, 1)], [0, 1, 2])


def disc(m, mat, c, r, y_up=True, seg=16, h=0.0):
    """Flat disc (and optional short cylinder wall of height h going downward)."""
    c = np.asarray(c, float)
    ring = [c + (math.cos(a) * r, 0, math.sin(a) * r) for a in np.linspace(0, 2 * math.pi, seg, endpoint=False)]
    m.poly_flat(mat, ring, (0, 1 if y_up else -1, 0))
    if h > 0:
        m.cyl(mat, c + (0, -h, 0), c, r, seg=seg, cap=False)


def tube(m, mat, p0, p1, r, seg=8):
    m.cyl(mat, p0, p1, r, seg=seg)


def pmap_world(rho, th):
    a = math.radians(th)
    return rho * math.sin(a), -rho * math.cos(a)


def pmap_bay(rho, th):
    a = math.radians(th)
    return rho * math.sin(a), -(rho * math.cos(a) - E0)


def sector_solid(m, mat, r0, r1, a0, a1, y0, y1, n=8, pm=pmap_bay, caps=True, bottom=False):
    ths = np.linspace(a0, a1, n + 1)
    def pt(rho, th, y):
        x, z = pm(rho, th)
        return (x, y, z)
    # top
    P = np.array([[pt(r0, th, y1), pt(r1, th, y1)] for th in ths])
    m.grid(mat, P, closed=False, ref=np.array([[0, y0 - 1, 0]] * len(ths)) + P[:, 0] * np.array([1, 0, 1]))
    # outer wall (faces outward = larger rho)
    P = np.array([[pt(r1, th, y0), pt(r1, th, y1)] for th in ths])
    m.grid(mat, P, closed=False, ref=np.array([pt(r0, th, (y0 + y1) / 2) for th in ths]))
    # inner wall
    P = np.array([[pt(r0, th, y0), pt(r0, th, y1)] for th in ths])
    m.grid(mat, P, closed=False, ref=np.array([pt(r1, th, (y0 + y1) / 2) for th in ths]))
    if bottom:
        P = np.array([[pt(r0, th, y0), pt(r1, th, y0)] for th in ths])
        m.grid(mat, P, closed=False, ref=np.array([[*pt(r0, th, y1)] for th in ths]))
    if caps:
        for th, sg in ((a0, -1), (a1, 1)):
            q = [pt(r0, th, y0), pt(r1, th, y0), pt(r1, th, y1), pt(r0, th, y1)]
            a = math.radians(th)
            tang = np.array([math.cos(a), 0, math.sin(a)]) if pm is pmap_world else np.array([math.cos(a), 0, math.sin(a)])
            nz = np.array([sg * math.cos(a), 0, sg * math.sin(a)])
            if pm is pmap_bay:
                nz = np.array([sg * math.cos(a), 0, sg * math.sin(a)])
            m.poly_flat(mat, q, nz)


WIN_OFF = 180.0 / 20      # facet / mullion angular offset so a pane (not a mullion) is straight ahead


def annulus(m, mat, y, r0, r1, up=True, seg=40, a0=0.0, a1=360.0):
    for k in range(seg):
        t0, t1 = math.radians(a0 + (a1 - a0) * k / seg), math.radians(a0 + (a1 - a0) * (k + 1) / seg)
        q = [(r0 * math.sin(t0), y, -r0 * math.cos(t0)), (r1 * math.sin(t0), y, -r1 * math.cos(t0)),
             (r1 * math.sin(t1), y, -r1 * math.cos(t1)), (r0 * math.sin(t1), y, -r0 * math.cos(t1))]
        m.poly_flat(mat, q, (0, 1 if up else -1, 0))


def ring_surface(m, mat, profile, seg=40, flip=False):
    """Surface of revolution about the cab axis; profile = [(y, rho), ...]; normals point away from the axis unless flip."""
    angs = np.linspace(0, 2 * math.pi, seg + 1) + math.radians(WIN_OFF if seg == N_PANE else 0.0)
    P = np.array([[(rho * math.sin(a), y, -rho * math.cos(a)) for a in angs] for (y, rho) in profile])
    ref = np.array([(0, y, 0) for (y, rho) in profile])
    m.grid(mat, P, closed=True, ref=ref, flip=flip)


DOOR_DEG = 105.0          # balcony door bearing (matches sim::tower::BALCONY_DOOR_DEG)
DOOR_HALF = 4.4           # half opening angle (deg) cut out of the knee wall / sill at the door (about 0.64 m at r 8.4)


def ring_surface_cut(m, mat, profile, flip=False):
    """Like ring_surface (seg = N_PANE) but leaves the balcony-door opening free of wall."""
    ni = len(profile)
    for k in range(N_PANE):
        e0 = WIN_OFF + k * 360.0 / N_PANE
        e1 = e0 + 360.0 / N_PANE
        mid = 0.5 * (e0 + e1)
        half = 180.0 / N_PANE
        lo, hi = DOOR_DEG - DOOR_HALF, DOOR_DEG + DOOR_HALF
        spans = [(e0, e1)]
        if e0 < hi and e1 > lo:
            spans = [(a, b) for a, b in ((e0, min(e1, lo)), (max(e0, hi), e1)) if b - a > 0.2]
        for a, b in spans:
            angs = np.radians([a, b])
            P = []
            for (y, rho) in profile:
                row = []
                for t in angs:
                    r = rho * math.cos(math.radians(half)) / math.cos(t - math.radians(mid))
                    row.append((r * math.sin(t), y, -r * math.cos(t)))
                P.append(row)
            ref = np.array([(0, y, 0) for (y, rho) in profile])
            m.grid(mat, np.array(P), closed=False, ref=ref, flip=flip)


# ===============================================================================================================
#  1. floor: carpet tiles with seams, perimeter nosing, cable-trench gratings
# ===============================================================================================================
def build_floor():
    m = Model("tower_floor")
    RF = 8.32
    disc(m, "floor_dark", (0, -0.002, 0), RF + 0.02, seg=72)          # dark base shows through the seams
    ts = 0.6
    g = 0.0045
    mats = ("carpet_a", "carpet_b", "carpet_c", "carpet_d", "carpet_e", "carpet_a", "carpet_b")
    n = int(RF / ts) + 1
    rng = np.random.RandomState(7)
    for i in range(-n, n):
        for j in range(-n, n):
            x0, x1, z0, z1 = i * ts + g, (i + 1) * ts - g, j * ts + g, (j + 1) * ts - g
            cs = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]
            if max(math.hypot(*c) for c in cs) > RF - 0.12:
                continue
            mat = mats[(i * 7 + j * 3 + int(rng.randint(0, 7))) % 7] if (i + j) % 2 else mats[(i + j * 5 + int(rng.randint(0, 7))) % 7]
            # worn walkways: tiles along the aisle from the back of the cab to the consoles and along the door route are trodden down
            cxm, czm = (x0 + x1) / 2, (z0 + z1) / 2
            if abs(cxm) < 0.9 and czm > -6.0 or (0.0 < cxm < 8.0 and abs(czm - 0.27 * cxm) < 0.6 and rng.rand() < 0.8):
                mat = "carpet_worn"
            m.quad(mat, (x0, 0.004, z0), (x0, 0.004, z1), (x1, 0.004, z1), (x1, 0.004, z0), n=(0, 1, 0))
    # perimeter: dark rubber walkway strip along the glass + alu nosing between carpet and walkway
    annulus(m, "floor_dark", 0.006, RF - 0.30, RF, seg=72)
    annulus(m, "alu", 0.009, RF - 0.31, RF - 0.28, seg=72)
    ring_surface(m, "alu", [(0.0, RF - 0.28), (0.009, RF - 0.28)], seg=72)
    # cable-trench gratings in front of the console horseshoe: recessed channel, alu frame rails, grating bars across it
    for a in range(-90, 91, 29):
        a0, a1 = a - 12.0, a + 12.0
        annulus(m, "floor_dark", 0.0075, E0 - 0.86, E0 - 0.70, seg=12, a0=a0, a1=a1)
        for rr in (E0 - 0.875, E0 - 0.685):
            annulus(m, "alu", 0.0105, rr - 0.012, rr + 0.012, seg=12, a0=a0, a1=a1)
        for th in np.linspace(a0, a1, 25):
            t = math.radians(th)
            c = (math.sin(t) * (E0 - 0.78), 0.0090, -math.cos(t) * (E0 - 0.78))
            obox(m, "alu", c, (0.006, 0.004, 0.17), ry=-th, bevel=0.0)
    return m


# ===============================================================================================================
#  2. shell: knee wall, sills, mullions, header cassette, acoustic ceiling, light panels, HVAC, overhead pods
# ===============================================================================================================
Y_SILL, Y_TOP, Y_CEIL = 0.85, 3.15, 3.35
RB = 8.50
TILT = math.tan(math.radians(8.0))


def rv(y):
    return RB + (y - Y_SILL) * TILT


def build_shell():
    m = Model("tower_shell")
    # knee wall, inside face (kick plate, panel, grille band, top rail) -- normals point inward
    ring_surface_cut(m, "floor_dark", [(0.0, 8.34), (0.11, 8.34)], flip=True)
    ring_surface_cut(m, "wall_panel", [(0.11, 8.34), (0.74, 8.40)], flip=True)
    ring_surface_cut(m, "trim_dark", [(0.74, 8.40), (0.82, 8.42)], flip=True)
    ring_surface_cut(m, "alu", [(0.30, 8.335), (0.305, 8.335)], flip=True)
    # panel seams and louvres on the knee wall (per facet); the facet holding the balcony door stays bare
    for k in range(N_PANE):
        a = math.radians(k * 360 / N_PANE)
        dirn = np.array([math.sin(a), 0, -math.cos(a)])
        yaw = k * 360 / N_PANE
        if abs((yaw - DOOR_DEG + 180) % 360 - 180) < 12.0:
            continue
        base = dirn * 8.30
        obox(m, "trim_dark", base + (0, 0.42, 0), (0.014, 0.62, 0.014), ry=-yaw)
        w = 2 * 8.34 * math.tan(math.pi / N_PANE)
        if k % 2 == 0:  # HVAC / defroster louvres
            for q in range(5):
                obox(m, "console_kick", dirn * 8.29 + (0, 0.46 + q * 0.045, 0), (1.5, 0.014, 0.012), ry=-yaw)
        else:           # perforated acoustic panel
            for q in range(3):
                obox(m, "console_kick", dirn * 8.29 + (0, 0.2 + q * 0.2, 0), (w * 0.8, 0.07, 0.01), ry=-yaw)
    # window sill (aluminium, sloping outward), interrupted by the door
    gap_lo, gap_hi = DOOR_DEG - DOOR_HALF, DOOR_DEG + DOOR_HALF
    annulus(m, "alu", Y_SILL, 8.42, rv(Y_SILL) + 0.12, seg=N_PANE * 2, a0=WIN_OFF, a1=gap_lo)
    annulus(m, "alu", Y_SILL, 8.42, rv(Y_SILL) + 0.12, seg=N_PANE * 2, a0=gap_hi, a1=360 + WIN_OFF)
    ring_surface_cut(m, "alu", [(0.82, 8.42), (Y_SILL, 8.42)], flip=True)
    # slim canted mullions (every facet corner) + glazing bead rings
    for k in range(N_PANE):
        a = math.radians(k * 360 / N_PANE + WIN_OFF)
        y0, y1 = Y_SILL, Y_TOP
        r_lo, r_hi = rv(y0) / math.cos(math.pi / N_PANE), rv(y1) / math.cos(math.pi / N_PANE)
        p0 = np.array([math.sin(a) * r_lo, y0, -math.cos(a) * r_lo])
        p1 = np.array([math.sin(a) * r_hi, y1, -math.cos(a) * r_hi])
        stripe(m, "mullion", p0, p1, 0.07, 0.11)
    # header band + blind cassette + bottom rail ring
    ring_surface(m, "trim_dark", [(Y_TOP, rv(Y_TOP) / math.cos(math.pi / N_PANE) - 0.0), (Y_CEIL, rv(Y_TOP) / math.cos(math.pi / N_PANE) + 0.06)], seg=N_PANE, flip=True)
    ring_surface(m, "mullion", [(Y_TOP - 0.10, rv(Y_TOP - 0.1) / math.cos(math.pi / N_PANE) - 0.02), (Y_TOP, rv(Y_TOP) / math.cos(math.pi / N_PANE) - 0.02)], seg=N_PANE, flip=True)
    # ---- ceiling: dark acoustic tiles with a ceiling grid, recessed troffers, HVAC, detectors
    RC = rv(Y_TOP) / math.cos(math.pi / N_PANE) + 0.06
    for k in range(48):
        t0, t1 = 2 * math.pi * k / 48, 2 * math.pi * (k + 1) / 48
        ring = [(0, Y_CEIL, 0), (RC * math.sin(t0), Y_CEIL, -RC * math.cos(t0)), (RC * math.sin(t1), Y_CEIL, -RC * math.cos(t1))]
        m.poly_flat("ceil_tile", ring, (0, -1, 0))
    g = 0.6
    yg = Y_CEIL - 0.004
    for i in range(-14, 15):
        x = i * g
        if abs(x) >= RC - 0.2:
            continue
        zz = math.sqrt(RC * RC - x * x) - 0.1
        m.quad("ceil_grid", (x - 0.008, yg, -zz), (x + 0.008, yg, -zz), (x + 0.008, yg, zz), (x - 0.008, yg, zz), n=(0, -1, 0))
        m.quad("ceil_grid", (-zz, yg, x - 0.008), (-zz, yg, x + 0.008), (zz, yg, x + 0.008), (zz, yg, x - 0.008), n=(0, -1, 0))
    # troffers on concentric rows
    for rho, cnt, off in ((2.0, 6, 0.0), (4.2, 12, 0.13), (6.4, 18, 0.0)):
        for k in range(cnt):
            a = 2 * math.pi * (k + off) / cnt
            yaw = math.degrees(a)
            c = np.array([math.sin(a) * rho, Y_CEIL - 0.012, -math.cos(a) * rho])
            R = rot_mat(0, -yaw, 0)
            hw, hl = 0.30, 0.60
            fr = [c + R @ np.array(p) for p in ((-hw - 0.03, 0, hl + 0.03), (hw + 0.03, 0, hl + 0.03), (hw + 0.03, 0, -hl - 0.03), (-hw - 0.03, 0, -hl - 0.03))]
            m.poly_flat("ceil_grid", fr, (0, -1, 0))
            pl = [c + (0, -0.004, 0) + R @ np.array(p) for p in ((-hw, 0, hl), (hw, 0, hl), (hw, 0, -hl), (-hw, 0, -hl))]
            m.poly_flat("light_panel", pl, (0, -1, 0))
    # HVAC slot diffusers, smoke detectors, speakers
    for a_deg in (45, 135, 225, 315):
        a = math.radians(a_deg)
        c = np.array([math.sin(a) * 3.2, Y_CEIL - 0.015, -math.cos(a) * 3.2])
        obox(m, "rack_plate", c, (0.6, 0.02, 0.6), ry=-a_deg)
        for q in range(5):
            obox(m, "console_kick", c + (0, -0.012, 0), (0.5, 0.004, 0.02), ry=-a_deg + 90)
    for a_deg in (20, 100, 180, 260, 340):
        a = math.radians(a_deg)
        disc(m, "cream", (math.sin(a) * 5.3, Y_CEIL - 0.03, -math.cos(a) * 5.3), 0.055, y_up=False, seg=10, h=-0.03) if False else None
        m.revolve("cream", [(0, 0.001), (-0.03, 0.06), (-0.04, 0.05)], "y", (math.sin(a) * 5.3, Y_CEIL, -math.cos(a) * 5.3), seg=10)
    # light-gun / signal lamp housing above the front console
    obox(m, "trim_dark", (0, Y_CEIL - 0.19, -6.9), (0.62, 0.34, 0.5))
    obox(m, "console_kick", (0, Y_CEIL - 0.19, -6.9 - 0.26), (0.34, 0.2, 0.02))
    m.revolve("glass", [(0.0, 0.0), (0.02, 0.09), (0.05, 0.1)], "z", (0, Y_CEIL - 0.19, -7.18), seg=14)
    for sx in (-1, 1):
        tube(m, "steel", (sx * 0.2, Y_CEIL, -6.8), (sx * 0.2, Y_CEIL - 0.1, -6.8), 0.02)
    # ---- fire sprinkler heads, access hatch
    for a_deg in (60, 180, 300):
        a = math.radians(a_deg)
        m.revolve("steel", [(0, 0.001), (-0.02, 0.03), (-0.05, 0.012)], "y", (math.sin(a) * 4.8, Y_CEIL, -math.cos(a) * 4.8), seg=8)
    return m


def build_pod():
    """Overhead suspended instrument pod (wind / altimeter / RVR): housing + 3 recessed screen frames. Pod-local:
    centre at the hanging point, faces +Z (operator) tilted by the renderer (pitch +16)."""
    m = Model("tower_pod")
    obox(m, "trim_dark", (0, 0, 0), (2.34, 0.34, 0.20))
    for ox in (-0.76, 0.0, 0.76):
        obox(m, "bezel", (ox, -0.02, 0.1), (0.68, 0.24, 0.012))
    obox(m, "alu", (0, 0.172, 0.0), (2.34, 0.01, 0.2))
    for sx in (-0.9, 0.9):
        tube(m, "steel", (sx, 0.17, -0.03), (sx, 0.29, -0.03), 0.018)
        obox(m, "steel", (sx, 0.29, -0.03), (0.1, 0.02, 0.1))
    return m


# ===============================================================================================================
#  3. console bay (bay-local frame)
# ===============================================================================================================
TOP_Y = 0.745


def bay_base(m, full=True):
    a0, a1 = -14.5, 14.5
    r_in, r_out = E0 - 0.66, E0 + 0.50
    # worktop (dark laminate) with brushed-aluminium front edge and a soft cyan under-glow
    sector_solid(m, "console_top", r_in, r_out, a0, a1, TOP_Y - 0.045, TOP_Y, n=10)
    sector_solid(m, "alu", r_in - 0.012, r_in, a0, a1, TOP_Y - 0.05, TOP_Y + 0.004, n=10)
    # carcass: modesty panel (inner), outer back panel, toe kick
    sector_solid(m, "console_body", E0 - 0.47, E0 - 0.44, a0, a1, 0.12, TOP_Y - 0.045, n=10)
    sector_solid(m, "console_kick", E0 - 0.44, E0 - 0.40, a0, a1, 0.0, 0.12, n=10)
    sector_solid(m, "console_body", r_out - 0.04, r_out, a0, a1, 0.0, TOP_Y, n=10)
    sector_solid(m, "light_cyan", E0 - 0.472, E0 - 0.468, a0 + 0.3, a1 - 0.3, 0.115, 0.125, n=10)
    # modesty-panel detailing: shadow-gap reveals between the access panels, brushed rubbing rail, vent slots, finger pulls, screws
    for th in (-9.7, -3.2, 3.2, 9.7):
        sector_solid(m, "console_kick", E0 - 0.4735, E0 - 0.468, th - 0.06, th + 0.06, 0.13, TOP_Y - 0.05, n=2)
    sector_solid(m, "alu", E0 - 0.4755, E0 - 0.468, a0 + 0.2, a1 - 0.2, 0.395, 0.425, n=10)
    for th in (-6.5, 0.0, 6.5):
        for q in range(7):
            ang = th - 1.4 + q * 0.47
            c = np.array(pmap_bay(E0 - 0.472, ang))
            obox(m, "console_kick", (c[0], 0.19 + 0.0, c[1]), (0.012, 0.08, 0.004), ry=-ang, bevel=0.0)
        c = np.array(pmap_bay(E0 - 0.476, th))
        obox(m, "alu", (c[0], 0.56, c[1]), (0.16, 0.022, 0.012), ry=-th)
        for dy in (0.27, 0.62):
            for dth in (-2.0, 2.0):
                cc = np.array(pmap_bay(E0 - 0.472, th + dth))
                m.cyl("steel", (cc[0], dy, cc[1]), (cc[0], dy, cc[1] - 0.006), 0.006, seg=6) if False else None
    # bay dividers (flush with the neighbouring bay) with alu edge
    for th, sg in ((a0, -1), (a1, 1)):
        a = math.radians(th)
        c = np.array(pmap_bay(E0 + 0.02, th))
        obox(m, "console_body", (c[0], TOP_Y / 2 - 0.02, c[1]), (0.03, TOP_Y - 0.05, 1.0), ry=-th)
    # rear riser / raceway with switch strip
    sector_solid(m, "console_body", E0 + 0.35, r_out, a0, a1, TOP_Y, TOP_Y + 0.12, n=10)
    sector_solid(m, "console_top", E0 + 0.35, E0 + 0.395, a0, a1, TOP_Y + 0.12, TOP_Y + 0.135, n=10)
    # grommets
    for x in (-1.45, 1.45):
        x_, z_ = x, -0.15
        m.cyl("ink", (x_, TOP_Y + 0.001, z_), (x_, TOP_Y + 0.004, z_), 0.045, seg=12)
        m.cyl("steel", (x_, TOP_Y + 0.0041, z_), (x_, TOP_Y + 0.0045, z_), 0.05, seg=12) if False else None
    # raceway PTT / rocker switch row
    for i in range(-6, 7):
        if abs(i) < 1 and False:
            continue
        x = i * 0.22
        a = math.degrees(math.asin(min(1.0, x / (E0 + 0.43))))
        px, pz = pmap_bay(E0 + 0.37, a)
        obox(m, "light_green" if i % 3 == 0 else ("light_amber" if i % 3 == 1 else "ink"), (px, TOP_Y + 0.108, pz), (0.04, 0.012, 0.025), ry=-a)


def bay_workstation(m):
    # ---- main monitor (screen quad drawn by the renderer: centre (0,1.005,-0.136), pitch -10, 0.77 x 0.38)
    pit = -10.0
    obox(m, "bezel", (0, 0.99, -0.16), (0.84, 0.46, 0.034), rx=pit)
    obox(m, "monitor_shell", (0, 0.985, -0.207), (0.78, 0.40, 0.06), rx=pit)
    obox(m, "monitor_shell", (0, 0.985, -0.25), (0.34, 0.2, 0.03), rx=pit)
    obox(m, "alu", (0, 0.775, -0.145), (0.84, 0.025, 0.037), rx=pit)      # chin
    m.box("light_green", (0.38, 0.775, -0.123), (0.012, 0.008, 0.004))      # power LED
    # VESA arm: clamp, pole, elbow
    m.cyl("alu", (0, TOP_Y, -0.45), (0, 1.06, -0.45), 0.022, seg=10)
    obox(m, "alu", (0, TOP_Y + 0.12, -0.45), (0.07, 0.05, 0.1))
    tube(m, "alu", (0, 1.0, -0.45), (0, 0.99, -0.26), 0.016, seg=8)
    obox(m, "alu", (0, 0.99, -0.27), (0.1, 0.08, 0.04))
    # ---- keyboard, trackball, wrist rest
    obox(m, "keyboard", (0.02, TOP_Y + 0.016, 0.19), (0.46, 0.024, 0.17), rx=4)
    for r in range(5):
        for k in range(4):
            obox(m, "keycap", (0.02 - 0.17 + k * 0.113, TOP_Y + 0.033 - r * 0.0015, 0.123 + r * 0.03), (0.095, 0.008, 0.021), rx=4)
    obox(m, "keycap", (0.02, TOP_Y + 0.03, 0.24), (0.2, 0.008, 0.02), rx=4)
    obox(m, "keyboard", (0.02, TOP_Y + 0.008, 0.33), (0.46, 0.016, 0.07))            # wrist rest
    obox(m, "keyboard", (0.40, TOP_Y + 0.016, 0.2), (0.12, 0.024, 0.13))             # trackball base
    m.revolve("hub", [(0.0, 0.001), (0.026, 0.026), (0.052, 0.001)], "y", (0.40, TOP_Y + 0.03, 0.2), seg=10) if False else None
    m.revolve("light_blue", [(-0.001, 0.0), (0.0, 0.028)], "y", (0.40, TOP_Y + 0.045, 0.2), seg=10) if False else None
    m.revolve("ink", [(0.0, 0.001), (0.025, 0.026), (0.05, 0.001)], "y", (0.40, TOP_Y + 0.03, 0.2), seg=10)
    # ---- VCCS touch panel on a small stand (left): frame at (-0.82, .88, -0.10) yaw -14, pitch -24 (screen quad by the renderer)
    obox(m, "bezel", (-0.82, 0.885, -0.10), (0.34, 0.24, 0.03), rx=-24, ry=14)
    obox(m, "monitor_shell", (-0.82 + 0.02, 0.88, -0.125), (0.30, 0.2, 0.03), rx=-24, ry=14)
    obox(m, "alu", (-0.76, TOP_Y + 0.06, -0.13), (0.03, 0.12, 0.03), rx=-12, ry=14)
    obox(m, "alu", (-0.76, TOP_Y + 0.006, -0.1), (0.22, 0.012, 0.16), ry=14)
    # radio PTT buttons below the VCCS screen
    for i in range(6):
        obox(m, "light_green" if i % 2 == 0 else "light_amber", (-0.95 + i * 0.043, TOP_Y + 0.028, 0.0), (0.03, 0.012, 0.02), ry=14)
    # handset cradle (hook switch) + handset
    obox(m, "keyboard", (-1.72, TOP_Y + 0.04, 0.0), (0.09, 0.08, 0.2))
    obox(m, "ink", (-1.72, TOP_Y + 0.095, 0.0), (0.075, 0.04, 0.2), rx=-6)
    # ---- flight-strip rack (right): angled plate with rails, 8 strips with printed bars
    obox(m, "alu", (0.72, TOP_Y + 0.045, 0.03), (0.22, 0.02, 0.5), rx=18)
    for sg in (-1, 1):
        obox(m, "alu", (0.72 + sg * 0.115, TOP_Y + 0.06, 0.03), (0.012, 0.03, 0.5), rx=18)
    cols = ("strip_white", "strip_blue", "strip_pink", "strip_white", "strip_yellow", "strip_blue", "strip_white", "strip_pink")
    for i in range(8):
        z = 0.03 - 0.21 + i * 0.06
        y = TOP_Y + 0.062 + (-(z - 0.03)) * math.tan(math.radians(18)) * -1.0
        obox(m, cols[i], (0.72, TOP_Y + 0.068 + (z - 0.03) * -0.325 * -1.0 * -1.0, z), (0.18, 0.006, 0.05), rx=18)
        obox(m, "ink", (0.70, TOP_Y + 0.0725 + (z - 0.03) * 0.325 * -1.0 * -1.0 * -1.0, z), (0.1, 0.002, 0.008), rx=18)
    # ---- headset on a hook at the monitor edge
    obox(m, "alu", (0.45, 0.96, -0.22), (0.02, 0.1, 0.04))
    obox(m, "alu", (0.46, 0.91, -0.19), (0.04, 0.02, 0.07))
    for sg in (-1, 1):
        m.revolve("ink", [(-0.02, 0.001), (-0.02, 0.04), (0.02, 0.04), (0.02, 0.001)], "x", (0.46 + sg * 0.06, 0.82, -0.15), seg=10)
    tube(m, "ink", (0.40, 0.82, -0.15), (0.40, 0.9, -0.15), 0.008)
    tube(m, "ink", (0.52, 0.82, -0.15), (0.52, 0.9, -0.15), 0.008)
    tube(m, "ink", (0.40, 0.9, -0.15), (0.52, 0.9, -0.15), 0.008)
    tube(m, "ink", (0.40, 0.82, -0.15), (0.36, 0.74, -0.08), 0.005, seg=5)
    # ---- desk lamp (right): base, two arms, shade with warm LED
    lx = 1.48
    m.cyl("alu", (lx, TOP_Y, -0.1), (lx, TOP_Y + 0.02, -0.1), 0.07, seg=14)
    tube(m, "alu", (lx, TOP_Y + 0.02, -0.1), (lx - 0.12, TOP_Y + 0.36, -0.05), 0.012)
    tube(m, "alu", (lx - 0.12, TOP_Y + 0.36, -0.05), (lx - 0.34, TOP_Y + 0.42, 0.02), 0.012)
    m.revolve("paint_black", [(0, 0.03), (0.11, 0.075), (0.13, 0.08)], "x", (0, 0, 0), seg=1) if False else None
    obox(m, "paint_black", (lx - 0.36, TOP_Y + 0.42, 0.04), (0.2, 0.025, 0.09), rx=-18, rz=8)
    obox(m, "light_warm", (lx - 0.36, TOP_Y + 0.405, 0.05), (0.18, 0.008, 0.075), rx=-18, rz=8)
    obox(m, "ink", (lx + 0.04, TOP_Y + 0.025, -0.02), (0.05, 0.01, 0.04))      # dimmer pad
    m.cyl("light_amber", (lx + 0.04, TOP_Y + 0.031, -0.02), (lx + 0.04, TOP_Y + 0.034, -0.02), 0.012, seg=8)
    # ---- clutter: mug, notepad, pens, phone, sticky notes
    m.cyl("ceramic", (-1.55, TOP_Y, 0.32), (-1.55, TOP_Y + 0.095, 0.32), 0.04, seg=12)
    m.cyl("soil", (-1.55, TOP_Y + 0.09, 0.32), (-1.55, TOP_Y + 0.093, 0.32), 0.036, seg=12)
    tube(m, "ceramic", (-1.51, TOP_Y + 0.07, 0.32), (-1.5, TOP_Y + 0.03, 0.32), 0.01, seg=5)
    obox(m, "strip_white", (1.0, TOP_Y + 0.008, 0.32), (0.15, 0.012, 0.21), ry=12)
    obox(m, "strip_yellow", (1.0, TOP_Y + 0.016, 0.32), (0.14, 0.003, 0.2), ry=12)
    tube(m, "ink", (1.12, TOP_Y + 0.01, 0.25), (1.14, TOP_Y + 0.01, 0.35), 0.006, seg=5)
    obox(m, "strip_yellow", (-0.34, 1.18, -0.135), (0.07, 0.07, 0.003), rx=-10, rz=6)            # sticky notes on the bezel
    obox(m, "strip_pink", (-0.28, 1.19, -0.134), (0.06, 0.06, 0.003), rx=-10, rz=-9)
    # PTT foot pedal + cable boxes under the desk
    obox(m, "keyboard", (0.5, 0.03, 0.2), (0.16, 0.06, 0.1))
    obox(m, "keyboard", (0.5, 0.075, 0.2), (0.12, 0.012, 0.08), rx=12)
    # cables from the monitor arm down to the raceway
    tube(m, "ink", (0.01, 1.0, -0.3), (0.02, 0.8, -0.45), 0.005, seg=5)
    tube(m, "ink", (0.02, 0.8, -0.45), (0.05, TOP_Y + 0.09, -0.58), 0.005, seg=5)


def build_bay():
    m = Model("tower_bay")
    bay_base(m)
    bay_workstation(m)
    # secondary (ATIS / weather) monitor on the right of the main one: bezel only, screen quad by the renderer
    return m


def build_bay_wing():
    m = Model("tower_bay_wing")
    bay_base(m)
    lx = -1.3
    m.cyl("alu", (lx, TOP_Y, -0.1), (lx, TOP_Y + 0.02, -0.1), 0.07, seg=14)
    tube(m, "alu", (lx, TOP_Y + 0.02, -0.1), (lx + 0.12, TOP_Y + 0.36, -0.05), 0.012)
    tube(m, "alu", (lx + 0.12, TOP_Y + 0.36, -0.05), (lx + 0.34, TOP_Y + 0.42, 0.02), 0.012)
    obox(m, "paint_black", (lx + 0.36, TOP_Y + 0.42, 0.04), (0.2, 0.025, 0.09), rx=-18, rz=-8)
    obox(m, "light_warm", (lx + 0.36, TOP_Y + 0.405, 0.05), (0.18, 0.008, 0.075), rx=-18, rz=-8)
    return m


# ===============================================================================================================
#  4. ergonomic task chair (origin on the floor, seat front = -Z, seat height 0.50)
# ===============================================================================================================
def build_chair():
    m = Model("tower_chair")
    # five-star base with casters
    for k in range(5):
        a = 2 * math.pi * k / 5 + 0.3
        ex, ez = 0.33 * math.cos(a), 0.33 * math.sin(a)
        stripe(m, "chair_plastic", (0, 0.115, 0), (ex, 0.075, ez), 0.05, 0.028)
        tube(m, "chair_plastic", (ex, 0.075, ez), (ex, 0.06, ez), 0.02, seg=8)
        # caster: yoke + wheel (axle tangential)
        tx, tz = -math.sin(a), math.cos(a)
        m.cyl("alu", (ex, 0.065, ez), (ex, 0.035, ez), 0.008, seg=6)
        m.cyl("chair_plastic", (ex - tx * 0.02, 0.032, ez - tz * 0.02), (ex + tx * 0.02, 0.032, ez + tz * 0.02), 0.032, seg=10)
    obox(m, "chair_plastic", (0, 0.12, 0), (0.1, 0.05, 0.1))
    m.cyl("alu", (0, 0.13, 0), (0, 0.35, 0), 0.026, seg=10)                       # gas lift
    m.cyl("chair_plastic", (0, 0.12, 0), (0, 0.26, 0), 0.04, seg=10)              # gaiter
    obox(m, "chair_plastic", (0, 0.365, 0.02), (0.30, 0.04, 0.28))                # mechanism
    tube(m, "alu", (0.12, 0.34, 0.05), (0.19, 0.31, 0.06), 0.008, seg=5)          # height lever
    m.cyl("ink", (0.2, 0.31, 0.06), (0.24, 0.31, 0.06), 0.014, seg=6) if False else None
    # seat cushion
    loft(m, "chair_seat", [(-0.27, 0.405, 0.455, 0.20, 3.0), (-0.22, 0.395, 0.50, 0.245, 3.0), (0.0, 0.39, 0.51, 0.255, 3.0),
                           (0.2, 0.39, 0.50, 0.25, 3.0), (0.26, 0.40, 0.47, 0.22, 3.0)], nseg=16)
    # back posts + mesh back (reclined 8 deg) with frame, lumbar bar, headrest
    for sx in (-1, 1):
        stripe(m, "chair_plastic", (sx * 0.2, 0.4, 0.24), (sx * 0.22, 0.68, 0.33), 0.04, 0.03)
    for yb in (0.0,):
        pass
    cx, cy, cz = 0.0, 0.80, 0.355
    obox(m, "chair_mesh", (cx, cy, cz), (0.46, 0.42, 0.012), rx=-8)
    for sx in (-1, 1):
        obox(m, "chair_plastic", (sx * 0.235, cy, cz), (0.03, 0.46, 0.03), rx=-8)
    for sy in (-1, 1):
        obox(m, "chair_plastic", (0, cy + sy * 0.225, cz + sy * 0.03), (0.5, 0.03, 0.03), rx=-8)
    for q in range(6):                                                                 # mesh weave highlights
        obox(m, "console_body", (0, cy - 0.17 + q * 0.068, cz + 0.007 + (q - 2.5) * -0.0095), (0.44, 0.004, 0.003), rx=-8)
    obox(m, "chair_plastic", (0, 0.66, 0.29), (0.34, 0.07, 0.05), rx=-8)             # lumbar pad
    stripe(m, "chair_plastic", (0, 1.03, 0.39), (0, 1.12, 0.41), 0.03, 0.02)
    obox(m, "chair_seat", (0, 1.15, 0.41), (0.27, 0.12, 0.05), rx=-8)                # headrest
    # armrests: post, pad
    for sx in (-1, 1):
        stripe(m, "chair_plastic", (sx * 0.27, 0.42, 0.07), (sx * 0.27, 0.64, 0.07), 0.03, 0.03)
        obox(m, "chair_plastic", (sx * 0.27, 0.66, 0.0), (0.06, 0.035, 0.28))
        obox(m, "chair_seat", (sx * 0.27, 0.682, -0.01), (0.065, 0.015, 0.25))
    return m




def build_rack():
    """19-inch equipment cabinet 0.82 x 2.1 x 0.78 on the floor. Front (inward) = +Z."""
    m = Model("tower_rack")
    rbody(m, "rack_body", -0.41, 0.41, 0.06, 2.1, -0.39, 0.39, e=14, ch=0.02)
    obox(m, "console_kick", (0, 0.03, 0.02), (0.74, 0.06, 0.7))
    # faceplates (rack units) with vents, handles, ports
    ys = [1.95, 1.78, 1.62, 1.5, 1.28, 1.12, 0.96, 0.8, 0.64, 0.5, 0.36, 0.22]
    for i, y in enumerate(ys):
        h = 0.07 if i % 3 else 0.14
        obox(m, "rack_plate", (0, y, 0.395), (0.68, h, 0.014))
        obox(m, "console_kick", (-0.12, y, 0.404), (0.28, h * 0.45, 0.004))
        obox(m, "steel", (0.26, y, 0.41), (0.03, h * 0.5, 0.012))
        obox(m, "steel", (-0.3, y, 0.41), (0.03, h * 0.5, 0.012))
    obox(m, "trim_dark", (0, 2.1, 0.0), (0.7, 0.02, 0.6))
    for k in range(5):
        obox(m, "console_kick", (-0.2 + k * 0.1, 2.112, 0.0), (0.03, 0.006, 0.4))
    obox(m, "alu", (0, 0.0, 0.0), (0.0, 0.0, 0.0)) if False else None
    return m


def build_bench():
    """Strip-printer / crash-phone bench 1.5 x 0.9 x 0.62. Front (operator) = +Z."""
    m = Model("tower_bench")
    rbody(m, "console_body", -0.75, 0.75, 0.0, 0.84, -0.31, 0.31, e=12, ch=0.015)
    obox(m, "console_top", (0, 0.865, 0.0), (1.52, 0.04, 0.64))
    obox(m, "alu", (0, 0.865, 0.322), (1.52, 0.044, 0.012))
    for sg in (-1, 1):
        obox(m, "console_kick", (sg * 0.37, 0.4, 0.312), (0.7, 0.7, 0.006))
        obox(m, "alu", (sg * 0.1, 0.55, 0.32), (0.02, 0.14, 0.02))
    obox(m, "console_kick", (0, 0.04, 0.3), (1.4, 0.08, 0.02))
    # strip printer: cream housing, paper stack, output slot, status light
    obox(m, "cream", (-0.3, 0.97, 0.0), (0.42, 0.17, 0.34))
    obox(m, "cream", (-0.3, 1.07, 0.0), (0.4, 0.03, 0.32))
    obox(m, "ink", (-0.3, 0.99, 0.172), (0.3, 0.03, 0.01))
    obox(m, "strip_white", (-0.3, 0.9, 0.2), (0.3, 0.02, 0.16), rx=-8)
    obox(m, "strip_pink", (-0.3, 0.91, 0.25), (0.14, 0.004, 0.06), rx=-8)
    obox(m, "strip_blue", (-0.24, 0.912, 0.27), (0.14, 0.004, 0.06), rx=-8)
    obox(m, "light_green", (-0.12, 1.0, 0.172), (0.02, 0.012, 0.004))
    obox(m, "strip_white", (-0.3, 1.1, -0.02), (0.3, 0.1, 0.002), rx=-30)
    # red crash phone: cradle + handset
    obox(m, "red_gloss", (0.15, 0.91, 0.12), (0.2, 0.06, 0.18))
    obox(m, "red_gloss", (0.15, 0.965, 0.12), (0.19, 0.035, 0.05))
    obox(m, "red_gloss", (0.065, 0.99, 0.12), (0.05, 0.05, 0.06))
    obox(m, "red_gloss", (0.235, 0.99, 0.12), (0.05, 0.05, 0.06))
    obox(m, "ink", (0.15, 0.925, 0.215), (0.1, 0.02, 0.012))
    # ASOS / weather display on an arm
    tube(m, "alu", (0.5, 0.885, -0.15), (0.5, 1.35, -0.15), 0.02)
    obox(m, "bezel", (0.5, 1.4, -0.12), (0.44, 0.3, 0.03), rx=-8)
    obox(m, "monitor_shell", (0.5, 1.4, -0.16), (0.4, 0.26, 0.04), rx=-8)
    obox(m, "light_green", (0.5, 1.4, -0.103), (0.38, 0.2, 0.004), rx=-8) if False else None
    obox(m, "light_cyan", (0.48, 1.4, -0.103), (0.36, 0.18, 0.003), rx=-8)
    for q in range(4):
        obox(m, "ink", (0.4 + q * 0.0 - 0.0, 1.46 - q * 0.04, -0.099), (0.2, 0.01, 0.002), rx=-8)
    # keys on a hook board, notepad, clipboard
    obox(m, "wood_walnut", (-0.62, 1.2, -0.29), (0.3, 0.3, 0.02))
    for k in range(4):
        m.cyl("steel", (-0.7 + k * 0.05, 1.2, -0.27), (-0.7 + k * 0.05, 1.12, -0.26), 0.006, seg=5)
    obox(m, "strip_yellow", (0.8 - 0.0, 0.89, 0.22), (0.14, 0.012, 0.2), ry=-10) if False else None
    return m


def build_pillar():
    """Free-standing utility pillar (emergency alarm station + extinguisher), height to the ceiling. Faces +Z / all round."""
    m = Model("tower_pillar")
    rbody(m, "wall_paint", -0.16, 0.16, 0.0, Y_CEIL, -0.16, 0.16, e=14, ch=0.02)
    obox(m, "floor_dark", (0, 0.05, 0), (0.34, 0.1, 0.34))
    obox(m, "alu", (0, 0.0, 0.0), (0.0, 0.0, 0.0)) if False else None
    for yaw, sg in ((0, 1), (180, -1)):
        obox(m, "wall_panel", (0, 1.4, sg * 0.165), (0.26, 0.45, 0.02))
    obox(m, "alu", (0, 2.6, 0.166), (0.3, 0.02, 0.02))
    return m


def build_podium():
    """Watch-supervisor standing podium. Operator (+Z). Sloped lectern top; the renderer draws the screen quad."""
    m = Model("tower_podium")
    # plinth with recessed toe-kick + LED underglow, tapered body with rounded vertical edges
    obox(m, "console_kick", (0, 0.045, 0.0), (0.74, 0.09, 0.44), bevel=0.01)
    obox(m, "light_cyan", (0, 0.012, 0.226), (0.6, 0.006, 0.004), bevel=0.0)
    rbody(m, "console_body", -0.42, 0.42, 0.09, 1.0, -0.27, 0.27, e=14, ch=0.05)
    # front (operator side) panelling: framed panel, reveal lines, perforated speaker grille, pull-out drawer
    obox(m, "wall_panel", (0, 0.62, 0.278), (0.70, 0.62, 0.006), bevel=0.004)
    for y in (0.31, 0.93):
        obox(m, "trim_dark", (0, y, 0.279), (0.76, 0.008, 0.008), bevel=0.0)
    for x in (-0.38, 0.38):
        obox(m, "trim_dark", (x, 0.62, 0.279), (0.008, 0.62, 0.008), bevel=0.0)
    obox(m, "steel", (0, 0.43, 0.283), (0.5, 0.11, 0.006), bevel=0.004)                    # drawer front
    obox(m, "alu", (0, 0.43, 0.292), (0.18, 0.016, 0.014), bevel=0.006)                      # drawer pull
    for r in range(4):
        for c in range(9):
            obox(m, "trim_dark", (-0.2 + c * 0.05, 0.62 + r * 0.045, 0.283), (0.012, 0.012, 0.004), bevel=0.0)   # grille holes
    # side panels: brushed inlay + vent slots
    for sg in (-1, 1):
        obox(m, "steel", (sg * 0.428, 0.56, 0.0), (0.006, 0.60, 0.34), bevel=0.003)
        for k in range(5):
            obox(m, "trim_dark", (sg * 0.432, 0.80 + k * 0.03, 0.0), (0.004, 0.012, 0.24), bevel=0.0)
    # top: walnut surface with a rounded front nosing, alu edge band, sloped reading desk + screen bezel
    obox(m, "alu", (0, 1.005, 0.0), (0.94, 0.022, 0.62), bevel=0.008)
    obox(m, "wood_walnut", (0, 1.03, 0.0), (0.92, 0.04, 0.60), bevel=0.012)
    obox(m, "alu", (0, 0.985, 0.31), (0.94, 0.05, 0.014), bevel=0.006)
    obox(m, "wood_walnut", (0, 1.1, -0.03), (0.9, 0.18, 0.04), rx=-30, bevel=0.01)
    obox(m, "bezel", (0, 1.19, -0.05), (0.5, 0.35, 0.02), rx=-32, bevel=0.008)
    obox(m, "alu", (0, 1.09, 0.19), (0.9, 0.015, 0.06), bevel=0.006)                        # pen ledge
    for sg in (-1, 1):
        obox(m, "alu", (sg * 0.46, 1.04, 0.0), (0.012, 0.08, 0.6), bevel=0.004)
    # gooseneck reading lamp + cable grommet + pen holder
    tube(m, "alu", (0.36, 1.05, 0.12), (0.36, 1.30, 0.12), 0.007)
    tube(m, "alu", (0.36, 1.30, 0.12), (0.30, 1.38, 0.02), 0.006)
    obox(m, "alu", (0.295, 1.385, 0.0), (0.08, 0.03, 0.08), bevel=0.008)
    obox(m, "light_panel", (0.295, 1.367, 0.0), (0.06, 0.004, 0.06), bevel=0.0)
    disc(m, "trim_dark", (-0.34, 1.052, 0.14), 0.022, True, 14) if True else None
    return m


# ===============================================================================================================
#  7. coffee station (island kitchenette with a back unit). Front (operator side) = +Z? -> faces -Z (the cab)
# ===============================================================================================================
def build_coffee():
    """Counter 2.3 x 0.88 x 0.92 centred on the origin (x = coffee_x, z = coffee_z); espresso machine at local x -0.36,
    cups at +0.08, fridge at +0.68, water cooler at -1.48. Fronts face -Z; a tall back unit sits at +Z."""
    m = Model("tower_coffee")
    # counter carcass (walnut doors, plinth, handles) + granite top with sink
    rbody(m, "wood_walnut", -1.15, 1.15, 0.08, 0.92, -0.46, 0.46, e=14, ch=0.015)
    obox(m, "console_kick", (0, 0.04, -0.4), (2.2, 0.08, 0.1))
    for k in range(5):
        x = -0.92 + k * 0.46
        obox(m, "trim_dark", (x, 0.47, -0.468), (0.012, 0.76, 0.004))
        obox(m, "alu", (x + 0.17, 0.78, -0.48), (0.02, 0.18, 0.02))
    obox(m, "granite", (0, 0.945, 0.0), (2.34, 0.05, 0.98))
    obox(m, "alu", (-0.1, 0.972, 0.05), (0.5, 0.004, 0.36))                  # sink
    obox(m, "ink", (-0.1, 0.973, 0.05), (0.44, 0.003, 0.3))
    m.cyl("steel", (0.2, 0.97, 0.3), (0.2, 1.12, 0.3), 0.012, seg=8) if False else None
    # back unit: shelves + upper cabinets + notice board
    rbody(m, "wall_paint", -1.15, 1.15, 0.0, 2.35, 0.46, 0.7, e=14, ch=0.02)
    obox(m, "wall_panel", (0, 1.28, 0.455), (2.3, 0.5, 0.01))
    for sg in (-1, 1):
        obox(m, "wood_walnut", (sg * 0.55, 1.82, 0.43), (1.0, 0.5, 0.32))
        obox(m, "alu", (sg * 0.55 - sg * 0.46 + (0.0), 1.7, 0.255), (0.02, 0.22, 0.02))
    obox(m, "trim_dark", (0, 1.82, 0.27), (0.02, 0.5, 0.02))
    obox(m, "alu", (0, 1.1, 0.4), (1.2, 0.02, 0.2))                                 # open shelf
    for k in range(5):                                                                # hanging mugs
        x = -0.9 + k * 0.16
        m.cyl("ceramic", (x, 1.3, 0.43), (x, 1.2, 0.43), 0.035, seg=10)
        tube(m, "steel", (x, 1.36, 0.46), (x, 1.3, 0.43), 0.006, seg=4)
    # espresso machine (local x -0.36): body, group heads, drip tray, boiler gauge, steam wand
    ex = -0.36
    obox(m, "alu", (ex, 1.13, 0.1), (0.58, 0.36, 0.42))
    obox(m, "trim_dark", (ex, 1.33, 0.1), (0.6, 0.04, 0.44))
    obox(m, "ink", (ex, 1.05, -0.115), (0.4, 0.16, 0.012))
    for sg in (-1, 1):
        obox(m, "steel", (ex + sg * 0.14, 1.07, -0.13), (0.08, 0.05, 0.09))
        obox(m, "ink", (ex + sg * 0.14, 1.07, -0.19), (0.04, 0.03, 0.07))
        m.cyl("ceramic", (ex + sg * 0.14, 0.97, -0.17), (ex + sg * 0.14, 1.03, -0.17), 0.03, seg=10)
    obox(m, "steel", (ex, 0.975, -0.14), (0.5, 0.012, 0.16))
    m.cyl("alu", (ex + 0.31, 1.12, -0.1), (ex + 0.31, 1.18, -0.1), 0.03, seg=10)
    tube(m, "alu", (ex + 0.31, 1.15, -0.08), (ex + 0.34, 1.0, -0.15), 0.008, seg=5)
    m.cyl("alu", (ex - 0.1, 1.31, -0.1), (ex - 0.1, 1.35, -0.1), 0.035, seg=10)
    obox(m, "light_green", (ex + 0.2, 1.2, -0.117), (0.03, 0.012, 0.006))
    # grinder with hopper
    m.cyl("alu", (-0.82, 0.97, 0.0), (-0.82, 1.18, 0.0), 0.075, seg=12)
    m.cyl("glass", (-0.82, 1.18, 0.0), (-0.82, 1.4, 0.0), 0.07, seg=12)
    # cups on the counter + sugar jar + capsule rack
    for k in range(3):
        m.cyl("ceramic", (0.08 + k * 0.1, 0.97, -0.2), (0.08 + k * 0.1, 1.04, -0.2), 0.04, seg=10)
    m.cyl("ceramic", (0.12, 0.97, 0.2), (0.12, 1.1, 0.2), 0.055, seg=12)
    obox(m, "wood_walnut", (0.3, 1.0, 0.25), (0.22, 0.1, 0.12))
    # mini-fridge under the counter on the right (door + handle) + microwave on the back unit
    obox(m, "alu", (0.68, 0.48, -0.475), (0.6, 0.78, 0.012))
    obox(m, "ink", (0.68, 0.48, -0.482), (0.58, 0.004, 0.002))
    obox(m, "steel", (0.4, 0.55, -0.49), (0.02, 0.4, 0.025))
    obox(m, "ceramic", (0.2, 1.42, 0.42), (0.42, 0.28, 0.3)) if False else None
    obox(m, "alu", (0.6, 1.3, 0.4), (0.46, 0.28, 0.3)) if False else None
    # water cooler (local x -1.48): body, blue jug, taps
    cx = -1.48
    rbody(m, "ceramic", cx - 0.2, cx + 0.2, 0.0, 1.0, -0.2, 0.2, e=8, ch=0.03)
    obox(m, "light_blue", (cx - 0.08, 0.86, -0.2), (0.05, 0.05, 0.01))
    obox(m, "light_red_dim", (cx + 0.08, 0.86, -0.2), (0.05, 0.05, 0.01))
    obox(m, "ink", (cx, 0.74, -0.2), (0.2, 0.1, 0.01))
    m.cyl("jug_blue", (cx, 1.0, 0.0), (cx, 1.42, 0.0), 0.15, seg=16)
    m.revolve("jug_blue", [(1.42, 0.15), (1.5, 0.08), (1.52, 0.04)], "y", (cx, 0, 0), seg=16)
    m.revolve("ceramic", [(0.0, 0.001), (0.1, 0.04), (0.11, 0.045)], "y", (cx + 0.3, 0.0, 0.1), seg=10) if False else None
    # waste / recycling bin next to the cooler
    m.cyl("steel", (cx - 0.5, 0.0, 0.0), (cx - 0.5, 0.5, 0.0), 0.16, seg=12)
    m.cyl("ink", (cx - 0.5, 0.5, 0.0), (cx - 0.5, 0.505, 0.0), 0.16, seg=12)
    return m


# ===============================================================================================================
#  8. small props: potted fern, binoculars, light gun, standing controller
# ===============================================================================================================
def build_plant():
    """Potted rubber/monstera-style plant on a console; origin at the pot base.  Stems arch out of the soil, each carrying a
    folded, wavy-edged leaf with a recessed midrib (5-column grid), so the foliage reads as real leaves, not flat cards."""
    m = Model("tower_plant")
    m.revolve("terracotta", [(0.0, 0.0), (0.0, 0.085), (0.03, 0.095), (0.13, 0.12), (0.14, 0.125), (0.15, 0.115), (0.145, 0.11)], "y", (0, 0, 0), seg=20)
    m.revolve("soil", [(0.135, 0.0), (0.135, 0.11)], "y", (0, 0, 0), seg=16)
    rng = np.random.RandomState(11)
    NL = 7  # stations along a leaf
    for i in range(30):
        a = 2 * math.pi * (i * 0.381966) + rng.uniform(-0.15, 0.15)           # golden-angle spread
        tier = i / 29.0
        stem_len = 0.10 + 0.22 * tier + rng.uniform(0.0, 0.06)
        out0 = 0.015 + 0.03 * rng.rand()
        lean = 0.35 + 0.7 * (1.0 - tier) + rng.uniform(-0.1, 0.1)             # outward lean of the stem, lower leaves splay more
        dirx, dirz = math.cos(a), math.sin(a)
        tn = np.array([-dirz, 0.0, dirx])
        # stem: gentle arc from the soil outwards
        sp = [np.array([dirx * out0, 0.115, dirz * out0])]
        for t in np.linspace(0.25, 1.0, 4):
            r_ = out0 + stem_len * lean * t * t * 0.9 + 0.01 * t
            y_ = 0.115 + stem_len * (1.0 - 0.35 * lean) * math.sin(t * 1.25)
            sp.append(np.array([dirx * r_, y_, dirz * r_]))
        for k in range(len(sp) - 1):
            tube(m, "leaf_stem" if False else "leaf_b", tuple(sp[k]), tuple(sp[k + 1]), 0.0042 - 0.001 * k * 0.5, seg=5)
        base = sp[-1]
        # leaf frame: along = continuing the stem direction drooping slightly, across = tangent
        L = rng.uniform(0.14, 0.21) * (0.85 + 0.3 * tier)
        W = L * rng.uniform(0.34, 0.46)
        pitch = rng.uniform(0.05, 0.55)                                         # how much the blade rises from the stem tip
        droop = rng.uniform(0.15, 0.55)
        yaw_j = rng.uniform(-0.35, 0.35)
        fwd0 = np.array([math.cos(a + yaw_j) * math.cos(pitch), math.sin(pitch), math.sin(a + yaw_j) * math.cos(pitch)])
        up_ref = np.array([0.0, 1.0, 0.0])
        mat = "leaf_a" if i % 3 else "leaf_b"
        phase = rng.uniform(0, 6.28)
        cols = (-1.0, -0.5, 0.0, 0.5, 1.0)
        P = np.zeros((NL, len(cols), 3))
        for k in range(NL):
            t = k / (NL - 1)
            # centre line: straight start then drooping under its own weight
            c = base + fwd0 * (L * t) + np.array([0.0, -droop * L * t * t, 0.0])
            ww = W * math.sin(math.pi * min(1.0, 0.08 + 0.92 * t) ** 0.85) ** 0.9 * (1.0 - 0.1 * t)
            across = np.cross(fwd0, up_ref)
            na = np.linalg.norm(across)
            across = across / na if na > 1e-6 else tn
            for j, u in enumerate(cols):
                # V-fold along the midrib (edges lift), wavy margin, slight curl at the tip
                y = 0.55 * abs(u) * ww * 0.45 + 0.005 * math.sin(t * 13.0 + phase + u * 2.0) * abs(u) - 0.12 * ww * (1.0 - abs(u)) * 0.0
                P[k, j] = c + across * (u * ww) + np.array([0.0, y, 0.0])
        ref = np.array([[0.0, 0.0, 0.0]] * NL)
        m.grid(mat, P, closed=False, ref=np.array([[0.0, 0.0, 0.0]] * NL))
        m.grid(mat, P[:, ::-1], closed=False, ref=np.array([[0.0, 0.0, 0.0]] * NL), flip=True)
    return m


def build_binoculars():
    """Binoculars resting on a small foam pad; barrels along -Z."""
    m = Model("tower_binoculars")
    obox(m, "ink", (0, 0.012, 0), (0.24, 0.024, 0.2))
    for sg in (-1, 1):
        x = sg * 0.055
        m.cyl("chair_plastic", (x, 0.075, 0.1), (x, 0.075, -0.1), 0.042, seg=12)
        m.cyl("rubber_seal", (x, 0.075, -0.1), (x, 0.075, -0.13), 0.05, seg=12)
        m.revolve("glass", [(-0.132, 0.0), (-0.132, 0.04)], "z", (x, 0.075, 0), seg=12)
        m.cyl("rubber_seal", (x, 0.075, 0.1), (x, 0.075, 0.13), 0.032, seg=10)
        obox(m, "chair_plastic", (x, 0.075, 0.0), (0.02, 0.0, 0.0)) if False else None
    obox(m, "chair_plastic", (0, 0.092, -0.02), (0.07, 0.03, 0.12))
    m.cyl("steel", (0, 0.1, -0.02), (0, 0.112, -0.02), 0.025, seg=10)
    tube(m, "ink", (-0.1, 0.07, 0.04), (0.1, 0.07, 0.17), 0.008, seg=5)
    return m


def build_lightgun():
    """Signal lamp (light gun) with pistol grip on a cradle; barrel along -Z; lens glow is drawn by the renderer."""
    m = Model("tower_lightgun")
    obox(m, "chair_plastic", (0, 0.015, 0.0), (0.2, 0.03, 0.36))
    m.cyl("alu", (0, 0.12, 0.1), (0, 0.12, -0.2), 0.065, seg=14)
    m.cyl("paint_black", (0, 0.12, -0.2), (0, 0.12, -0.3), 0.085, seg=14)
    m.cyl("rubber_seal", (0, 0.12, 0.1), (0, 0.12, 0.2), 0.05, seg=12)
    obox(m, "paint_black", (0, 0.05, 0.12), (0.05, 0.12, 0.06), rx=14)       # grip
    obox(m, "red_gloss", (0, 0.078, 0.095), (0.015, 0.03, 0.02))              # trigger
    obox(m, "alu", (0, 0.2, 0.0), (0.04, 0.02, 0.2))                          # sight rail
    for sg in (-1, 1):
        obox(m, "alu", (sg * 0.09, 0.12, -0.16), (0.02, 0.02, 0.12))
    return m


def build_controller():
    """Seated/standing office figure for the cab colleagues (shirt = car_paint, tinted by the renderer). Faces -Z, 1.76 m."""
    m = Model("tower_controller")
    for sx in (-1, 1):
        x = sx * 0.095
        tube(m, "trousers", (x, 0.92, 0.0), (x, 0.50, -0.01), 0.085, seg=9)
        tube(m, "trousers", (x, 0.50, -0.01), (x, 0.09, 0.0), 0.062, seg=9)
        rbody(m, "boots", x - 0.052, x + 0.052, 0.0, 0.085, -0.17, 0.1, e=4, ch=0.03, nseg=8)
    m.revolve("trousers", [(0.84, 0.12), (0.93, 0.17), (1.0, 0.17)], "y", (0, 0, 0), seg=14, scale=(1.0, 0.62))
    m.revolve("car_paint", [(0.92, 0.17), (1.04, 0.168), (1.2, 0.158), (1.36, 0.186), (1.46, 0.19), (1.50, 0.11)], "y", (0, 0, 0), seg=18, scale=(1.0, 0.66))
    obox(m, "boots", (0, 0.985, 0.0), (0.36, 0.035, 0.22))
    obox(m, "alu", (0, 0.985, -0.113), (0.04, 0.03, 0.006))
    obox(m, "shirt_white", (0, 1.46, -0.01), (0.12, 0.045, 0.1))
    tube(m, "skin", (0, 1.47, 0), (0, 1.57, 0), 0.052, seg=8)
    m.revolve("skin", [(1.55, 0.001), (1.57, 0.07), (1.65, 0.092), (1.73, 0.09), (1.78, 0.055), (1.795, 0.001)], "y", (0, 0, -0.005), seg=14, scale=(0.9, 1.05))
    m.revolve("hair", [(1.69, 0.093), (1.74, 0.098), (1.78, 0.09), (1.805, 0.05), (1.815, 0.001)], "y", (0, 0, 0.008), seg=14, scale=(0.95, 1.08))
    obox(m, "skin", (0, 1.64, -0.095), (0.03, 0.045, 0.035))
    for sx in (-1, 1):
        obox(m, "ink", (sx * 0.035, 1.675, -0.088), (0.022, 0.012, 0.01))
        sh = np.array([sx * 0.215, 1.42, 0.0])
        el = np.array([sx * 0.235, 1.15, -0.03])
        wr = np.array([sx * 0.2, 1.03, -0.28])
        tube(m, "car_paint", sh, el, 0.052, seg=8)
        tube(m, "car_paint", el, wr, 0.044, seg=8)
        m.revolve("skin", [(0.0, 0.001), (0.0, 0.04), (0.07, 0.04), (0.11, 0.025), (0.12, 0.001)], "z", wr + (0, 0, -0.01), seg=8, scale=(1.0, 0.8)) if False else obox(m, "skin", wr + (0, -0.01, -0.04), (0.07, 0.05, 0.1))
        # headset: cup + band + boom mic
        m.revolve("ink", [(-0.02, 0.001), (-0.02, 0.04), (0.02, 0.04), (0.02, 0.001)], "x", (sx * 0.105, 1.69, 0.0), seg=10)
    tube(m, "ink", (-0.1, 1.72, 0.0), (0.0, 1.835, 0.0), 0.006, seg=5)
    tube(m, "ink", (0.1, 1.72, 0.0), (0.0, 1.835, 0.0), 0.006, seg=5)
    tube(m, "ink", (-0.105, 1.66, -0.01), (-0.07, 1.6, -0.09), 0.005, seg=5)
    obox(m, "ink", (-0.065, 1.595, -0.1), (0.016, 0.016, 0.03))
    return m


# ===============================================================================================================
#  9. round-3 additions: position label signs, second monitor, FDIO printer, supervisor desk, strip island
# ===============================================================================================================
FONT = {
    "A": "01110 10001 10001 11111 10001 10001 10001", "C": "01110 10001 10000 10000 10000 10001 01110",
    "D": "11110 10001 10001 10001 10001 10001 11110", "E": "11111 10000 10000 11110 10000 10000 11111",
    "F": "11111 10000 10000 11110 10000 10000 10000", "G": "01110 10001 10000 10111 10001 10001 01111",
    "L": "10000 10000 10000 10000 10000 10000 11111", "M": "10001 11011 10101 10101 10001 10001 10001",
    "N": "10001 11001 10101 10011 10001 10001 10001", "O": "01110 10001 10001 10001 10001 10001 01110",
    "P": "11110 10001 10001 11110 10000 10000 10000", "R": "11110 10001 10001 11110 10100 10010 10001",
    "S": "01111 10000 10000 01110 00001 00001 11110", "T": "11111 00100 00100 00100 00100 00100 00100",
    "U": "10001 10001 10001 10001 10001 10001 01110", "V": "10001 10001 10001 10001 10001 01010 00100",
    "W": "10001 10001 10001 10101 10101 11011 10001",
}


def build_label(word):
    """Hanging position sign (dark plate + amber block letters), readable from +Z, origin at the plate centre."""
    m = Model("tower_lbl_" + word.lower())
    p = 0.027
    wpx = len(word) * 6 - 1
    w = wpx * p + 0.16
    obox(m, "trim_dark", (0, 0, 0), (w, 0.27, 0.035))
    obox(m, "alu", (0, 0.135, 0), (w, 0.01, 0.04))
    obox(m, "alu", (0, -0.135, 0), (w, 0.01, 0.04))
    x0 = -wpx * p / 2
    for li, ch in enumerate(word):
        rows = FONT[ch].split()
        for ry, row in enumerate(rows):
            c = 0
            while c < 5:
                if row[c] == "1":
                    c2 = c
                    while c2 + 1 < 5 and row[c2 + 1] == "1":
                        c2 += 1
                    n = c2 - c + 1
                    cx = x0 + (li * 6 + c + (n - 1) / 2 + 0.5) * p
                    obox(m, "light_amber", (cx, (3 - ry) * p - 0.0, 0.021), (n * p * 0.94, p * 0.94, 0.008))
                    c = c2 + 1
                else:
                    c += 1
    for sg in (-1, 1):
        tube(m, "steel", (sg * (w / 2 - 0.1), 0.14, 0), (sg * (w / 2 - 0.1), 0.62, 0), 0.008, seg=5)
    return m


def build_mon2():
    """Second (or larger) display on a desk stand. Origin on the desk, face +Z. Screen quad: (0,.26,-.013) pitch -10, 0.77 x 0.38."""
    m = Model("tower_mon2")
    pit = -10.0
    obox(m, "bezel", (0, 0.245, -0.04), (0.84, 0.46, 0.034), rx=pit)
    obox(m, "monitor_shell", (0, 0.24, -0.087), (0.78, 0.40, 0.06), rx=pit)
    obox(m, "monitor_shell", (0, 0.24, -0.13), (0.3, 0.18, 0.03), rx=pit)
    obox(m, "alu", (0, 0.03, -0.04), (0.84, 0.025, 0.037), rx=pit) if False else None
    obox(m, "alu", (0, 0.03, -0.045), (0.84, 0.025, 0.037), rx=pit)
    tube(m, "alu", (0, 0.0, -0.18), (0, 0.2, -0.17), 0.02, seg=8)
    obox(m, "alu", (0, 0.006, -0.12), (0.26, 0.012, 0.24))
    m.box("light_green", (0.38, 0.03, -0.02), (0.012, 0.008, 0.004))
    return m


def build_printer():
    """ATIS / FDIO strip printer on a desk. Origin on the desk, face +Z."""
    m = Model("tower_printer")
    obox(m, "cream", (0, 0.1, 0), (0.46, 0.2, 0.36))
    obox(m, "cream", (0, 0.205, -0.02), (0.44, 0.02, 0.3))
    obox(m, "ink", (0, 0.1, 0.182), (0.34, 0.035, 0.01))
    obox(m, "strip_white", (0, 0.04, 0.24), (0.3, 0.012, 0.14), rx=-10)
    obox(m, "strip_white", (0.0, 0.24, -0.1), (0.3, 0.12, 0.004), rx=-40)
    obox(m, "strip_white", (0.0, 0.262, 0.07), (0.3, 0.004, 0.3), rx=-18)
    obox(m, "ink", (-0.14, 0.16, 0.183), (0.1, 0.05, 0.004))
    obox(m, "light_cyan", (-0.14, 0.16, 0.186), (0.09, 0.04, 0.002))
    obox(m, "light_green", (0.16, 0.16, 0.184), (0.022, 0.012, 0.004))
    return m


def build_supdesk():
    """Supervisor / flight-data desk 2.6 x 0.9, two displays, phones, strip tray. Operator side +Z, origin on the floor."""
    m = Model("tower_supdesk")
    T = 0.74
    for sg in (-1, 1):
        rbody(m, "console_body", sg * 1.3 - 0.4 if sg < 0 else sg * 1.3 - 0.4 + 0.0, sg * 1.3 + 0.0 if sg < 0 else sg * 1.3 + 0.4, 0.08, T - 0.02, -0.42, 0.42, e=12, ch=0.015) if False else None
    rbody(m, "console_body", -1.28, -0.88, 0.08, T - 0.02, -0.42, 0.42, e=12, ch=0.015)
    rbody(m, "console_body", 0.88, 1.28, 0.08, T - 0.02, -0.42, 0.42, e=12, ch=0.015)
    rbody(m, "console_body", -0.88, 0.88, 0.3, T - 0.02, -0.4, -0.3, e=12, ch=0.01)       # modesty panel
    obox(m, "console_kick", (-1.08, 0.04, 0.0), (0.42, 0.08, 0.8))
    obox(m, "console_kick", (1.08, 0.04, 0.0), (0.42, 0.08, 0.8))
    obox(m, "console_top", (0, T, 0.0), (2.62, 0.04, 0.92))
    obox(m, "alu", (0, T, 0.466), (2.62, 0.044, 0.012))
    for sg in (-1, 1):
        obox(m, "console_kick", (sg * 1.08, 0.42, 0.424), (0.36, 0.6, 0.006))
        obox(m, "alu", (sg * 0.95, 0.5, 0.43), (0.02, 0.2, 0.02))
    for sx in (-0.62, 0.62):
        pit = -8.0
        obox(m, "bezel", (sx, 1.1, -0.19), (0.62, 0.38, 0.03), rx=pit)
        obox(m, "monitor_shell", (sx, 1.1, -0.235), (0.57, 0.33, 0.05), rx=pit)
        obox(m, "alu", (sx, 0.9, -0.19), (0.62, 0.02, 0.03), rx=pit)
        tube(m, "alu", (sx, T + 0.02, -0.34), (sx, 1.0, -0.34), 0.02, seg=8)
        tube(m, "alu", (sx, 1.0, -0.34), (sx, 1.04, -0.24), 0.015, seg=6)
        obox(m, "keyboard", (sx, T + 0.02, 0.2), (0.44, 0.024, 0.16), rx=4)
        obox(m, "keyboard", (sx + 0.34, T + 0.02, 0.2), (0.12, 0.02, 0.1))
        obox(m, "ink", (sx + 0.34, T + 0.04, 0.2), (0.05, 0.02, 0.05))
    # phone console, strip tray, headset, papers, lamp
    obox(m, "console_kick", (0.0, T + 0.05, -0.05), (0.34, 0.08, 0.26), rx=-12)
    for i in range(8):
        obox(m, "light_green" if i % 2 else "light_amber", (-0.12 + (i % 4) * 0.08, T + 0.095, -0.1 + (i // 4) * 0.07), (0.03, 0.01, 0.03), rx=-12)
    obox(m, "red_gloss", (0.3, T + 0.05, 0.1), (0.18, 0.07, 0.16))
    obox(m, "red_gloss", (0.3, T + 0.1, 0.1), (0.16, 0.03, 0.05))
    obox(m, "strip_white", (-0.3, T + 0.03, 0.05), (0.22, 0.02, 0.3))
    obox(m, "strip_blue", (-0.3, T + 0.045, 0.04), (0.1, 0.004, 0.2))
    obox(m, "strip_yellow", (-0.97, T + 0.03, 0.18), (0.2, 0.02, 0.28), ry=10)
    obox(m, "strip_white", (0.95, T + 0.025, 0.12), (0.2, 0.012, 0.28), ry=-8)
    tube(m, "steel", (1.15, T, -0.3), (1.15, T + 0.28, -0.22), 0.01, seg=6)
    obox(m, "paint_black", (1.12, T + 0.3, -0.18), (0.16, 0.03, 0.04), ry=20)
    for k in range(3):
        m.cyl("ceramic", (-1.12 + k * 0.0, T + 0.02, -0.25), (-1.12, T + 0.1, -0.25), 0.035, seg=10) if k == 0 else None
    return m


def build_island():
    """Strip marking / reference island, 1.9 x 0.7 x 1.0, operator side +Z (sloped strip racks both sides)."""
    m = Model("tower_island")
    rbody(m, "console_body", -0.92, 0.92, 0.06, 0.88, -0.32, 0.32, e=12, ch=0.015)
    obox(m, "console_kick", (0, 0.03, 0), (1.8, 0.06, 0.6))
    obox(m, "console_top", (0, 0.9, 0.0), (1.96, 0.04, 0.72))
    for k in range(4):
        obox(m, "trim_dark", (-0.66 + k * 0.44, 0.45, 0.322), (0.006, 0.72, 0.004))
        obox(m, "alu", (-0.52 + k * 0.44, 0.7, 0.332), (0.02, 0.12, 0.02))
    # sloped rack of flight-strip holders along the back edge + pen tray + reference binders
    obox(m, "console_kick", (0, 1.03, -0.2), (1.8, 0.04, 0.26), rx=-35)
    for k in range(9):
        c = ("strip_white", "strip_blue", "strip_pink", "strip_yellow")[k % 4]
        obox(m, c, (-0.8 + k * 0.2, 1.045, -0.185), (0.16, 0.012, 0.22), rx=-35)
    obox(m, "alu", (0, 0.955, 0.2), (1.8, 0.012, 0.1))
    for k in range(5):
        obox(m, ("red_gloss", "jug_blue", "cream", "wall_panel", "strip_yellow")[k], (-0.7 + k * 0.1, 1.0, 0.26), (0.07, 0.2, 0.2) if False else (0.07, 0.16, 0.2))
    obox(m, "ink", (0.5, 0.925, 0.14), (0.16, 0.012, 0.08))
    for k in range(3):
        tube(m, "ink", (0.45 + k * 0.05, 0.93, 0.14), (0.46 + k * 0.05, 0.97, 0.15), 0.004, seg=4)
    # marking lamp bar over the island
    obox(m, "alu", (0, 1.52, -0.28), (1.7, 0.03, 0.05))
    obox(m, "light_panel", (0, 1.5, -0.24), (1.6, 0.012, 0.1))
    for sx in (-0.85, 0.85):
        tube(m, "steel", (sx, 0.9, -0.28), (sx, 1.52, -0.28), 0.012, seg=6)
    return m


def build_cmddesk():
    """Watch commander's double-L (U) workstation, 3.0 x 2.2 m, replacing the old elevator core on the back wall.
    A front run with three displays faces the windows (-Z); an L return on either side reaches back towards the wall
    (+Z), so the commander sits in the middle (chair at (0, 0, 0.95)) and overlooks every position.  Origin on the
    floor at the centre of the front run."""
    m = Model("tower_cmddesk")
    T = 0.74
    D0, D1 = -0.42, 0.38          # front run depth (z)
    XO, XI = 1.5, 0.82            # outer / inner x of the returns
    RZ = 1.78                     # returns reach back to z = RZ
    # carcasses: front modesty panel + pedestals under the returns, toe kicks
    rbody(m, "console_body", -XO, XO, 0.3, T - 0.02, D0, D0 + 0.08, e=12, ch=0.01)
    for sg in (-1, 1):
        x0, x1 = sorted((sg * XI, sg * XO))
        rbody(m, "console_body", x0, x1, 0.08, T - 0.02, D0, RZ - 0.02, e=12, ch=0.015)
        obox(m, "console_kick", ((x0 + x1) / 2, 0.04, (D0 + RZ) / 2), (x1 - x0 - 0.06, 0.08, RZ - D0 - 0.06))
        # drawer fronts with pulls on the inner faces of the pedestals
        for k in range(3):
            zc = 0.62 + k * 0.38
            obox(m, "console_kick", (sg * XI, 0.22 + 0.0, zc), (0.008, 0.26, 0.34))
            obox(m, "alu", (sg * (XI - 0.012), 0.33, zc), (0.012, 0.016, 0.16))
    # worktops: front run + two returns, with brushed-aluminium nosings on the open edges
    obox(m, "console_top", (0, T, (D0 + D1) / 2), (2 * XO + 0.04, 0.04, D1 - D0 + 0.02))
    for sg in (-1, 1):
        obox(m, "console_top", (sg * (XO + XI) / 2, T, (D1 + RZ) / 2), (XO - XI + 0.02, 0.04, RZ - D1 + 0.01))
        obox(m, "alu", (sg * XI, T, (D1 + RZ) / 2), (0.012, 0.044, RZ - D1))
        obox(m, "alu", (sg * (XO + XI) / 2, T, RZ + 0.006), (XO - XI, 0.044, 0.012))
    obox(m, "alu", (0, T, D1 + 0.006), (2 * XI, 0.044, 0.012))
    obox(m, "alu", (0, T, D0 - 0.006), (2 * XO + 0.04, 0.044, 0.012))
    # three displays on a shared arm across the front run (screens drawn by the engine)
    for sx, yaw in ((0.0, 0.0), (-0.78, 24.0), (0.78, -24.0)):
        pit = -8.0
        a = math.radians(yaw)
        def at(lx, ly, lz):
            return (sx + lx * math.cos(a) + lz * math.sin(a), ly, -0.12 - lx * math.sin(a) + lz * math.cos(a))
        obox(m, "bezel", at(0, 1.13, 0.0), (0.66, 0.40, 0.03), rx=pit, ry=yaw)
        obox(m, "monitor_shell", at(0, 1.13, -0.045), (0.6, 0.35, 0.05), rx=pit, ry=yaw)
        tube(m, "alu", at(0, T + 0.02, -0.16), at(0, 1.02, -0.16), 0.02, seg=8)
    obox(m, "alu", (0, T + 0.006, -0.28), (0.36, 0.012, 0.2))
    obox(m, "keyboard", (0, T + 0.02, 0.16), (0.46, 0.024, 0.16), rx=4)
    obox(m, "keyboard", (0.36, T + 0.02, 0.17), (0.12, 0.02, 0.1))
    obox(m, "ink", (0.36, T + 0.04, 0.17), (0.05, 0.02, 0.05))
    # left return: VCCS phone panel, red hotline handset, binders, mug
    obox(m, "console_kick", (-1.16, T + 0.05, 0.55), (0.36, 0.08, 0.28), rx=-12, ry=90)
    for i in range(12):
        obox(m, "light_green" if i % 3 else "light_amber", (-1.24 + (i // 4) * 0.08, T + 0.095, 0.44 + (i % 4) * 0.07), (0.03, 0.01, 0.03))
    obox(m, "red_gloss", (-1.16, T + 0.05, 0.98), (0.16, 0.07, 0.18))
    obox(m, "red_gloss", (-1.16, T + 0.1, 0.98), (0.05, 0.03, 0.16))
    for k, c in enumerate(("jug_blue", "red_gloss", "cream", "strip_yellow")):
        obox(m, c, (-1.38, T + 0.15, 1.3 + k * 0.075), (0.2, 0.28, 0.065))
    m.cyl("ceramic", (-0.98, T + 0.02, 1.55), (-0.98, T + 0.12, 1.55), 0.04, seg=12)
    # right return: strip bay, logbook, desk lamp
    obox(m, "console_kick", (1.16, T + 0.08, 0.62), (0.52, 0.04, 0.24), rx=-30, ry=-90)
    for k in range(5):
        obox(m, ("strip_white", "strip_blue", "strip_pink", "strip_yellow", "strip_white")[k], (1.06 + 0.0, T + 0.1, 0.42 + k * 0.1), (0.2, 0.01, 0.08))
    obox(m, "wood_walnut", (1.12, T + 0.03, 1.25), (0.3, 0.04, 0.42), ry=-6)
    obox(m, "strip_white", (1.12, T + 0.052, 1.25), (0.27, 0.006, 0.39), ry=-6)
    tube(m, "steel", (1.38, T, 1.62), (1.38, T + 0.42, 1.5), 0.012, seg=6)
    tube(m, "steel", (1.38, T + 0.42, 1.5), (1.2, T + 0.5, 1.34), 0.01, seg=6)
    obox(m, "paint_black", (1.18, T + 0.48, 1.32), (0.18, 0.04, 0.09), ry=40, rx=-15)
    # shuttle / transfer call panel on the front face (left), facing the room
    obox(m, "ink", (-1.1, 0.56, D0 - 0.012), (0.26, 0.2, 0.012))
    obox(m, "light_green", (-1.16, 0.58, D0 - 0.02), (0.06, 0.06, 0.008))
    obox(m, "light_amber", (-1.04, 0.58, D0 - 0.02), (0.06, 0.06, 0.008))
    obox(m, "strip_white", (-1.1, 0.5, D0 - 0.02), (0.18, 0.025, 0.004))
    # Zulu shift clock hung from the ceiling over the front-right corner, face towards the room (-Z)
    cx, cy, cz = 1.2, 2.72, -0.5
    tube(m, "steel", (cx, cy + 0.25, cz + 0.03), (cx, 3.34, cz + 0.03), 0.008, seg=5)
    m.revolve("ink", [(0.0, 0.245), (-0.05, 0.245), (-0.05, 0.23)], "z", (cx, cy, cz + 0.05), seg=28)
    m.revolve("strip_white", [(-0.046, 0.0), (-0.046, 0.23)], "z", (cx, cy, cz + 0.05), seg=28)
    m.revolve("ink", [(0.0, 0.0), (0.0, 0.24)], "z", (cx, cy, cz + 0.05), seg=28)
    for k in range(12):
        a = math.radians(k * 30)
        obox(m, "ink", (cx + 0.2 * math.sin(a), cy + 0.2 * math.cos(a), cz - 0.0), (0.012 if k % 3 else 0.02, 0.04 if k % 3 == 0 else 0.025, 0.003), rz=-k * 30)
    obox(m, "ink", (cx - 0.03, cy + 0.05, cz - 0.002), (0.014, 0.14, 0.003), rz=24)
    obox(m, "ink", (cx + 0.05, cy + 0.03, cz - 0.003), (0.01, 0.2, 0.003), rz=-70)
    return m


def build_stairhouse():
    """Stairwell head-house: the enclosure around the stair that comes up through the cab floor, 1.6 x 1.4 m, floor to
    ceiling (Y_CEIL).  Origin on the floor at its centre; the 1.0 x 2.1 m door opening is centred on the -Z face (the
    leaf is `tower_stair_door`, hinged at x = -0.5).  Behind the door: a small landing, then the first flight going down
    (a dark void with yellow nosings and a handrail)."""
    m = Model("tower_stairhouse")
    W, D, H, T = 1.6, 1.4, Y_CEIL, 0.1
    OW, OH = 1.0, 2.1
    x0, x1, z0, z1 = -W / 2, W / 2, -D / 2, D / 2
    # side and back walls
    obox(m, "wall_paint", (x0 + T / 2, H / 2, 0), (T, H, D))
    obox(m, "wall_paint", (x1 - T / 2, H / 2, 0), (T, H, D))
    obox(m, "wall_paint", (0, H / 2, z1 - T / 2), (W, H, T))
    # front wall: piers either side of the opening and the lintel over it
    pw = (W - OW) / 2
    obox(m, "wall_paint", (x0 + pw / 2, H / 2, z0 + T / 2), (pw, H, T))
    obox(m, "wall_paint", (x1 - pw / 2, H / 2, z0 + T / 2), (pw, H, T))
    obox(m, "wall_paint", (0, (OH + H) / 2, z0 + T / 2), (OW, H - OH, T))
    # steel frame (jambs + head) with a rubber threshold
    for sx in (-1, 1):
        obox(m, "door_steel", (sx * (OW / 2 + 0.02), OH / 2, z0 + 0.02), (0.05, OH, T + 0.04))
    obox(m, "door_steel", (0, OH + 0.025, z0 + 0.02), (OW + 0.09, 0.05, T + 0.04))
    obox(m, "floor_dark", (0, 0.006, z0 + T / 2), (OW, 0.012, T + 0.06))
    # skirting and aluminium corner guards
    for (cx, cz, sx_, sz_) in ((x0 + pw / 2, z0 - 0.004, pw, 0.012), (x1 - pw / 2, z0 - 0.004, pw, 0.012),
                               (x0 - 0.004, 0, 0.012, D), (x1 + 0.004, 0, 0.012, D)):
        obox(m, "trim_dark", (cx, 0.05, cz), (sx_, 0.1, sz_))
    for sx in (x0, x1):
        obox(m, "alu", (sx, 0.75, z0), (0.05, 1.5, 0.05))
    # inside: landing, then the flight down (void with yellow nosing strips), handrail on the back wall
    obox(m, "floor_dark", (0, 0.004, z0 + 0.45), (W - 2 * T, 0.008, 0.6))
    obox(m, "stair_void", (0, 0.003, z0 + 0.95), (W - 2 * T - 0.1, 0.006, 0.55))
    for k in range(3):
        obox(m, "safety_yellow", (0, 0.0065 - 0.0, z0 + 0.72 + k * 0.17), (W - 2 * T - 0.12, 0.004, 0.035))
    tube(m, "steel", (x0 + T + 0.05, 0.95, z0 + 0.35), (x0 + T + 0.05, 0.6, z1 - T - 0.05), 0.02)
    tube(m, "steel", (x0 + T + 0.05, 0.95, z0 + 0.35), (x0 + T + 0.05, 0.0, z0 + 0.35), 0.02)
    # stair lighting: a bulkhead lamp on the back wall
    obox(m, "light_warm", (0.3, 2.4, z1 - T - 0.03), (0.26, 0.12, 0.05))
    # outside: exit sign box over the door (the STAIRS lettering is drawn by the engine), floor number plate,
    # fire extinguisher on a bracket on the right pier
    obox(m, "ink", (0, OH + 0.22, z0 - 0.04), (0.62, 0.2, 0.06))
    obox(m, "light_green", (0, OH + 0.22, z0 - 0.072), (0.56, 0.15, 0.006))
    obox(m, "door_steel", (x1 - pw / 2, 1.55, z0 - 0.006), (0.18, 0.12, 0.01))
    m.cyl("red_gloss", (x1 - pw / 2, 0.45, z0 - 0.1), (x1 - pw / 2, 0.98, z0 - 0.1), 0.075, seg=14)
    m.cyl("ink", (x1 - pw / 2, 0.98, z0 - 0.1), (x1 - pw / 2, 1.05, z0 - 0.1), 0.03, seg=8)
    obox(m, "ink", (x1 - pw / 2 + 0.06, 1.03, z0 - 0.12), (0.1, 0.02, 0.025))
    obox(m, "door_steel", (x1 - pw / 2, 0.7, z0 - 0.02), (0.08, 0.3, 0.03))
    return m


def build_stair_door():
    """Steel fire door leaf for the stairwell, 0.96 x 2.08 x 0.05 m.  Origin at the hinge edge on the floor; the leaf
    extends along +X, its room-side face is -Z.  Push bar on the stair side, lever + vision panel + kick plate on the
    room side, overhead closer arm."""
    m = Model("tower_stair_door")
    L, H, T = 0.96, 2.08, 0.05
    obox(m, "door_steel", (L / 2, H / 2 + 0.01, 0), (L, H, T))
    # vision panel (wired glass) with a steel bead
    obox(m, "bezel", (L * 0.62, 1.5, 0), (0.24, 0.62, T + 0.006))
    obox(m, "glass", (L * 0.62, 1.5, 0), (0.2, 0.58, T + 0.01))
    # room side: lever handle on a rose, kick plate, sign plate
    m.cyl("alu", (L - 0.08, 1.02, -T / 2), (L - 0.08, 1.02, -T / 2 - 0.05), 0.03, seg=12)
    obox(m, "alu", (L - 0.15, 1.02, -T / 2 - 0.055), (0.14, 0.02, 0.02))
    obox(m, "alu", (L / 2, 0.15, -T / 2 - 0.002), (L - 0.06, 0.25, 0.004))
    obox(m, "cream", (L * 0.3, 1.55, -T / 2 - 0.003), (0.2, 0.08, 0.004))
    # stair side: push bar
    obox(m, "alu", (L / 2, 1.0, T / 2 + 0.05), (L - 0.16, 0.045, 0.045))
    for x in (0.1, L - 0.1):
        obox(m, "ink", (x, 1.0, T / 2 + 0.03), (0.06, 0.1, 0.06))
    # closer arm on the room side, top
    obox(m, "ink", (0.32, H - 0.06, -T / 2 - 0.035), (0.3, 0.06, 0.06))
    obox(m, "steel", (0.42, H - 0.03, -T / 2 - 0.12), (0.32, 0.02, 0.025), ry=-25)
    return m


def build_all():
    return [build_floor(), build_shell(), build_pod(), build_bay(), build_bay_wing(), build_chair(), build_cmddesk(), build_stairhouse(), build_stair_door(),
            build_rack(), build_bench(), build_pillar(), build_podium(), build_coffee(), build_binoculars(),
            build_lightgun(), build_controller(), build_mon2(), build_printer(), build_supdesk(), build_island()] + [build_label(w) for w in ("GROUND", "LOCAL", "TOWER", "CLEARANCE", "FDM", "SUPV", "CMDR")]
