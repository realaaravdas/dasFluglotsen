"""Road + airport ground vehicles and the person figure for dasFluglotsen (called from make_models.main()).

Conventions (same as aircraft): metres, +Y up, vehicle nose / front toward -Z, +Z is the rear, origin on the ground
at mid-length. Built on make_models.Model; adds a superellipse-section loft ("coachwork") used for car bodies,
cab shells, tanks, etc."""
import math
import numpy as np
from make_models import Model, norm


# ---------------------------------------------------------------------------------------------------------------
#  coachwork loft
# ---------------------------------------------------------------------------------------------------------------
def _section(z, y0, y1, w, e, ang, off=0.0, xc=0.0):
    yc, hh = (y0 + y1) / 2, (y1 - y0) / 2
    sa, ca = np.sin(ang), np.cos(ang)
    x = (w + off) * np.sign(sa) * np.abs(sa) ** (2 / e)
    y = yc + (hh + off) * np.sign(ca) * np.abs(ca) ** (2 / e)
    return np.stack([xc + x, y, np.full_like(ang, z)], -1)


def loft(m, mat, st, nseg=28, arc=None, off=0.0, caps=True, flip=False):
    """st: list of (z, y0, y1, halfwidth, exponent) stations (any order along z). Cross-section is a superellipse
    (exponent 2 = ellipse, 4 = rounded box). arc=(a0,a1) radians from the top restricts to a strip (open surface)."""
    st = sorted(st, key=lambda s: s[0])
    full = arc is None
    angs = np.linspace(0, 2 * math.pi, nseg + 1) if full else np.linspace(arc[0], arc[1], nseg + 1)
    P = np.stack([_section(q[0], q[1], q[2], q[3], q[4], angs, off, q[5] if len(q) > 5 else 0.0) for q in st])
    ref = np.array([[q[5] if len(q) > 5 else 0.0, (q[1] + q[2]) / 2, q[0]] for q in st])
    if full:
        m.grid(mat, P, closed=True, ref=ref, flip=flip)
        if caps:
            for ring, sgn in ((P[0, :-1], -1.0), (P[-1, :-1], 1.0)):
                m.poly_flat(mat, ring, (0, 0, sgn))
    else:
        m.grid(mat, P, closed=False, ref=ref, flip=flip)


def prof(pts, t):
    """Piecewise-linear interpolation of [(t, v), ...]."""
    a = np.array(pts, float)
    return float(np.interp(t, a[:, 0], a[:, 1]))


def stripe(m, mat, p0, p1, w, h=None, n=None):
    """Thin flat bar between two points (for pillars, rails, trim lines): cross-section w x h, facing outward n."""
    p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
    a = norm(p1 - p0)
    up = np.array([0, 1.0, 0]) if abs(a[1]) < 0.95 else np.array([1.0, 0, 0])
    u = norm(np.cross(a, up))
    v = np.cross(a, u)
    h = w if h is None else h
    c = [p0 + u * w / 2 + v * h / 2, p0 - u * w / 2 + v * h / 2, p0 - u * w / 2 - v * h / 2, p0 + u * w / 2 - v * h / 2]
    d = p1 - p0
    for i in range(4):
        a_, b_ = c[i], c[(i + 1) % 4]
        nn = (a_ + b_) / 2 - p0
        nn = nn - a * np.dot(nn, a)
        m.quad(mat, a_, b_, b_ + d, a_ + d, n=nn)
    m.quad(mat, c[0], c[1], c[2], c[3], n=-a)
    m.quad(mat, c[0] + d, c[1] + d, c[2] + d, c[3] + d, n=a)


# ---------------------------------------------------------------------------------------------------------------
#  wheels, arches, lamps
# ---------------------------------------------------------------------------------------------------------------
def car_wheel(m, c, r, w, side, alloy="hub", spokes=5, tyre="tyre"):
    """Tyre with sidewall + alloy rim with spokes. side=+1 -> outer face towards +x."""
    rr = r * 0.62  # rim radius
    prof_ = [(-w / 2, rr), (-w * 0.46, r * 0.88), (-w * 0.34, r * 0.985), (-w * 0.12, r), (w * 0.12, r), (w * 0.34, r * 0.985),
             (w * 0.46, r * 0.88), (w / 2, rr)]
    m.revolve(tyre, prof_, "x", c, seg=18)
    xo = c[0] + side * w * 0.5
    # rim: dark barrel + bright spokes
    m.revolve("engine_dark", [(side * (w * 0.5), rr), (side * (-w * 0.3), rr * 0.95)], "x", c, seg=14)
    m.revolve(alloy, [(side * w * 0.46, rr * 0.98), (side * w * 0.48, rr * 0.93)], "x", c, seg=16)
    m.revolve(alloy, [(side * w * 0.40, 0.001), (side * w * 0.46, rr * 0.16), (side * w * 0.46, rr * 0.26)], "x", c, seg=12)
    for k in range(spokes):
        a = 2 * math.pi * k / spokes + 0.3
        u = np.array([0, math.cos(a), math.sin(a)])
        t = np.array([0, -math.sin(a), math.cos(a)])
        cen = np.array(c, float) + np.array([side * w * 0.44, 0, 0])
        a0, a1 = cen + u * rr * 0.22, cen + u * rr * 0.93
        wd0, wd1 = rr * 0.12, rr * 0.2
        m.quad(alloy, a0 - t * wd0, a1 - t * wd1, a1 + t * wd1, a0 + t * wd0, n=(side, 0, 0))


def wheel_well(m, x, y, z, r, side, depth=0.04, mat="engine_dark"):
    """Dark disc recessed look behind a wheel on the body side (side=+1/-1)."""
    m.revolve(mat, [(side * (depth), 0.001), (side * depth, r * 1.28)], "x", (x, y, z), seg=26)


def arch_lip(m, x, y, z, r, side, w=0.05, mat="dark_plastic", a0=15, a1=165, out=0.0):
    """Half-ring flare above a wheel (closes the arch edge)."""
    n = 14
    angs = np.radians(np.linspace(a0, a1, n))
    P = np.zeros((n, 5, 3))
    for i, a in enumerate(angs):
        rr = r * 1.26
        for j, d in enumerate(np.linspace(-1, 1, 5)):
            th = d * math.pi / 2
            ro = rr + 0.012 + 0.016 * math.cos(th)
            P[i, j] = (x + side * (out + 0.5 * w * math.sin(th)), y + ro * math.sin(a), z + ro * math.cos(a))
    m.grid(mat, P, closed=False, ref=np.array([[x, y, z]] * n), )


def arch_liner(m, xin, xout, r, z, R, side, mat="engine_dark"):
    """Half-cylinder shell above the wheel (the wheel-arch interior), from x=xin to x=xout."""
    n = 12
    angs = np.radians(np.linspace(8, 172, n))
    P = np.zeros((n, 2, 3))
    for i, a in enumerate(angs):
        for j, x in enumerate((xin, xout)):
            P[i, j] = (x, r + R * math.sin(a) * 0.985, z + R * math.cos(a) * 0.985)
    m.grid(mat, P, closed=False, ref=np.array([[(xin + xout) / 2, r, z]] * n), flip=True)


def head_tail_lamps(m, z, xh, y, front=True, wide=0.3, kind="car"):
    pass


def plate(m, c, w=0.52, h=0.11, front=True, side=-1):
    z = c[2]
    m.box("plate", c, (w, h, 0.012))
    m.box("dark_plastic", (c[0], c[1], z + (-0.004 if front else 0.004)), (w + 0.02, h + 0.02, 0.008))
    m.box("dark_plastic", (c[0], c[1], z + (-0.009 if front else 0.009)), (w * 0.62, h * 0.5, 0.004))


def mirror(m, x, y, z, side, paint="paint_black", s=1.0):
    m.cyl("dark_plastic", (x, y - 0.01, z + 0.03), (x + side * 0.11 * s, y + 0.02, z), 0.012, seg=6)
    m.rbox(paint, (x + side * 0.17 * s, y + 0.04, z - 0.01), (0.1 * s, 0.1 * s, 0.17 * s), 0.035)
    m.box("glass", (x + side * 0.17 * s, y + 0.04, z + 0.0), (0.08 * s, 0.08 * s, 0.001 + 0.17 * s * 0.5)) if False else None


# ---------------------------------------------------------------------------------------------------------------
#  passenger cars
# ---------------------------------------------------------------------------------------------------------------
CARS = {
    # L, W, wheelbase, tyre r, belt heights, roof; profile keypoints (t = 0 front .. 1 rear)
    "sedan": dict(L=4.72, W=1.86, wb=2.82, r=0.335, tw=0.225, y0=0.19,
                  top=[(0, 0.60), (0.015, 0.68), (0.05, 0.77), (0.15, 0.83), (0.26, 0.88), (0.31, 0.95), (0.60, 0.97), (0.87, 1.02), (0.97, 1.0), (1, 0.86)],
                  wid=[(0, 0.80), (0.02, 0.92), (0.06, 0.98), (0.5, 1.0), (0.94, 0.98), (0.985, 0.92), (1, 0.82)],
                  cab=[(0.30, 0.95), (0.44, 1.38), (0.54, 1.47), (0.67, 1.45), (0.82, 1.06), (0.855, 1.0)], cabw=0.80, cabe=3.0,
                  shell=0.0),
    "suv": dict(L=4.62, W=1.92, wb=2.78, r=0.38, tw=0.245, y0=0.27,
                top=[(0, 0.76), (0.015, 0.84), (0.05, 0.92), (0.15, 1.00), (0.28, 1.06), (0.34, 1.12), (0.60, 1.14), (0.9, 1.14), (0.985, 1.08), (1, 0.98)],
                wid=[(0, 0.82), (0.02, 0.93), (0.06, 0.98), (0.5, 1.0), (0.94, 0.99), (0.985, 0.94), (1, 0.84)],
                cab=[(0.33, 1.10), (0.44, 1.60), (0.52, 1.72), (0.86, 1.73), (0.955, 1.66), (0.985, 1.20)], cabw=0.84, cabe=3.2),
    "hatch": dict(L=4.05, W=1.80, wb=2.55, r=0.31, tw=0.205, y0=0.18,
                  top=[(0, 0.58), (0.02, 0.68), (0.06, 0.78), (0.17, 0.83), (0.30, 0.86), (0.36, 0.92), (0.60, 0.95), (0.9, 0.99), (0.985, 0.96), (1, 0.84)],
                  wid=[(0, 0.82), (0.02, 0.93), (0.06, 0.98), (0.5, 1.0), (0.94, 0.98), (0.985, 0.92), (1, 0.84)],
                  cab=[(0.34, 0.92), (0.50, 1.38), (0.60, 1.46), (0.80, 1.45), (0.93, 1.30), (0.985, 0.98)], cabw=0.82, cabe=3.0),
}


def build_car(name, kind, paint, taxi=False, pillar="paint_black"):
    S = CARS[kind]
    m = Model(name)
    L, W, wb, r, tw, y0 = S["L"], S["W"], S["wb"], S["r"], S["tw"], S["y0"]
    hw = W / 2
    zf = -L / 2 + (0.92 if kind != "suv" else 0.90)
    zr = zf + wb
    arch_r = r * 1.20
    tz_ = [zf, zr]
    zs = list(np.linspace(-L / 2, L / 2, 22))
    for zc in tz_:
        zs += list(np.linspace(zc - arch_r * 1.15, zc + arch_r * 1.15, 11))
    zs += list(np.linspace(-L / 2, -L / 2 + 0.3, 6)) + list(np.linspace(L / 2 - 0.3, L / 2, 6))
    zs = sorted(set(round(float(z), 4) for z in zs if -L / 2 <= z <= L / 2))
    st = []
    for z in zs:
        t = (z + L / 2) / L
        top = prof(S["top"], t)
        w = hw * prof(S["wid"], t)
        low = y0 + (0.10 * (1 - t / 0.06) if t < 0.06 else 0) + (0.12 * ((t - 0.94) / 0.06) if t > 0.94 else 0)
        for zc in tz_:
            d = abs(z - zc) / (arch_r * 1.12)
            if d < 1:
                low = max(low, y0 + (r + arch_r * 0.92 - y0) * math.sqrt(1 - d * d) * 1.0 + 0.0)
        st.append((z, low, top, w, 3.6))
    loft(m, paint, st, nseg=22)
    # --- lower sill / bumper cladding (dark plastic strip) wraps the whole body
    for sx in (-1, 1):
        stripe(m, "dark_plastic", (sx * (hw * 0.985), y0 + 0.07, -L / 2 + L * 0.2), (sx * (hw * 0.985), y0 + 0.07, L / 2 - L * 0.2), 0.02, 0.10)
    # front and rear bumper lower valance
    m.box("dark_plastic", (0, y0 + 0.14, -L / 2 + 0.03), (W * 0.78, 0.13, 0.06))
    m.box("dark_plastic", (0, y0 + 0.14, L / 2 - 0.03), (W * 0.78, 0.13, 0.06))
    # --- greenhouse (glass loft), roof panel, pillars
    cab = S["cab"]
    c0, c1 = cab[0][0], cab[-1][0]
    cts = np.unique(np.concatenate([np.linspace(c0, c1, 12), [p[0] for p in cab]]))
    gst = []
    for t in cts:
        ytop = prof(cab, t)
        belt = prof(S["top"], t) - 0.045
        k = min(1, 4 * min(t - c0, c1 - t) / (c1 - c0) + 0.18)
        gst.append((-L / 2 + t * L, belt, max(ytop, belt + 0.02), hw * S["cabw"] * (0.80 + 0.20 * k) , S["cabe"]))
    loft(m, "glass", gst, nseg=18)
    # roof skin in body colour
    rt = [t for t in cts if cab[1][0] + 0.01 <= t <= cab[-2][0] - 0.005]
    rst = [(-L / 2 + t * L, prof(S["top"], t) - 0.045, prof(cab, t), hw * S["cabw"] * 0.98, S["cabe"]) for t in rt]
    loft(m, paint, rst, nseg=6, arc=(-0.62, 0.62), off=0.012)
    # window frame beading: dark strip along belt both sides
    b0, b1 = c0 + 0.03, c1 - 0.03
    for sx in (-1, 1):
        pts = [(sx * (hw * S["cabw"] * 0.995 + 0.004), prof(S["top"], t) + 0.012, -L / 2 + t * L) for t in np.linspace(b0, b1, 4)]
        for a, b in zip(pts[:-1], pts[1:]):
            stripe(m, "chrome" if kind != "suv" else "dark_plastic", a, b, 0.012, 0.018)
    # pillars: A (windscreen), B (door), C/D (rear). Located by cab profile.
    def tz(t):
        return -L / 2 + t * L
    ta, tr_ = cab[1][0], cab[-2][0]
    for sx in (-1, 1):
        X = lambda t, f=1.0: sx * (hw * S["cabw"] * f)
        # A pillar
        yb = prof(S["top"], cab[0][0]) - 0.03
        stripe(m, paint, (X(cab[0][0] + 0.005, 0.86), yb, tz(cab[0][0] + 0.005)), (X(ta, 0.99), prof(cab, ta) - 0.03, tz(ta)), 0.055, 0.05)
        # C/D pillar
        stripe(m, paint, (X(tr_, 0.99), prof(cab, tr_) - 0.03, tz(tr_)), (X(cab[-1][0] - 0.005, 0.88), prof(S["top"], cab[-1][0]) - 0.03, tz(cab[-1][0] - 0.005)), 0.075, 0.05)
        # B pillar vertical, between doors
        tb = ta + (tr_ - ta) * (0.50 if kind != "suv" else 0.46)
        stripe(m, pillar, (X(tb, 0.995) + sx * 0.004, prof(S["top"], tb), tz(tb)), (X(tb, 0.97) + sx * 0.004, prof(cab, tb) - 0.04, tz(tb)), 0.055, 0.02)
        # rear door pillar divider for the 2nd door pair
        # roof rails (SUV) / drip rail
        stripe(m, "alu" if kind == "suv" else pillar, (X(ta + 0.02, 0.965), prof(cab, ta + 0.02) - 0.02, tz(ta + 0.02)), (X(tr_ - 0.01, 0.965), prof(cab, tr_ - 0.01) - 0.02, tz(tr_ - 0.01)), 0.03, 0.03)
    # door seams (thin dark boxes along the flank) front/rear door + handles
    for sx in (-1, 1):
        sw = sx * (hw * 1.0 + 0.004)
        tf = 0.30
        for tt in (tf, tb if False else ta + (tr_ - ta) * 0.5, tr_ + 0.01):
            m.box("dark_plastic", (sw, (y0 + 0.35 + prof(S["top"], tt) - 0.05) / 2 + 0.02, tz(tt)), (0.006, prof(S["top"], tt) - y0 - 0.45, 0.012))
        for tt in (ta + (tr_ - ta) * 0.40, ta + (tr_ - ta) * 0.90):
            m.rbox("chrome" if kind != "suv" else "paint_black", (sw + sx * 0.004, prof(S["top"], tt) - 0.09, tz(tt)), (0.014, 0.025, 0.13), 0.01)
        mirror(m, sx * (hw * 0.95), prof(S["top"], 0.34) + 0.06, tz(0.345), sx, paint=paint)
        # side marker + character line
        stripe(m, "dark_plastic", (sx * (hw * 1.0 + 0.002), prof(S["top"], 0.22) - 0.12, tz(0.09)), (sx * (hw * 1.0 + 0.002), prof(S["top"], 0.9) - 0.15, tz(0.93)), 0.008, 0.014)
    # --- wheels + arches
    for sx in (-1, 1):
        for z in (zf, zr):
            xw = sx * (hw * 0.99 - tw * 0.5 - 0.02)
            car_wheel(m, (xw, r, z), r, tw, sx, spokes=5 if kind != "suv" else 6)
            arch_liner(m, sx * (hw * 0.60), sx * hw * 0.985, r, z, arch_r, sx)
            arch_lip(m, sx * (hw * 0.99), r, z, r, sx, w=0.05, out=0.0)
            m.cyl("steel", (xw - sx * tw * 0.4, r, z), (xw - sx * tw * 1.2, r, z), 0.05, seg=8)
    # --- lamps, grille, plates
    zF, zR = -L / 2, L / 2
    for sx in (-1, 1):
        yh = prof(S["top"], 0.03) - 0.09
        zh_ = zF + 0.095
        m.rbox("dark_plastic", (sx * hw * 0.70, yh, zh_ + 0.01), (hw * 0.44, 0.12, 0.17), 0.04)
        m.rbox("light_head", (sx * hw * 0.69, yh, zh_ - 0.01), (hw * 0.38, 0.085, 0.16), 0.035)
        m.box("light_amber", (sx * hw * 0.88, yh - 0.02, zh_ + 0.01), (hw * 0.10, 0.05, 0.12))
        m.cyl("light_head", (sx * hw * 0.62, y0 + 0.25, zF + 0.05), (sx * hw * 0.62, y0 + 0.25, zF + 0.0), 0.035, seg=8)
        # tail lamps wrapping around the corners
        yt = prof(S["top"], 0.985) - 0.10
        m.rbox("light_tail", (sx * hw * 0.76, yt, zR - 0.06), (hw * 0.42, 0.12, 0.12), 0.04)
        m.box("light_white", (sx * hw * 0.44, y0 + 0.24, zR - 0.02), (0.07, 0.05, 0.02))
        m.box("light_tail", (sx * hw * 0.90, y0 + 0.24, zR - 0.02), (0.10, 0.05, 0.02))
        if sx > 0:
            m.cyl("chrome", (sx * hw * 0.5, y0 + 0.10, zR - 0.1), (sx * hw * 0.5, y0 + 0.10, zR + 0.03), 0.035, seg=10)
    # grille
    gy = prof(S["top"], 0.02) - 0.18
    m.rbox("dark_plastic", (0, gy, zF + 0.025), (hw * 0.68, 0.19, 0.12), 0.04)
    for k in range(4):
        m.box("chrome", (0, gy - 0.065 + k * 0.045, zF + 0.0), (hw * 0.62, 0.012, 0.02))
    m.rbox("dark_plastic", (0, y0 + 0.15, zF + 0.025), (hw * 0.55, 0.09, 0.1), 0.03)
    m.box("chrome", (0, gy + 0.11, zF + 0.005), (hw * 0.70, 0.016, 0.03))
    plate(m, (0, y0 + 0.30, zF - 0.015), front=True)
    plate(m, (0, prof(S["top"], 0.97) - 0.07, zR + 0.012), front=False)
    # seam hood / trunk lids
    m.box("dark_plastic", (0, prof(S["top"], 0.31) + 0.0, tz(0.275)), (hw * 1.62, 0.008, 0.012))
    m.box("dark_plastic", (0, prof(S["top"], 0.9) + 0.0, tz(0.9)), (hw * 1.5, 0.008, 0.012)) if kind == "sedan" else None
    # hood panel line & antenna (shark fin / mast)
    m.cyl("dark_plastic", (0.0, prof(cab, 0.7) , tz(0.7)), (0.1, prof(cab, 0.7) + 0.22, tz(0.72)), 0.006, seg=5) if False else None
    m.rbox("paint_black", (0, prof(cab, 0.72) + 0.02, tz(0.72)), (0.07, 0.05, 0.2), 0.02)
    if kind == "suv":
        m.box("dark_plastic", (0, 0.40, zR - 0.02), (W * 0.8, 0.2, 0.06))
        for sx in (-1, 1):  # roof rail cross bars
            pass
    if taxi:
        m.box("dark_plastic", (0, 1.50, 0.05), (0.62, 0.15, 0.18))
        m.box("light_amber", (0, 1.52, 0.05), (0.58, 0.10, 0.185))
        m.box("light_white", (0.0, 1.52, 0.05), (0.40, 0.065, 0.19)) if False else None
        # checker stripe
        for k in range(10):
            m.box("paint_black" if k % 2 == 0 else "plate", (-hw * 1.0 - 0.003, y0 + 0.62 + (k % 2) * 0.0, -L / 2 + 0.7 + k * 0.1), (0.002, 0.045, 0.1)) if False else None
        for sx in (-1, 1):
            for k in range(18):
                m.box("paint_black" if k % 2 == 0 else "plate", (sx * (hw + 0.004), y0 + 0.50 + (k % 2) * 0.05, -L / 2 + 1.0 + k * 0.1), (0.004, 0.05, 0.1))
    m.meta = dict(len=L, width=W, height=float(max(p[1] for p in S["cab"])))
    return m


# ---------------------------------------------------------------------------------------------------------------
def _old_build_all():
    out = []
    out.append(build_car("car_sedan", "sedan", "car_paint"))
    out.append(build_car("car_suv", "suv", "car_paint"))
    out.append(build_car("car_hatch", "hatch", "car_paint"))
    out.append(build_car("car_taxi", "sedan", "car_paint", taxi=True))
    return out


# ===============================================================================================================
#  coachwork helpers for trucks / buses / airport equipment
# ===============================================================================================================
def rbody(m, mat, x0, x1, y0, y1, z0, z1, e=7.0, ch=0.05, nseg=16):
    """Rounded box (superellipse section, chamfered ends) spanning the given extents."""
    xc, w = (x0 + x1) / 2, (x1 - x0) / 2
    loft(m, mat, [(z0, y0 + ch, y1 - ch, w - ch, e, xc), (z0 + ch * 0.7, y0, y1, w, e, xc), (z1 - ch * 0.7, y0, y1, w, e, xc),
                  (z1, y0 + ch, y1 - ch, w - ch, e, xc)], nseg=nseg)


def truck_wheel(m, c, r, w, side, hub="steel"):
    k = w
    prof_ = [(-k / 2, r * 0.66), (-k * 0.46, r * 0.92), (-k * 0.40, r), (-k * 0.27, r), (-k * 0.24, r * 0.965), (-k * 0.07, r * 0.965),
             (-k * 0.04, r), (k * 0.04, r), (k * 0.07, r * 0.965), (k * 0.24, r * 0.965), (k * 0.27, r), (k * 0.40, r), (k * 0.46, r * 0.92), (k / 2, r * 0.66)]
    m.revolve("tyre", prof_, "x", c, seg=22)
    xo = side * k * 0.5
    m.revolve(hub, [(xo * 0.8, r * 0.62), (xo * 1.02, r * 0.58), (xo * 1.02, r * 0.28), (xo * 1.12, r * 0.26), (xo * 1.12, 0.001)], "x", c, seg=14)
    m.revolve("engine_dark", [(xo * 1.04, r * 0.44), (xo * 1.06, r * 0.40)], "x", c, seg=8)


def fender(m, paint, x, y, z, r, w, side, clear=1.14, a0=10, a1=170, mud=True):
    """Mudguard: half-pipe over a wheel of radius r centred at (x,y,z), x-width w."""
    n = 12
    angs = np.radians(np.linspace(a0, a1, n))
    P = np.zeros((n, 2, 3))
    for i, a in enumerate(angs):
        for j, dx in enumerate((-w / 2, w / 2)):
            P[i, j] = (x + dx, y + r * clear * math.sin(a), z + r * clear * math.cos(a))
    m.grid(paint, P, closed=False, ref=np.array([[x, y, z]] * n), flip=False)
    for j, dx in enumerate((-w / 2, w / 2)):
        pass
    if mud:
        m.box("rubber_seal", (x, y + r * 0.35, z + r * clear + 0.03), (w * 0.9, r * 0.9, 0.025))


def wheels(m, xs, zs, r, w, hub="steel", dual=None):
    for x in xs:
        s = 1 if x > 0 else -1
        for z in zs:
            truck_wheel(m, (x, r, z), r, w, s, hub)
            if dual and abs(z - dual[0]) < 1e-6:
                truck_wheel(m, (x - s * (w + 0.04), r, z), r, w, -s, hub)


def axle(m, x0, x1, y, z, r=0.07):
    m.cyl("steel", (x0, y, z), (x1, y, z), r, seg=8)
    m.cyl("engine_dark", (0, y, z), (0, y + 0.08, z), 0.0001, seg=3) if False else None


def hrail(m, p0, p1, h=0.9, posts=3, mat="paint_yellow", r=0.025):
    p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
    for t in np.linspace(0, 1, posts):
        b = p0 + (p1 - p0) * t
        m.cyl(mat, b, b + (0, h, 0), r, seg=6)
    m.cyl(mat, p0 + (0, h, 0), p1 + (0, h, 0), r, seg=6)
    m.cyl(mat, p0 + (0, h * 0.5, 0), p1 + (0, h * 0.5, 0), r * 0.8, seg=5)


def bumper(m, z, w, y, h=0.22, d=0.2, front=True, mat="dark_plastic", paint=None):
    s = -1 if front else 1
    m.rbox(mat, (0, y, z + s * d / 2), (w, h, d), 0.05)
    if paint:  # hazard stripes
        n = 10
        for k in range(n):
            ww = w / n
            if k % 2 == 0:
                m.box(paint, (-w / 2 + ww * (k + 0.5), y, z + s * (d + 0.004)), (ww, h * 0.8, 0.012))


def beacon(m, p, r=0.1, h=0.17):
    m.cyl("steel", (p[0], p[1], p[2]), (p[0], p[1] + 0.03, p[2]), r * 1.15, seg=10)
    m.revolve("beacon_amber", [(0.03, r), (0.1 * h / 0.17 + 0.03, r * 0.95), (h, r * 0.55), (h + 0.02, 0.001)], "y", p, seg=10)


def lightbar(m, c, w, mats=("light_red", "light_white"), d=0.28, h=0.1):
    n = 6
    m.rbox("dark_plastic", c, (w, h, d), 0.03)
    for k in range(n):
        m.box(mats[k % len(mats)], (c[0] - w / 2 + w * (k + 0.5) / n, c[1] + h * 0.15, c[2]), (w / n * 0.9, h * 0.85, d * 0.92))


def cab(m, paint, d, x, zf, depth, y0, y1, gy0, gy1, steps=True, mirrors=True, sunvisor=True, side_win=True, roof=True, e=6.0, win_z=(0.05, 0.9), hood=0.0):
    """Cab-over shell. d=-1: front faces -Z (default); d=+1 faces +Z. zf = z of the front face, depth = cab length.
    gy0..gy1 = glazing band. Adds windscreen, side windows, doors seams + handles, mirrors, wipers, steps, lamps, grille."""
    z0, z1 = (zf, zf - d * depth) if d < 0 else (zf, zf + depth)
    lo, hi = (min(z0, z1), max(z0, z1))
    # hollow cab: solid lower body (door panels / dash), roof slab and corner pillars leave the glazing band open so
    # the seated driver (placed by the engine) is visible through the clear glass
    rbody(m, paint, -x, x, y0, gy0, lo, hi, e=e, ch=0.07)
    rbody(m, paint, -x, x, gy1, y1, lo, hi, e=e, ch=0.05)
    for sx in (-1, 1):
        for zz in (lo + 0.06, hi - 0.06):
            m.box(paint, (sx * (x - 0.06), (gy0 + gy1) / 2, zz), (0.12, gy1 - gy0 + 0.02, 0.12))
    m.box(paint, (0, (gy0 + gy1) / 2, hi - 0.03), (2 * x - 0.1, gy1 - gy0 + 0.02, 0.06))      # rear cab wall
    m.box("dark_plastic", (0, gy0 + 0.02, (lo + hi) / 2), (2 * x - 0.2, 0.02, hi - lo - 0.2))   # dash / floor trim
    zfront = zf
    sgn = -d  # outward normal direction of the front face is  d  (d=-1 -> -z)
    zc = (lo + hi) / 2
    # windscreen: glass band slightly proud + dark frame
    gz = zfront + d * 0.004
    m.box("glass", (0, (gy0 + gy1) / 2, gz), (2 * x * 0.90, gy1 - gy0, 0.02))
    for sx in (-1, 1):
        m.box("dark_plastic", (sx * x * 0.915, (gy0 + gy1) / 2, gz + d * 0.003), (0.05, gy1 - gy0 + 0.03, 0.026))
    m.box("dark_plastic", (0, gy1 + 0.015, gz + d * 0.003), (2 * x * 0.94, 0.04, 0.026))
    m.box("dark_plastic", (0, gy0 - 0.015, gz + d * 0.003), (2 * x * 0.94, 0.05, 0.026))
    m.box("dark_plastic", (0, (gy0 + gy1) / 2, gz + d * 0.004), (0.035, gy1 - gy0, 0.026))  # centre divider
    if sunvisor:
        m.box("paint_black", (0, gy1 + 0.07, zfront - d * 0.05), (2 * x * 0.9, 0.03, 0.14))
    # wipers
    for sx in (-0.5, 0.15):
        m.cyl("dark_plastic", (sx * x, gy0 + 0.03, gz + d * 0.012), (sx * x + 0.35 * x, gy0 + 0.30 * (gy1 - gy0), gz + d * 0.012), 0.008, seg=5)
    # side windows + door seams + handles
    za, zb = zfront - d * depth * win_z[0] * -1 if False else None, None
    for sx in (-1, 1):
        xs = sx * (x + 0.006)
        if side_win:
            z_a = zfront - d * (-depth * 0.10) if False else zfront - d * depth * 0.13
            z_b = zfront - d * depth * 0.88
            zm, zl = (z_a + z_b) / 2, abs(z_b - z_a)
            m.box("glass", (xs, (gy0 + gy1) / 2 + 0.02, zm), (0.012, gy1 - gy0, zl * 0.82))
            m.box("dark_plastic", (xs, gy1 + 0.04, zm), (0.014, 0.04, zl * 0.86))
            m.box("dark_plastic", (xs, gy0 - 0.02, zm), (0.014, 0.04, zl * 0.86))
            m.box("dark_plastic", (xs, (gy0 + gy1) / 2 + 0.02, z_a - d * 0.01), (0.014, gy1 - gy0 + 0.06, 0.04))
            m.box("dark_plastic", (xs, (gy0 + gy1) / 2 + 0.02, z_b + d * 0.02), (0.014, gy1 - gy0 + 0.06, 0.05))
            # door seams
            m.box("dark_plastic", (xs, (y0 + gy1) / 2 - 0.1, z_a), (0.008, gy1 - y0 - 0.1, 0.012))
            m.box("dark_plastic", (xs, (y0 + gy1) / 2 - 0.1, z_b), (0.008, gy1 - y0 - 0.1, 0.012))
            m.box("dark_plastic", (xs, y0 + 0.28, zm), (0.008, 0.012, zl))
            m.box("steel", (xs + sx * 0.012, gy0 - 0.20, z_b + d * 0.24), (0.02, 0.03, 0.15))
        if mirrors:
            mx, my = sx * (x + 0.05), gy1 - 0.15
            m.cyl("steel", (sx * x, my, zfront - d * 0.20), (sx * (x + 0.32), my + 0.05, zfront - d * 0.10), 0.015, seg=6)
            m.cyl("steel", (sx * (x + 0.30), my - 0.28, zfront - d * 0.08), (sx * (x + 0.30), my + 0.26, zfront - d * 0.08), 0.014, seg=6)
            m.rbox("paint_black", (sx * (x + 0.36), my + 0.04, zfront - d * 0.08), (0.07, 0.40, 0.19), 0.03)
        if steps:
            m.box("steel", (sx * (x + 0.04), y0 - 0.08, zfront - d * (depth * 0.55)), (0.14, 0.04, 0.42))
            m.box("steel", (sx * (x + 0.04), y0 - 0.38, zfront - d * (depth * 0.55)), (0.14, 0.04, 0.42))
    # grille + lamps on the front face
    fz = zfront + d * 0.006
    gw = x * 1.45
    m.rbox("dark_plastic", (0, y0 + (gy0 - y0) * 0.45, fz), (gw, (gy0 - y0) * 0.55, 0.03), 0.02) if False else m.box("dark_plastic", (0, y0 + (gy0 - y0) * 0.42, fz), (gw, (gy0 - y0) * 0.55, 0.03))
    for k in range(4):
        m.box("steel", (0, y0 + (gy0 - y0) * (0.2 + k * 0.14), fz + d * 0.012), (gw * 0.95, 0.014, 0.012))
    for sx in (-1, 1):
        m.rbox("light_head", (sx * x * 0.80, y0 + (gy0 - y0) * 0.55, fz + d * 0.004), (x * 0.26, 0.12, 0.05), 0.02)
        m.box("light_amber", (sx * x * 0.80, y0 + (gy0 - y0) * 0.20, fz + d * 0.004), (x * 0.26, 0.05, 0.04))
    m.box("plate", (0, y0 + 0.16, fz + d * 0.012), (0.52, 0.11, 0.012))
    return (lo, hi)


def tail_lights(m, z, x, y, d_out=1, w=0.22, h=0.14):
    for sx in (-1, 1):
        m.rbox("light_tail", (sx * x * 0.82, y, z + d_out * 0.005), (w, h, 0.04), 0.02)
        m.box("light_amber", (sx * x * 0.82, y - h * 0.9, z + d_out * 0.005), (w, 0.05, 0.035))
    m.box("plate", (0, y - 0.14, z + d_out * 0.008), (0.5, 0.11, 0.012))


def ladder(m, p0, p1, w=0.4, rungs=6, mat="steel"):
    p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
    for sx in (-w / 2, w / 2):
        m.cyl(mat, p0 + (sx, 0, 0), p1 + (sx, 0, 0), 0.02, seg=6)
    for k in range(rungs):
        t = (k + 0.5) / rungs
        c = p0 + (p1 - p0) * t
        m.cyl(mat, c + (-w / 2, 0, 0), c + (w / 2, 0, 0), 0.014, seg=5)


def chassis_rails(m, z0, z1, y, w=0.55, mat="engine_dark"):
    for sx in (-1, 1):
        m.box(mat, (sx * w, y, (z0 + z1) / 2), (0.12, 0.2, abs(z1 - z0)))


# ===============================================================================================================
#  AIRPORT GROUND SUPPORT EQUIPMENT   (keep names + facing: front -Z)
# ===============================================================================================================
def v_tug():
    m = Model("tug")
    P = "paint_yellow"
    rbody(m, P, -1.22, 1.22, 0.38, 1.30, -0.35, 2.62, e=6, ch=0.1)        # rear body / engine bay
    cab(m, P, -1, 1.12, -2.35, 2.0, 0.55, 2.15, 1.22, 1.98, steps=True, e=5)
    m.box(P, (0, 2.17, -1.35), (2.1, 0.07, 1.9))                       # roof
    m.box("dark_plastic", (0, 2.215, -1.35), (1.9, 0.02, 1.7))
    beacon(m, (0, 2.22, -0.8))
    # ballast / counterweight block with hazard bumper, tow hitch
    rbody(m, "paint_black", -1.2, 1.2, 0.30, 0.95, 2.45, 2.85, e=6, ch=0.05)
    bumper(m, 2.86, 2.3, 0.62, 0.25, 0.1, front=False, mat="dark_plastic", paint="paint_yellow")
    m.cyl("steel", (0, 0.58, 2.8), (0, 0.58, 3.08), 0.07, seg=8)
    m.cyl("steel", (0, 0.50, 3.06), (0, 0.70, 3.06), 0.13, seg=10)
    bumper(m, -2.36, 2.3, 0.42, 0.28, 0.16, front=True, paint="paint_yellow")
    wheels(m, (-1.12, 1.12), (-1.45, 1.55), 0.5, 0.46)
    for sx in (-1, 1):
        for z in (-1.45, 1.55):
            fender(m, "paint_black", sx * 1.12, 0.5, z, 0.5, 0.58, sx, clear=1.12)
        m.box("steel", (sx * 1.23, 0.62, 0.05), (0.04, 0.05, 1.2))
    for sx in (-1, 1):                                      # exhaust stack + radiator louvres on hood
        pass
    m.cyl("steel", (0.85, 1.28, 1.6), (0.85, 2.05, 1.6), 0.055, seg=8)
    m.cyl("engine_dark", (0.85, 2.05, 1.6), (0.85, 2.08, 1.6), 0.07, seg=8)
    for k in range(6):
        m.box("dark_plastic", (-0.55, 1.315, 0.3 + k * 0.22), (0.7, 0.012, 0.07))
    tail_lights(m, 2.86, 1.2, 0.95)
    m.box("paint_white", (1.23, 1.0, 0.8), (0.004, 0.22, 0.55))        # number plate / ID patch
    m.box("light_white", (0, 2.18, -2.3), (0.6, 0.05, 0.06))
    return m


def v_stair():
    m = Model("stair_truck")
    P = "paint_white"
    rbody(m, P, -1.2, 1.2, 0.55, 1.30, -1.2, 3.1, e=6, ch=0.08)
    cab(m, P, -1, 1.12, -3.05, 1.75, 0.65, 2.55, 1.55, 2.30, e=5)
    m.box(P, (0, 2.58, -2.15), (2.15, 0.06, 1.65))
    beacon(m, (0.7, 2.62, -2.15))
    # stair: stringers, treads, rails, landing, canopy
    za, zb, ya, yb = -0.95, 3.35, 1.45, 3.45
    for sx in (-1, 1):
        stripe(m, "steel", (sx * 0.64, ya - 0.1, za), (sx * 0.64, yb - 0.1, zb), 0.07, 0.30)
        stripe(m, "paint_yellow", (sx * 0.64, ya + 0.9, za), (sx * 0.64, yb + 0.9, zb), 0.04, 0.04)
        for t in np.linspace(0, 1, 5):
            p = np.array([sx * 0.64, ya + (yb - ya) * t, za + (zb - za) * t])
            m.cyl("paint_yellow", p, p + (0, 0.9, 0), 0.022, seg=6)
        stripe(m, "paint_yellow", (sx * 0.64, ya + 0.45, za), (sx * 0.64, yb + 0.45, zb), 0.03, 0.03)
    n = 11
    for k in range(n):
        t = (k + 0.5) / n
        m.box("alu", (0, ya + (yb - ya) * t, za + (zb - za) * t), (1.18, 0.05, 0.33))
        m.box("rubber_seal", (0, ya + (yb - ya) * t + 0.028, za + (zb - za) * t), (1.1, 0.008, 0.04))
    # landing platform + rails + rear bumper that docks on the fuselage
    m.box("alu", (0, yb + 0.02, zb + 0.75), (1.5, 0.07, 1.5))
    m.box("steel", (0, yb - 0.12, zb + 0.75), (1.4, 0.18, 1.4))
    for sx in (-1, 1):
        hrail(m, (sx * 0.74, yb, zb), (sx * 0.74, yb, zb + 1.5), 0.95, 3, "paint_yellow")
    hrail(m, (-0.74, yb, zb + 1.5), (0.74, yb, zb + 1.5), 0.95, 3, "paint_yellow")
    rbody(m, "rubber_seal", -0.75, 0.75, yb + 0.05, yb + 0.85, zb + 1.5, zb + 1.62, e=4, ch=0.02)
    m.box("paint_yellow", (0, yb + 1.0, zb + 1.5), (1.5, 0.05, 0.05))
    # roof canopy over the landing
    for sx in (-1, 1):
        m.cyl("steel", (sx * 0.74, yb + 0.02, zb + 0.15), (sx * 0.74, yb + 1.9, zb + 0.15), 0.03, seg=6)
    m.box(P, (0, yb + 1.92, zb + 0.78), (1.7, 0.05, 1.8))
    # lift scissor / hydraulic rams under the staircase
    m.cyl("steel", (0, 1.25, 0.2), (0, 2.5, 2.2), 0.07, seg=8)
    m.cyl("steel", (-0.4, 1.3, 1.2), (-0.4, 2.7, 2.9), 0.05, seg=6)
    m.cyl("steel", (0.4, 1.3, 1.2), (0.4, 2.7, 2.9), 0.05, seg=6)
    wheels(m, (-1.1, 1.1), (-2.2, 1.7), 0.5, 0.44)
    for sx in (-1, 1):
        for z in (-2.2, 1.7):
            fender(m, "paint_white", sx * 1.1, 0.5, z, 0.5, 0.52, sx, clear=1.12)
        m.box("steel", (sx * 1.25, 0.9, 3.0), (0.05, 0.5, 0.05))
        m.cyl("steel", (sx * 1.15, 0.55, 3.0), (sx * 1.15, 0.12, 3.0), 0.05, seg=6)   # outrigger legs
        m.box("steel", (sx * 1.15, 0.1, 3.0), (0.3, 0.04, 0.3))
    bumper(m, -3.06, 2.35, 0.7, 0.28, 0.16, paint="paint_yellow")
    m.box("paint_white", (0, 1.5, 3.15), (2.3, 0.7, 0.04))
    tail_lights(m, 3.12, 1.15, 1.1)
    m.box("paint_blue", (1.26, 1.1, -0.5), (0.004, 0.3, 2.2))       # livery stripe
    m.box("paint_blue", (-1.26, 1.1, -0.5), (0.004, 0.3, 2.2))
    return m


def v_pax_bus():
    """Apron passenger bus (Cobus-style), 11.4 x 2.8 x 3.0, wide doors both sides."""
    m = Model("pax_bus")
    P, S = "paint_blue", "paint_white"
    rbody(m, P, -1.4, 1.4, 0.45, 2.92, -5.7, 5.7, e=7, ch=0.22)
    m.box(S, (0, 0.80, 0), (2.82, 0.10, 11.1))                    # waist stripe
    rbody(m, "dark_plastic", -1.38, 1.38, 0.42, 0.62, -5.75, 5.75, e=7, ch=0.04)
    # windscreens (front + rear), side window bands
    m.box("glass", (0, 2.18, -5.725), (2.45, 1.1, 0.04)); m.box("glass", (0, 2.18, 5.725), (2.45, 1.0, 0.04))
    m.box("dark_plastic", (0, 2.82, -5.74), (2.55, 0.1, 0.05))
    zs = [-4.55, -3.05, -1.55, 3.55, 5.05]   # window bays; doors at z -0.2..2.0 and -5.2..
    for sx in (-1, 1):
        x = sx * 1.412
        for z in (-4.4, -3.0, -1.6):
            m.box("glass", (x, 2.15, z), (0.015, 1.05, 1.3))
            m.box("dark_plastic", (x, 2.15, z), (0.012, 1.12, 1.38)) if False else None
        for z in (3.6, 5.0):
            m.box("glass", (x, 2.15, z), (0.015, 1.05, 1.3))
        # double doors
        for zz in (0.0, 1.95):
            m.box("glass", (x, 1.65, 0.5 + zz * 0.0 + (zz - 1.0) * 0.0 + (-0.0)), (0.0, 0.0, 0.0)) if False else None
        for z in (-0.35, 0.95, 2.25):
            pass
        m.box("glass", (x, 1.7, 0.05), (0.015, 2.0, 2.45))
        m.box("dark_plastic", (x, 1.7, 0.05), (0.01, 2.1, 0.05))
        for z in (-1.2, 1.3):
            m.box("dark_plastic", (x, 1.7, z + 0.0), (0.012, 2.1, 0.05))
        m.box("dark_plastic", (x, 1.7, 0.05 + 0.0), (0.013, 2.1, 0.03))
        m.box("steel", (x + sx * 0.02, 0.6, 0.05), (0.05, 0.06, 2.5))   # step
        m.box("dark_plastic", (x, 2.82, 0.0), (0.01, 0.08, 11.2))     # window frame top
        mx = sx * 1.52
        m.cyl("steel", (sx * 1.38, 2.35, -5.55), (mx, 2.5, -5.62), 0.015, seg=6)
        m.rbox("paint_black", (sx * 1.56, 2.46, -5.6), (0.07, 0.5, 0.2), 0.03)
    m.box("light_white", (0, 2.9, -5.69), (1.2, 0.1, 0.03))                      # destination sign
    m.box("paint_black", (0, 2.9, -5.69), (1.3, 0.14, 0.02))
    # roof gear
    rbody(m, "paint_grey", -0.95, 0.95, 2.92, 3.14, -1.0, 4.4, e=4, ch=0.06)
    for k in range(5):
        m.cyl("dark_plastic", (0, 3.14, -0.5 + k * 0.85), (0, 3.18, -0.5 + k * 0.85), 0.2, seg=10)
    beacon(m, (0, 2.92, 5.2), 0.1)
    for sx in (-1, 1):                                                          # interior poles / seats glimpsed
        for z in (-4.4, -1.6, 3.6):
            m.cyl("steel", (sx * 0.8, 0.7, z), (sx * 0.8, 2.8, z), 0.025, seg=5)
    wheels(m, (-1.2, 1.2), (-3.7, 3.9), 0.52, 0.42)
    for sx in (-1, 1):
        for z in (-3.7, 3.9):
            m.box("dark_plastic", (sx * 1.35, 0.55, z), (0.08, 0.04, 0.04)) if False else None
            fender(m, "dark_plastic", sx * 1.2, 0.52, z, 0.52, 0.5, sx, clear=1.1, mud=False)
    tail_lights(m, 5.72, 1.35, 0.95)
    bumper(m, -5.72, 2.7, 0.55, 0.3, 0.08, front=True)
    for sx in (-1, 1):
        m.rbox("light_head", (sx * 1.0, 0.95, -5.72), (0.4, 0.14, 0.05), 0.03)
    m.box("plate", (0, 0.68, -5.78), (0.52, 0.11, 0.012))
    return m


def v_bag_tractor():
    m = Model("bag_tractor")
    P = "paint_yellow"
    rbody(m, P, -0.76, 0.76, 0.38, 1.12, -0.35, 1.55, e=6, ch=0.08)
    # open ROPS cab: seat, steering, roll bars, windshield
    m.box("seat_fabric", (0.0, 1.17, 0.3), (0.52, 0.1, 0.5))
    m.box("seat_fabric", (0.0, 1.45, 0.58), (0.52, 0.5, 0.1))
    m.cyl("dark_plastic", (0, 1.14, -0.18), (0, 1.5, -0.35), 0.02, seg=6)
    m.revolve("dark_plastic", [(0, 0.17), (0.03, 0.17)], "z", (0, 1.52, -0.4), seg=12) if False else None
    rbody(m, P, -0.74, 0.74, 0.35, 1.22, -1.5, -0.3, e=5, ch=0.1)       # bonnet
    for sx in (-1, 1):
        m.cyl("steel", (sx * 0.62, 1.1, -0.35), (sx * 0.62, 2.1, -0.35), 0.035, seg=8)
        m.cyl("steel", (sx * 0.62, 1.1, 0.95), (sx * 0.62, 2.1, 0.95), 0.035, seg=8)
        m.cyl("steel", (sx * 0.62, 2.1, -0.35), (sx * 0.62, 2.1, 0.95), 0.035, seg=8)
    m.box(P, (0, 2.14, 0.3), (1.4, 0.06, 1.5))
    m.box("glass", (0, 1.62, -0.42), (1.2, 0.5, 0.02))
    m.box("dark_plastic", (0, 1.9, -0.42), (1.3, 0.04, 0.03))
    beacon(m, (0, 2.17, 0.3), 0.07, 0.12)
    # front lamps/bumper, tow hook
    bumper(m, -1.5, 1.55, 0.55, 0.22, 0.12, paint="paint_yellow")
    for sx in (-1, 1):
        m.rbox("light_head", (sx * 0.5, 0.97, -1.5), (0.22, 0.1, 0.05), 0.02)
        m.box("light_amber", (sx * 0.62, 0.8, -1.5), (0.1, 0.06, 0.04))
    m.box("dark_plastic", (0, 0.8, -1.52), (0.7, 0.2, 0.03))
    m.box("plate", (0, 0.5, -1.58), (0.4, 0.09, 0.012))
    rbody(m, "paint_black", -0.6, 0.6, 0.3, 0.7, 1.45, 1.75, e=5, ch=0.04)
    m.cyl("steel", (0, 0.52, 1.7), (0, 0.52, 1.98), 0.05, seg=8)
    m.cyl("steel", (0, 0.45, 1.97), (0, 0.65, 1.97), 0.09, seg=10)
    wheels(m, (-0.72, 0.72), (-0.85, 1.05), 0.36, 0.32)
    for sx in (-1, 1):
        for z in (-0.85, 1.05):
            fender(m, "paint_black", sx * 0.72, 0.36, z, 0.36, 0.38, sx, clear=1.15)
    tail_lights(m, 1.76, 0.7, 0.9)
    return m


def v_bag_cart():
    """Baggage dolly (3.0 x 1.95): deck with side rails, tow bar eye at -Z, small fenders."""
    m = Model("bag_cart")
    m.rbox("steel", (0, 0.50, 0), (1.9, 0.10, 3.0), 0.03)
    for sx in (-1, 1):
        m.box("paint_grey", (sx * 0.95, 0.55, 0), (0.05, 0.12, 3.0))
        for z in np.linspace(-1.45, 1.45, 5):
            m.cyl("paint_grey", (sx * 0.95, 0.55, z), (sx * 0.95, 1.0, z), 0.018, seg=5)
        m.cyl("paint_grey", (sx * 0.95, 1.0, -1.45), (sx * 0.95, 1.0, 1.45), 0.018, seg=5)
        m.cyl("paint_grey", (sx * 0.95, 0.78, -1.45), (sx * 0.95, 0.78, 1.45), 0.014, seg=5)
    m.cyl("paint_grey", (-0.95, 1.0, 1.45), (0.95, 1.0, 1.45), 0.018, seg=6)
    m.cyl("paint_grey", (-0.95, 0.75, 1.45), (0.95, 0.75, 1.45), 0.014, seg=5)
    m.box("paint_grey", (0, 0.57, 0), (1.8, 0.02, 2.9))
    for k in range(9):   # deck slats
        m.box("steel", (0, 0.565, -1.3 + k * 0.33), (1.82, 0.014, 0.03))
    # drawbar + eye + turntable
    m.cyl("steel", (0, 0.42, -1.45), (0, 0.38, -2.5), 0.045, seg=8)
    m.cyl("steel", (-0.3, 0.42, -0.9), (0, 0.38, -2.4), 0.03, seg=6)
    m.cyl("steel", (0.3, 0.42, -0.9), (0, 0.38, -2.4), 0.03, seg=6)
    m.revolve("steel", [(0, 0.08), (0.03, 0.08)], "y", (0, 0.36, -2.5), seg=10) if False else None
    m.revolve("engine_dark", [(0.0, 0.06), (0.08, 0.04)], "x", (0, 0.38, -2.5), seg=8)
    m.cyl("steel", (0, 0.35, -2.5), (0, 0.45, -2.5), 0.07, seg=10)
    m.box("steel", (0, 0.42, 1.2), (1.3, 0.05, 0.12))
    wheels(m, (-0.88, 0.88), (-1.1, 1.1), 0.27, 0.2)
    for sx in (-1, 1):
        for z in (-1.1, 1.1):
            fender(m, "paint_grey", sx * 0.88, 0.27, z, 0.27, 0.26, sx, clear=1.18, a0=5, a1=175, mud=False)
        m.cyl("steel", (sx * 0.88, 0.27, -1.1), (sx * 0.88, 0.5, -1.1), 0.02, seg=5)
    m.box("light_red", (0.85, 0.55, 1.51), (0.1, 0.05, 0.02)); m.box("light_red", (-0.85, 0.55, 1.51), (0.1, 0.05, 0.02))
    return m


def v_fuel():
    """Refueller: 4 x 2 axle-ish tanker, 8.4 m. Elliptical tank on a subframe, dome, walkway, ladder, hose reels."""
    m = Model("fuel_truck")
    P, T = "paint_white", "paint_white"
    chassis_rails(m, -2.5, 4.3, 0.95, 0.55)
    rbody(m, "paint_grey", -1.2, 1.2, 0.8, 1.15, -2.4, 4.3, e=5, ch=0.05)
    cab(m, P, -1, 1.2, -4.25, 1.95, 0.95, 3.05, 1.75, 2.65, e=5)
    m.box(P, (0, 3.08, -3.3), (2.3, 0.06, 1.85))
    # tank: elliptical section, domed ends
    loft(m, T, [(-2.25, 1.35, 3.05, 0.55, 2.4), (-2.05, 1.2, 3.3, 1.02, 2.4), (-1.7, 1.15, 3.42, 1.12, 2.4), (3.6, 1.15, 3.42, 1.12, 2.4),
               (3.95, 1.2, 3.3, 1.02, 2.4), (4.15, 1.35, 3.1, 0.6, 2.4)], nseg=28)
    for z in (-0.6, 0.9, 2.4):
        loft(m, "steel", [(z - 0.03, 1.14, 3.43, 1.125, 2.4), (z + 0.03, 1.14, 3.43, 1.125, 2.4)], nseg=24, caps=False)  # tank bands
    m.rbox("paint_red", (0, 2.3, 0.0), (2.27, 0.28, 5.5), 0.04) if False else None
    for sx in (-1, 1):
        m.box("paint_red", (sx * 1.1, 2.2, 0.9), (0.03, 0.30, 5.0))        # hazard band
        m.box("paint_white", (sx * 1.115, 2.2, 0.9), (0.005, 0.18, 1.2))
    # walkway, manway domes, vapour recovery, vents
    m.box("alu", (0, 3.45, 0.9), (0.7, 0.03, 5.2))
    for z in (-0.9, 1.5, 3.2):
        m.cyl("steel", (0.0, 3.43, z), (0.0, 3.62, z), 0.30, seg=14)
        m.revolve("engine_dark", [(0, 0.1), (0.05, 0.28)], "y", (0, 3.62, z), seg=10)
    hrail(m, (-0.55, 3.45, -1.5), (-0.55, 3.45, 3.6), 0.6, 5, "steel", 0.015)
    hrail(m, (0.55, 3.45, -1.5), (0.55, 3.45, 3.6), 0.6, 5, "steel", 0.015)
    ladder(m, (-0.2, 1.3, 4.35), (-0.2, 3.4, 4.35), 0.4, 7)
    # rear equipment cabinet: hose reel, couplings, filter vessel, valves
    m.box("paint_grey", (0, 1.55, 4.28), (2.1, 0.8, 0.12))
    m.revolve("paint_red", [(-0.12, 0.38), (0.12, 0.38)], "z", (-0.5, 1.7, 4.45), seg=16) if False else None
    m.revolve("paint_red", [(0.0, 0.40), (0.05, 0.42), (0.3, 0.42), (0.35, 0.40)], "z", (-0.5, 1.7, 4.3), seg=18)
    m.revolve("steel", [(0.0, 0.05), (0.38, 0.05)], "z", (-0.5, 1.7, 4.3), seg=6)
    m.cyl("paint_grey", (0.55, 1.1, 4.45), (0.55, 2.0, 4.45), 0.17, seg=12)            # filter vessel
    m.cyl("steel", (0.55, 2.0, 4.45), (0.55, 2.1, 4.45), 0.1, seg=8)
    for k in range(3):
        m.cyl("steel", (-1.05, 1.05 + k * 0.17, 4.2), (-1.05, 1.05 + k * 0.17, 4.5), 0.05, seg=8)
        m.cyl("paint_yellow", (-1.05, 1.05 + k * 0.17, 4.5), (-1.05, 1.05 + k * 0.17, 4.56), 0.06, seg=8)
    for sx in (-1, 1):                                     # side tool lockers
        for z in (-0.8, 0.7, 2.2):
            m.box("alu", (sx * 1.14, 1.0, z), (0.1, 0.35, 0.9)) if False else None
        m.box("steel", (sx * 1.2, 1.0, 0.7), (0.1, 0.32, 3.0))
    # wheels (3 axles: steer + tandem)
    zs = (-3.2, 1.3, 3.0)
    wheels(m, (-1.12, 1.12), zs, 0.52, 0.44)
    for sx in (-1, 1):
        for z in zs:
            fender(m, "paint_grey", sx * 1.12, 0.52, z, 0.52, 0.55, sx, clear=1.1)
        for z in (-3.2, 1.3, 3.0):
            axle(m, sx * 0.4, sx * 1.1, 0.52, z, 0.08)
    beacon(m, (0, 3.09, -3.0), 0.09)
    bumper(m, -4.27, 2.45, 0.6, 0.3, 0.18, paint="paint_red")
    tail_lights(m, 4.4, 1.2, 1.05)
    bumper(m, 4.36, 2.4, 0.62, 0.22, 0.1, front=False, paint="paint_red")
    return m


def v_loader():
    """Main-deck cargo loader: wide platform with roller deck on a scissor lift (+Z end = operator cab)."""
    m = Model("cargo_loader")
    B = "paint_blue"
    rbody(m, B, -1.4, 1.4, 0.65, 1.30, -2.3, 1.1, e=6, ch=0.08)               # chassis
    # cab at the rear (+Z) facing +Z
    cab(m, B, 1, 1.1, 1.1, 1.5, 0.75, 2.45, 1.45, 2.2, e=5)
    m.box(B, (0, 2.48, 1.85), (2.15, 0.06, 1.55))
    beacon(m, (0, 2.52, 1.85))
    # scissor lift (folded) + platform
    py = 1.62
    for sx in (-1, 1):
        for (a, b) in (((-1.9, 1.35), (-0.5, 1.6)), ((-0.5, 1.35), (-1.9, 1.6))):
            m.cyl("steel", (sx * 1.0, a[1], a[0]), (sx * 1.0, b[1], b[0]), 0.05, seg=6)
    m.cyl("steel", (-1.0, 1.4, -1.1), (1.0, 1.4, -1.1), 0.05, seg=8)
    rbody(m, B, -1.3, 1.3, py - 0.02, py + 0.14, -3.3, -0.55, e=6, ch=0.03)
    m.box("alu", (0, py + 0.145, -1.95), (2.5, 0.02, 2.65))
    for k in range(11):                                                       # roller deck
        m.cyl("steel", (-1.2, py + 0.17, -3.1 + k * 0.23), (1.2, py + 0.17, -3.1 + k * 0.23), 0.04, seg=6)
    # side guard rails + bumper pads at the aircraft end
    for sx in (-1, 1):
        hrail(m, (sx * 1.3, py + 0.14, -3.2), (sx * 1.3, py + 0.14, -0.7), 0.85, 4, "paint_yellow", 0.025)
    rbody(m, "rubber_seal", -1.2, 1.2, py + 0.02, py + 0.22, -3.42, -3.3, e=4, ch=0.02)
    m.box("paint_yellow", (0, py + 0.9, -0.7), (2.6, 0.04, 0.04))
    bumper(m, 2.62, 2.75, 0.7, 0.28, 0.1, front=False, paint="paint_yellow")
    wheels(m, (-1.2, 1.2), (-1.6, 1.8), 0.55, 0.46)
    for sx in (-1, 1):
        for z in (-1.6, 1.8):
            fender(m, "dark_plastic", sx * 1.2, 0.55, z, 0.55, 0.58, sx, clear=1.08, mud=False)
        m.cyl("steel", (sx * 1.3, 0.8, -2.5), (sx * 1.3, 0.1, -2.5), 0.05, seg=6)   # stabiliser
        m.box("steel", (sx * 1.3, 0.08, -2.5), (0.4, 0.04, 0.4))
    for sx in (-1, 1):
        m.rbox("light_head", (sx * 0.9, 0.95, -2.3), (0.3, 0.12, 0.05), 0.02)
    tail_lights(m, 2.62, 1.2, 1.0)
    return m


def v_loader_belt():
    """Conveyor belt; origin at the hinge end, extends toward -Z for 6 m. Top surface ~ y=+0.06."""
    m = Model("loader_belt")
    m.box("belt_rubber", (0, 0.0, -3.0), (0.95, 0.06, 5.9))
    for k in range(19):                                       # cleats
        m.box("rubber_seal", (0, 0.07, -0.35 - k * 0.3), (0.9, 0.035, 0.05))
    for sx in (-1, 1):                                        # side guards, steel channel + rubber lip
        m.box("steel", (sx * 0.56, 0.12, -3.0), (0.06, 0.3, 6.0))
        m.box("rubber_seal", (sx * 0.52, 0.30, -3.0), (0.03, 0.06, 6.0))
        m.box("paint_orange", (sx * 0.595, 0.12, -3.0), (0.012, 0.18, 5.7))
        m.box("steel", (sx * 0.45, -0.12, -3.0), (0.06, 0.2, 5.8))
        for z in (-0.4, -1.6, -2.8, -4.0, -5.2):
            m.box("steel", (sx * 0.5, -0.1, z), (0.1, 0.06, 0.08))
    m.box("steel", (0, -0.2, -3.0), (0.98, 0.04, 5.8))
    for z in (-0.12, -5.88):                                  # end rollers
        m.cyl("steel", (-0.46, 0.0, z), (0.46, 0.0, z), 0.07, seg=10)
    m.box("dark_plastic", (0, 0.08, -6.05), (1.15, 0.22, 0.12))              # rubber bumper at aircraft end
    m.box("paint_yellow", (0, 0.0, 0.1), (1.1, 0.22, 0.1))                    # hinge cross-member
    m.cyl("steel", (-0.6, 0.0, 0.0), (0.6, 0.0, 0.0), 0.05, seg=8)
    return m


def v_toilet():
    m = Model("toilet_truck")
    G, W = "paint_green", "paint_white"
    chassis_rails(m, -2.7, 2.9, 0.95, 0.55)
    rbody(m, "paint_grey", -1.1, 1.1, 0.8, 1.2, -2.6, 2.9, e=5, ch=0.05)
    cab(m, G, -1, 1.15, -2.85, 1.7, 0.95, 2.65, 1.65, 2.4, e=5)
    m.box(G, (0, 2.68, -2.0), (2.2, 0.06, 1.6))
    # service module box with lift-up service door and a waste tank
    rbody(m, W, -1.1, 1.1, 1.2, 3.1, -0.65, 2.9, e=8, ch=0.07)
    m.box("dark_plastic", (0, 3.12, 1.1), (1.9, 0.03, 2.1))
    for sx in (-1, 1):
        m.box("paint_green", (sx * 1.105, 2.2, 1.1), (0.005, 0.5, 2.4))
        m.box("dark_plastic", (sx * 1.105, 1.55, 1.1), (0.01, 0.04, 2.0))
        m.box("steel", (sx * 1.12, 2.0, 0.0), (0.02, 0.8, 0.04))
    m.box("steel", (0, 2.6, 2.92), (1.0, 1.4, 0.04))
    m.box("dark_plastic", (0, 2.6, 2.94), (0.9, 1.3, 0.02))
    m.box("steel", (0.0, 1.95, 2.96), (0.5, 0.03, 0.04))
    # rear service stairs/steps + hose, connectors
    for k in range(3):
        m.box("alu", (0, 1.0 + k * 0.0, 3.05 + k * 0.0), (0.0, 0.0, 0.0)) if False else None
    m.cyl("engine_dark", (-0.7, 1.25, 2.95), (-0.7, 1.25, 3.3), 0.06, seg=8)
    m.cyl("steel", (-0.7, 1.25, 3.3), (-0.7, 1.25, 3.38), 0.08, seg=8)
    m.cyl("engine_dark", (0.6, 1.25, 2.95), (0.6, 1.25, 3.3), 0.05, seg=8)
    m.cyl("steel", (0.6, 1.25, 3.3), (0.6, 1.25, 3.36), 0.065, seg=8)
    zs = (-1.9, 1.7)
    wheels(m, (-1.0, 1.0), zs, 0.5, 0.42)
    for sx in (-1, 1):
        for z in zs:
            fender(m, G, sx * 1.0, 0.5, z, 0.5, 0.5, sx, clear=1.1)
    beacon(m, (0, 2.7, -2.0), 0.09)
    bumper(m, -2.87, 2.35, 0.6, 0.28, 0.16, paint="paint_white")
    tail_lights(m, 3.0, 1.1, 1.0)
    m.box("paint_white", (0, 2.2, -0.62), (2.2, 0.6, 0.02))
    return m


def v_deice():
    m = Model("deice_truck")
    O, W = "paint_orange", "paint_white"
    chassis_rails(m, -3.0, 4.0, 1.0, 0.55)
    rbody(m, "paint_grey", -1.25, 1.25, 0.85, 1.2, -3.0, 3.9, e=5, ch=0.05)
    cab(m, O, -1, 1.2, -3.95, 1.8, 1.05, 3.0, 1.85, 2.7, e=5)
    m.box(O, (0, 3.03, -3.05), (2.3, 0.06, 1.7))
    # fluid tank (cylindrical) behind the cab
    loft(m, O, [(-1.55, 1.3, 3.0, 0.6, 2.4), (-1.35, 1.25, 3.1, 1.05, 2.4), (0.0, 1.25, 3.2, 1.1, 2.4), (2.4, 1.25, 3.2, 1.1, 2.4),
               (3.2, 1.25, 3.1, 1.05, 2.4), (3.35, 1.3, 3.0, 0.6, 2.4)], nseg=24)
    for sx in (-1, 1):
        m.box("dark_plastic", (sx * 1.0, 2.25, 0.8), (0.14, 0.4, 3.2)) if False else None
        m.box("paint_white", (sx * 1.11, 2.2, 1.2), (0.01, 0.25, 4.2))
    # turret pedestal + two-section boom (stowed forward over the cab) + operator basket
    rbody(m, "paint_grey", -0.55, 0.55, 3.15, 3.5, 0.5, 1.7, e=4, ch=0.04)
    m.cyl("steel", (0, 3.4, 0.9), (0, 3.85, 0.9), 0.3, seg=14)
    stripe(m, "paint_grey", (0, 3.9, 0.9), (0, 4.0, -2.1), 0.45, 0.5)
    stripe(m, "paint_orange", (0, 4.08, -1.6), (0, 4.1, -4.3), 0.36, 0.4)
    m.cyl("steel", (0, 3.35, 0.4), (0, 4.0, -1.0), 0.07, seg=8)                     # lift ram
    rbody(m, W, -0.82, 0.82, 3.85, 4.85, -5.1, -3.9, e=5, ch=0.06)                    # basket (cab)
    m.box("glass", (0, 4.4, -5.1), (1.4, 0.55, 0.02))
    for sx in (-1, 1):
        m.box("glass", (sx * 0.83, 4.4, -4.5), (0.012, 0.5, 0.9))
    m.box(O, (0, 4.88, -4.5), (1.7, 0.05, 1.3))
    m.cyl("steel", (0, 4.7, -5.15), (0, 4.9, -5.55), 0.045, seg=8)                      # nozzle
    m.cyl("light_amber", (0, 4.98, -4.5), (0, 5.1, -4.5), 0.07, seg=8)
    # rear: pump cabinet, hoses
    m.box("steel", (0, 1.7, 3.95), (1.8, 0.9, 0.1))
    m.cyl("engine_dark", (0.5, 1.4, 4.0), (0.5, 1.4, 4.35), 0.06, seg=8)
    m.cyl("engine_dark", (-0.5, 1.4, 4.0), (-0.5, 1.4, 4.35), 0.06, seg=8)
    ladder(m, (1.0, 1.15, 3.97), (1.0, 3.1, 3.97), 0.4, 6)
    zs = (-3.0, 1.0, 2.8)
    wheels(m, (-1.15, 1.15), zs, 0.55, 0.46)
    for sx in (-1, 1):
        for z in zs:
            fender(m, "dark_plastic", sx * 1.15, 0.55, z, 0.55, 0.58, sx, clear=1.08, mud=False)
    beacon(m, (0, 3.05, -3.1), 0.1)
    bumper(m, -3.97, 2.5, 0.65, 0.3, 0.18, paint="paint_white")
    tail_lights(m, 4.0, 1.25, 1.1)
    return m


def v_fire():
    """ARFF crash tender (3-axle, 8.7 m): cab, foam tank body with roller-shutter lockers, roof turret, bumper turret."""
    m = Model("fire_truck")
    R, W = "paint_red", "paint_white"
    chassis_rails(m, -3.5, 4.5, 1.05, 0.6)
    rbody(m, "paint_grey", -1.25, 1.25, 0.8, 1.25, -3.5, 4.5, e=5, ch=0.05)
    cab(m, R, -1, 1.25, -4.4, 2.1, 1.15, 3.2, 2.0, 2.95, e=5)
    m.box(R, (0, 3.23, -3.35), (2.4, 0.07, 2.0))
    lightbar(m, (0, 3.32, -3.55), 1.8, ("light_red", "light_white"))
    m.rbox("paint_black", (0, 3.42, -3.5), (0.01, 0.01, 0.01), 0.0) if False else None
    # body
    rbody(m, R, -1.28, 1.28, 1.25, 3.0, -2.2, 4.5, e=8, ch=0.07)
    m.box(W, (0, 1.32, 1.15), (2.6, 0.12, 6.7))
    m.box(W, (0, 2.8, 1.15), (2.6, 0.05, 6.7)) if False else None
    for sx in (-1, 1):
        for z in (-1.0, 0.5, 2.0, 3.5):
            m.box("alu", (sx * 1.285, 2.1, z), (0.015, 0.95, 1.2))
            for k in range(8):
                m.box("steel", (sx * 1.295, 1.7 + k * 0.1, z), (0.004, 0.012, 1.15))
            m.box("dark_plastic", (sx * 1.29, 1.62, z), (0.01, 0.03, 1.25))
        m.box("light_red", (sx * 1.3, 2.9, -2.1), (0.02, 0.1, 0.1))
        m.box("alu", (sx * 1.29, 1.55, -2.0), (0.02, 0.4, 0.4))  # pump panel
    # roof turret, ladder rack, hose bed
    m.cyl("steel", (0, 3.0, 0.8), (0, 3.45, 0.8), 0.2, seg=12)
    m.cyl("paint_red", (0, 3.45, 0.8), (0, 3.62, 0.8), 0.17, seg=12)
    m.cyl("steel", (0, 3.62, 0.8), (0, 3.78, -0.9), 0.09, seg=8)
    m.cyl("steel", (0, 3.78, -0.9), (0, 3.82, -1.25), 0.12, seg=8)
    m.box("alu", (0, 3.02, 2.6), (1.4, 0.04, 2.4))
    for sx in (-1, 1):
        m.cyl("alu", (sx * 0.65, 3.15, 1.4), (sx * 0.65, 3.15, 3.8), 0.03, seg=6)
    for z in np.linspace(1.4, 3.8, 6):
        m.cyl("alu", (-0.65, 3.15, z), (0.65, 3.15, z), 0.015, seg=5)
    # bumper turret + front bar
    bumper(m, -4.42, 2.55, 0.75, 0.4, 0.3, paint="paint_white")
    m.box("steel", (0, 1.15, -4.55), (0.3, 0.15, 0.2)); m.cyl("steel", (0, 1.15, -4.6), (0, 1.15, -4.95), 0.07, seg=8)
    zs = (-3.4, 1.5, 3.2)
    wheels(m, (-1.2, 1.2), zs, 0.62, 0.5, dual=(3.2,))
    for sx in (-1, 1):
        for z in zs:
            fender(m, "paint_red", sx * 1.2, 0.62, z, 0.62, 0.6, sx, clear=1.08)
    tail_lights(m, 4.52, 1.25, 1.2)
    m.box("light_red", (0, 3.34, 4.4), (1.2, 0.08, 0.05))
    return m


def v_ambulance():
    m = Model("ambulance")
    W = "paint_white"
    rbody(m, W, -1.05, 1.05, 0.48, 2.3, 0.0, 3.2, e=8, ch=0.1)                    # box body
    cab(m, W, -1, 1.02, -2.6, 2.45, 0.45, 1.95, 1.15, 1.85, e=5)
    # hood section sloping into box: raise cab roof into box via a transition block
    rbody(m, W, -1.0, 1.0, 1.9, 2.3, -0.4, 0.2, e=5, ch=0.06)
    for sx in (-1, 1):
        m.box("paint_red", (sx * 1.062, 1.2, 1.6), (0.004, 0.22, 3.0))
        m.box("paint_red", (sx * 1.062, 1.55, 1.6), (0.004, 0.06, 3.0))
        m.box("paint_red", (sx * 1.063, 1.7, 1.2), (0.004, 0.5, 0.15))   # cross
        m.box("paint_red", (sx * 1.063, 1.7, 1.2), (0.004, 0.15, 0.5))
        m.box("glass", (sx * 1.052, 1.95, 2.0), (0.012, 0.5, 0.7))
        m.box("dark_plastic", (sx * 1.054, 1.0, 1.0), (0.01, 1.3, 0.025))
        m.box("steel", (sx * 1.06, 1.4, 0.6), (0.02, 0.03, 0.14))
    lightbar(m, (0, 2.36, -0.15), 1.3, ("light_red", "light_white", "light_red"), d=0.3, h=0.12)
    for sx in (-1, 1):
        m.box("light_red", (sx * 0.85, 2.0, 3.205), (0.18, 0.5, 0.02))
    m.box("dark_plastic", (0, 1.5, 3.205), (1.9, 1.3, 0.02))
    m.box("dark_plastic", (0, 1.5, 3.21), (0.02, 1.3, 0.02))
    m.box("glass", (-0.45, 1.9, 3.21), (0.7, 0.55, 0.02)); m.box("glass", (0.45, 1.9, 3.21), (0.7, 0.55, 0.02))
    for k in range(3):
        m.box("paint_red", (0, 0.9 + k * 0.22, 3.215), (1.7, 0.08, 0.01))
    m.box("steel", (0, 0.45, 3.28), (1.8, 0.1, 0.1))
    zs = (-1.6, 1.9)
    wheels(m, (-0.98, 0.98), zs, 0.42, 0.3)
    for sx in (-1, 1):
        for z in zs:
            fender(m, W, sx * 0.98, 0.42, z, 0.42, 0.34, sx, clear=1.12, mud=False)
    tail_lights(m, 3.22, 1.05, 0.7)
    beacon(m, (0, 2.3, 2.6), 0.07, 0.1) if False else None
    return m


def v_shuttle():
    """Transit-style minibus 2.0 x 6.2 x 2.4 (kept name: shuttle_van)."""
    m = Model("shuttle_van")
    B, S = "paint_blue", "paint_white"
    loft(m, B, [(-3.1, 0.5, 1.2, 0.75, 4), (-2.95, 0.38, 1.4, 0.95, 4), (-2.4, 0.33, 1.5, 1.0, 4), (-1.6, 0.30, 2.3, 1.02, 4.5),
                (-0.6, 0.30, 2.42, 1.03, 5), (2.9, 0.32, 2.42, 1.03, 5), (3.1, 0.40, 2.3, 0.97, 4.5)], nseg=24)
    m.box("glass", (0, 1.82, -2.06), (1.75, 0.62, 0.35)) if False else None
    stripe(m, "glass", (-0.85, 1.4, -2.72), (0.85, 1.4, -2.72), 0.0, 0.0) if False else None
    # windscreen on the raked nose
    P = np.array([[(-0.85 + 1.7 * j / 6, 1.45 + 0.8 * i / 3, -2.45 + 0.45 * i / 3 - 0.02) for j in range(7)] for i in range(4)])
    m.grid("glass", P, closed=False, ref=np.array([[0, 1.8, -1.0]] * 4), flip=True)
    for sx in (-1, 1):
        x = sx * 1.035
        for z in (-1.6, -0.55, 0.5, 1.55, 2.5):
            m.box("glass", (x, 1.85, z), (0.012, 0.65, 0.88))
        m.box("glass", (x, 1.85, -2.35), (0.012, 0.65, 0.5)) if False else None
        m.box("dark_plastic", (x, 1.5, 0.45), (0.01, 0.04, 6.0))
        m.box("dark_plastic", (x, 2.24, 0.4), (0.01, 0.04, 5.8))
        m.box("paint_white", (sx * 1.04, 0.95, 0.5), (0.005, 0.12, 5.6))
        for z in (-2.1, 1.1):
            m.box("dark_plastic", (x, 1.3, z), (0.01, 1.0, 0.025))
        m.box("steel", (sx * 1.045, 1.1, 0.1), (0.02, 0.03, 0.15))
        m.cyl("steel", (sx * 0.98, 1.5, -2.32), (sx * 1.17, 1.62, -2.35), 0.014, seg=6)
        m.rbox("paint_black", (sx * 1.2, 1.64, -2.35), (0.07, 0.3, 0.16), 0.025)
        m.rbox("light_head", (sx * 0.62, 0.78, -3.07), (0.3, 0.11, 0.05), 0.02)
        m.box("light_amber", (sx * 0.85, 0.7, -3.04), (0.1, 0.07, 0.04))
        m.rbox("light_tail", (sx * 0.82, 1.25, 3.1), (0.1, 0.5, 0.04), 0.02)
    m.box("dark_plastic", (0, 0.72, -3.08), (1.3, 0.22, 0.04))
    m.box("dark_plastic", (0, 0.5, -3.06), (1.8, 0.24, 0.1))
    m.box("plate", (0, 0.5, -3.12), (0.5, 0.11, 0.012))
    m.box("plate", (0, 0.62, 3.12), (0.5, 0.11, 0.012))
    m.box("glass", (0, 1.9, 3.1), (1.3, 0.6, 0.02))
    m.box("paint_black", (0, 2.44, 0.5), (0.7, 0.06, 0.8)) if False else None
    rbody(m, "paint_grey", -0.45, 0.45, 2.4, 2.54, -0.1, 1.6, e=4, ch=0.04)                    # roof AC
    zs = (-1.9, 1.9)
    wheels(m, (-0.95, 0.95), zs, 0.4, 0.28)
    for sx in (-1, 1):
        for z in zs:
            fender(m, "dark_plastic", sx * 0.95, 0.4, z, 0.4, 0.32, sx, clear=1.1, mud=False)
    return m


def v_buggy():
    """Electric crew cart (golf-cart style), 2.4 m, canopy roof, 2 seat rows."""
    m = Model("crew_buggy")
    W = "paint_white"
    rbody(m, W, -0.62, 0.62, 0.28, 0.65, -1.2, 0.9, e=5, ch=0.12)
    rbody(m, W, -0.57, 0.57, 0.62, 0.95, 0.2, 1.3, e=5, ch=0.07)           # rear cargo bed
    m.box("dark_plastic", (0, 0.97, 0.75), (1.1, 0.02, 1.0))
    for z in (-0.1, 0.55):
        m.rbox("seat_fabric", (0, 0.75, z * 0.0 - 0.15), (1.0, 0.12, 0.5), 0.04) if z < 0 else None
    m.rbox("seat_fabric", (0, 0.72, -0.12), (1.0, 0.12, 0.5), 0.05)
    m.rbox("seat_fabric", (0, 1.12, 0.12), (1.0, 0.55, 0.1), 0.04)
    m.box("dark_plastic", (0, 0.5, -0.9), (0.9, 0.3, 0.3))
    m.rbox(W, (0, 0.78, -0.82), (1.1, 0.35, 0.5), 0.1)                       # dash / cowl
    m.cyl("dark_plastic", (0.0, 0.95, -0.8), (0.0, 1.15, -0.62), 0.02, seg=6)
    m.revolve("dark_plastic", [(0.0, 0.12), (0.02, 0.12)], "z", (0, 1.18, -0.6), seg=10) if False else None
    for sx in (-1, 1):                                                       # roof posts, windshield frame
        m.cyl("steel", (sx * 0.58, 0.85, -0.75), (sx * 0.55, 1.95, -0.65), 0.022, seg=6)
        m.cyl("steel", (sx * 0.58, 0.95, 0.88), (sx * 0.58, 1.95, 0.88), 0.022, seg=6)
    m.box(W, (0, 1.98, 0.1), (1.35, 0.05, 1.7))
    m.box("glass", (0, 1.45, -0.72), (1.1, 0.9, 0.012))
    m.box("dark_plastic", (0, 1.9, -0.72), (1.2, 0.04, 0.03)) if False else None
    beacon(m, (0, 2.02, 0.5), 0.06, 0.1)
    m.rbox("paint_black", (0, 0.42, -1.25), (1.1, 0.22, 0.12), 0.04)
    for sx in (-1, 1):
        m.rbox("light_head", (sx * 0.38, 0.65, -1.22), (0.2, 0.1, 0.05), 0.02)
        m.box("light_tail", (sx * 0.5, 0.75, 1.31), (0.12, 0.1, 0.02))
    wheels(m, (-0.58, 0.58), (-0.75, 0.85), 0.3, 0.2)
    for sx in (-1, 1):
        for z in (-0.75, 0.85):
            fender(m, W, sx * 0.58, 0.3, z, 0.3, 0.24, sx, clear=1.18, mud=False)
    m.box("steel", (0, 0.34, 1.3), (0.8, 0.05, 0.08))
    return m


_CATERING_BOX = None


def v_catering():
    """Catering hi-lift truck (stowed): box on scissor, rear bridge, ~8.0 x 2.5 x 3.4."""
    m = Model("catering_truck")
    global _CATERING_BOX
    bx = _CATERING_BOX = Model("catering_box")
    W, Y = "paint_white", "paint_yellow"
    chassis_rails(m, -3.3, 4.0, 0.9, 0.55)
    rbody(m, "paint_grey", -1.2, 1.2, 0.75, 1.1, -3.3, 4.0, e=5, ch=0.05)
    cab(m, W, -1, 1.15, -3.85, 1.75, 0.9, 2.55, 1.6, 2.35, e=5)
    m.box(W, (0, 2.58, -3.0), (2.2, 0.06, 1.6))
    beacon(m, (0, 2.62, -3.0), 0.09)
    # scissor lift under the box
    for sx in (-1, 1):
        for (a, b) in (((-1.2, 1.1), (1.8, 1.9)), ((1.8, 1.1), (-1.2, 1.9))):
            m.cyl("steel", (sx * 0.95, a[1], a[0]), (sx * 0.95, b[1], b[0]), 0.06, seg=6)
    # the box (insulated, white with ribs) and its roof
    rbody(bx, W, -1.25, 1.25, 1.95, 3.5, -1.6, 3.9, e=9, ch=0.08)
    bx.box("paint_grey", (0, 3.52, 1.15), (2.2, 0.03, 5.3))
    for sx in (-1, 1):
        bx.box(Y, (sx * 1.255, 2.35, 1.15), (0.005, 0.22, 5.4))
        bx.box("dark_plastic", (sx * 1.255, 2.9, 1.15), (0.01, 0.02, 5.4))
        for z in np.linspace(-1.0, 3.3, 6):
            bx.box("alu", (sx * 1.26, 2.7, z), (0.01, 1.1, 0.025))
        bx.box("steel", (sx * 1.27, 2.55, 3.0), (0.02, 0.9, 0.04))
    # front-end (cab-facing) side of the box: sloped fairing + service door with window
    bx.box("alu", (0, 2.65, 4.0), (2.2, 1.45, 0.06))
    bx.box("glass", (0, 3.0, 4.035), (0.7, 0.55, 0.01))
    bx.box("dark_plastic", (0, 2.65, 4.035), (1.6, 1.25, 0.01)) if False else None
    for sx in (-1, 1):
        bx.cyl("steel", (sx * 1.15, 1.25, 4.0), (sx * 1.15, 1.9, 4.5), 0.04, seg=6)
    # rear bridge + hand rails
    bx.box("alu", (0, 2.2, 4.4), (2.0, 0.05, 0.9))
    bx.box("rubber_seal", (0, 2.35, 4.88), (2.0, 0.24, 0.1))
    hrail(bx, (-1.0, 2.2, 3.95), (-1.0, 2.2, 4.85), 0.9, 3, "paint_yellow") if False else None
    for sx in (-1, 1):
        hrail(bx, (sx * 1.0, 2.2, 3.95), (sx * 1.0, 2.2, 4.85), 0.9, 3, "paint_yellow", 0.022)
    zs = (-2.7, 1.8, 3.2)
    wheels(m, (-1.1, 1.1), zs, 0.5, 0.42)
    for sx in (-1, 1):
        for z in zs:
            fender(m, "paint_grey", sx * 1.1, 0.5, z, 0.5, 0.5, sx, clear=1.1)
        m.cyl("steel", (sx * 1.15, 0.85, 3.8), (sx * 1.15, 0.12, 3.8), 0.05, seg=6)
        m.box("steel", (sx * 1.15, 0.1, 3.8), (0.3, 0.04, 0.3))
    bumper(m, -3.87, 2.4, 0.6, 0.28, 0.16, paint="paint_yellow")
    tail_lights(m, 4.0, 1.2, 1.0)
    return m


def v_gpu():
    """Ground power unit on a tow-able chassis, 2.3 x 1.2 x 1.5, tow bar toward -Z, cable drum on the rear."""
    m = Model("gpu_cart")
    Y = "paint_yellow"
    rbody(m, "paint_grey", -0.55, 0.55, 0.32, 0.5, -0.9, 1.0, e=5, ch=0.03)
    rbody(m, Y, -0.6, 0.6, 0.45, 1.35, -0.85, 0.95, e=7, ch=0.07)
    m.box("dark_plastic", (0, 1.365, 0.05), (1.0, 0.02, 1.5))
    for k in range(7):
        m.box("steel", (0.0, 1.38, -0.55 + k * 0.2), (0.9, 0.012, 0.05))
    for sx in (-1, 1):
        for z in (-0.35, 0.45):
            m.box("alu", (sx * 0.605, 0.92, z), (0.01, 0.7, 0.7))
            m.box("dark_plastic", (sx * 0.61, 0.92, z), (0.006, 0.6, 0.6))
            m.box("steel", (sx * 0.62, 0.92, z + 0.28), (0.01, 0.03, 0.12))
    m.box("paint_black", (0, 0.9, -0.86), (1.1, 0.6, 0.02))
    m.box("steel", (0, 1.0, -0.88), (0.5, 0.03, 0.02))
    m.rbox("alu", (0, 1.45, -0.4), (0.3, 0.1, 0.3), 0.04) if False else None
    m.cyl("steel", (0.3, 1.35, 0.1), (0.3, 1.75, 0.1), 0.045, seg=8)
    m.cyl("engine_dark", (0.3, 1.75, 0.1), (0.3, 1.78, 0.1), 0.06, seg=8)
    # cable drum + coiled cable + connector (400 Hz)
    m.revolve("steel", [(-0.18, 0.4), (-0.15, 0.4), (-0.15, 0.22), (0.15, 0.22), (0.15, 0.4), (0.18, 0.4)], "x", (0, 0.85, 1.35), seg=18)
    m.revolve("engine_dark", [(-0.14, 0.38), (0.14, 0.38)], "x", (0, 0.85, 1.35), seg=14)
    m.box("paint_yellow", (0, 0.85, 1.0), (0.1, 0.1, 0.1))
    for a in range(12):
        pass
    # tow bar + eye, handle, brake
    m.cyl("steel", (0, 0.42, -0.7), (0, 0.4, -1.8), 0.04, seg=8)
    m.cyl("steel", (0, 0.4, -1.8), (0, 0.47, -1.8), 0.08, seg=10)
    m.cyl("steel", (-0.3, 0.4, -0.7), (0, 0.4, -1.7), 0.025, seg=6)
    m.cyl("steel", (0.3, 0.4, -0.7), (0, 0.4, -1.7), 0.025, seg=6)
    # connector at cable end hanging off the drum
    m.cyl("engine_dark", (0.2, 0.35, 1.6), (0.2, 0.15, 1.9), 0.03, seg=6)
    m.box("steel", (0.2, 0.12, 1.95), (0.1, 0.12, 0.15))
    wheels(m, (-0.55, 0.55), (0.1,), 0.3, 0.2)
    for sx in (-1, 1):
        fender(m, Y, sx * 0.55, 0.3, 0.1, 0.3, 0.26, sx, clear=1.15, mud=False)
    m.cyl("steel", (-0.5, 0.33, -1.75), (-0.5, 0.0, -1.75), 0.03, seg=5) if False else None
    m.cyl("steel", (0, 0.2, -1.75), (0, 0.0, -1.75), 0.03, seg=5) if False else None
    m.box("light_red", (0.45, 0.72, 1.01), (0.1, 0.06, 0.02)); m.box("light_red", (-0.45, 0.72, 1.01), (0.1, 0.06, 0.02))
    return m


def v_water():
    """Potable water truck: cylindrical tank, compact cab, hose reel & rear service platform. 6.6 x 2.4 x 3.1"""
    m = Model("water_truck")
    B = "paint_white"
    chassis_rails(m, -2.6, 3.5, 0.95, 0.55)
    rbody(m, "paint_grey", -1.15, 1.15, 0.8, 1.15, -2.5, 3.5, e=5, ch=0.05)
    cab(m, "paint_blue", -1, 1.12, -3.4, 1.65, 0.95, 2.55, 1.6, 2.35, e=5)
    m.box("paint_blue", (0, 2.58, -2.6), (2.15, 0.06, 1.5))
    beacon(m, (0, 2.62, -2.6), 0.09)
    loft(m, B, [(-1.3, 1.3, 2.7, 0.5, 2.4), (-1.1, 1.2, 3.0, 1.0, 2.4), (-0.8, 1.15, 3.1, 1.1, 2.4), (2.2, 1.15, 3.1, 1.1, 2.4),
               (2.5, 1.2, 3.0, 1.0, 2.4), (2.7, 1.3, 2.7, 0.5, 2.4)], nseg=24)
    for sx in (-1, 1):
        m.box("paint_blue", (sx * 1.1, 2.0, 0.7), (0.01, 0.3, 3.6))
        m.box("light_white", (sx * 1.11, 2.0, 0.7), (0.005, 0.1, 2.4)) if False else None
    m.cyl("steel", (0, 3.1, 0.7), (0, 3.28, 0.7), 0.3, seg=14)
    m.box("alu", (0, 3.15, 0.7), (0.5, 0.03, 3.0))
    ladder(m, (0.9, 1.2, 3.0), (0.9, 3.0, 2.7), 0.4, 6)
    # rear service platform + lift (stowed)
    m.box("alu", (0, 1.4, 3.3), (2.0, 0.06, 0.8))
    hrail(m, (-1.0, 1.4, 2.9), (-1.0, 1.4, 3.7), 0.8, 3, "paint_yellow", 0.02)
    hrail(m, (1.0, 1.4, 2.9), (1.0, 1.4, 3.7), 0.8, 3, "paint_yellow", 0.02)
    m.revolve("paint_blue", [(0.0, 0.34), (0.05, 0.36), (0.3, 0.36), (0.35, 0.34)], "z", (0.0, 1.0, 2.7), seg=16) if False else None
    m.revolve("steel", [(0.0, 0.3), (0.35, 0.3)], "x", (-0.0, 1.9, 3.0), seg=14) if False else None
    m.cyl("engine_dark", (-0.7, 1.2, 3.5), (-0.7, 1.2, 3.8), 0.06, seg=8)
    m.cyl("steel", (-0.7, 1.2, 3.8), (-0.7, 1.2, 3.86), 0.08, seg=8)
    zs = (-2.4, 1.2, 2.8)
    wheels(m, (-1.05, 1.05), zs, 0.5, 0.42)
    for sx in (-1, 1):
        for z in zs:
            fender(m, "paint_grey", sx * 1.05, 0.5, z, 0.5, 0.52, sx, clear=1.1)
    bumper(m, -3.42, 2.4, 0.6, 0.28, 0.16, paint="paint_white")
    tail_lights(m, 3.55, 1.15, 1.05)
    return m


# ===============================================================================================================
#  person + luggage
# ===============================================================================================================
def v_person():
    """Ramp agent, 1.78 m: hard hat + ear defenders, hi-vis jacket with reflective bands, trousers, safety boots.
    Faces -Z, standing relaxed with slightly bent arms."""
    m = Model("person")
    # legs (thigh, knee, shin, boot)
    for sx in (-1, 1):
        x = sx * 0.09
        m.cyl("trousers", (x * 1.05, 0.93, 0.0), (x * 1.0, 0.52, -0.01), 0.083, seg=9)
        m.cyl("trousers", (x, 0.52, -0.01), (x * 0.98, 0.10, 0.0), 0.062, seg=9)
        m.revolve("trousers", [(0, 0.001), (0, 0.085)], "y", (x, 0.5, -0.01), seg=8) if False else None
        m.rbox("boots", (x, 0.055, -0.055), (0.115, 0.11, 0.30), 0.04)
        m.box("boots", (x, 0.01, -0.06), (0.12, 0.02, 0.31)) if False else None
        m.box("reflective", (x, 0.22, 0.0), (0.0, 0.0, 0.0)) if False else None
    # hips + torso (elliptical sections)
    m.revolve("trousers", [(0.84, 0.11), (0.93, 0.165), (1.0, 0.165)], "y", (0, 0, 0), seg=14, scale=(1.0, 0.62))
    m.revolve("hivis", [(0.93, 0.17), (1.02, 0.172), (1.2, 0.16), (1.36, 0.185), (1.46, 0.19), (1.50, 0.12)], "y", (0, 0, 0), seg=18, scale=(1.0, 0.64))
    for (y0, y1, r) in ((1.07, 1.12, 0.1735), (1.25, 1.30, 0.172)):                      # reflective bands
        m.revolve("reflective", [(y0, r), (y1, r)], "y", (0, 0, 0), seg=18, scale=(1.0, 0.64))
    for sx in (-1, 1):                                                                     # braces over the shoulders
        stripe(m, "reflective", (sx * 0.075, 1.0, -0.115), (sx * 0.09, 1.44, -0.095), 0.04, 0.012)
        stripe(m, "reflective", (sx * 0.075, 1.0, 0.115), (sx * 0.09, 1.44, 0.095), 0.04, 0.012)
    m.box("hivis_orange", (0, 1.25, -0.125), (0.01, 0.6, 0.01)) if False else None
    # neck + head + hat
    m.cyl("skin", (0, 1.48, 0), (0, 1.58, -0.005), 0.05, seg=8)
    m.revolve("skin", [(1.56, 0.001), (1.58, 0.07), (1.66, 0.092), (1.74, 0.088), (1.79, 0.05), (1.81, 0.001)], "y", (0, 0, -0.005), seg=14, scale=(0.9, 1.05))
    m.box("skin", (0, 1.65, -0.095), (0.03, 0.045, 0.035))                                  # nose
    for sx in (-1, 1):
        m.box("boots", (sx * 0.035, 1.69, -0.088), (0.022, 0.012, 0.01))                    # eyes
        m.rbox("hivis", (sx * 0.095, 1.69, 0.0), (0.06, 0.1, 0.075), 0.03)                  # ear defenders
    m.cyl("hivis", (-0.095, 1.78, 0.0), (0.095, 1.78, 0.0), 0.01, seg=5)
    m.revolve("helmet", [(1.72, 0.099), (1.74, 0.107), (1.80, 0.105), (1.84, 0.075), (1.86, 0.001)], "y", (0, 0, -0.005), seg=16, scale=(1.0, 1.1))
    m.box("helmet", (0, 1.735, -0.125), (0.19, 0.012, 0.09))                                # peak
    m.box("reflective", (0, 1.82, -0.005), (0.02, 0.012, 0.2))
    # arms: upper arm, bent forearm, glove
    for sx in (-1, 1):
        sh = np.array([sx * 0.215, 1.42, 0.0])
        el = np.array([sx * 0.245, 1.16, 0.015])
        wr = np.array([sx * 0.235, 0.96, -0.13])
        m.cyl("hivis", sh, el, 0.052, seg=8)
        m.cyl("hivis", el, wr, 0.044, seg=8)
        m.box("reflective", (el[0], el[1] + 0.03, el[2]), (0.0, 0.0, 0.0)) if False else None
        m.revolve("reflective", [(0.0, 0.0), (0.0, 0.0)], "y") if False else None
        m.cyl("reflective", el + (0, 0.1, -0.012), el + (0, 0.14, -0.02), 0.0555, seg=8)
        m.revolve("skin", [(0.0, 0.001), (0.0, 0.04), (0.06, 0.042), (0.11, 0.025), (0.13, 0.001)], "y", wr + (0, -0.12, 0), seg=8) if False else None
        m.box("boots", wr + (0, -0.05, -0.03), (0.055, 0.1, 0.085))                         # gloves
    return m


def v_suitcase():
    """Hard-shell roller case 0.78 x 0.5 x 0.32 (long axis along Z)."""
    m = Model("suitcase")
    rbody(m, "suitcase_a", -0.26, 0.26, 0.07, 0.56, -0.39, 0.39, e=6, ch=0.05, nseg=14)
    for k in (-0.2, 0.0, 0.2):                                                 # ribs
        m.box("suitcase_a", (0, 0.315, k), (0.51, 0.495, 0.015)) if False else None
        m.box("mesh_dark", (0.0, 0.315, k), (0.532, 0.5, 0.012))
    m.box("steel", (0, 0.565, 0.0), (0.2, 0.025, 0.06))                       # carry handle
    m.box("dark_plastic", (0, 0.575, 0.0), (0.22, 0.02, 0.1)) if False else None
    for sx in (-1, 1):
        m.cyl("steel", (sx * 0.1, 0.5, 0.37), (sx * 0.1, 0.95, 0.4), 0.012, seg=5) if False else None
        m.box("dark_plastic", (sx * 0.2, 0.05, -0.3), (0.05, 0.1, 0.06))      # wheels
        m.box("dark_plastic", (sx * 0.2, 0.05, 0.3), (0.05, 0.1, 0.06))
    m.box("paint_orange", (0, 0.4, 0.0), (0.0, 0.0, 0.0)) if False else None
    m.box("plate", (0.264, 0.4, -0.1), (0.004, 0.1, 0.07))                    # baggage tag
    m.box("steel", (0, 0.31, -0.395), (0.2, 0.02, 0.01))
    return m


# ===============================================================================================================
#  ROAD TRAFFIC: van, box truck, city bus, coach
# ===============================================================================================================
class Body:
    """Keeps loft stations so glazing patches can hug the coachwork surface."""
    def __init__(self, st):
        self.st = sorted(st, key=lambda s: s[0])

    def at(self, z):
        a = np.array([s[:5] for s in self.st], float)
        return [float(np.interp(z, a[:, 0], a[:, i])) for i in range(1, 5)]  # y0,y1,w,e

    def top(self, x, z):
        y0, y1, w, e = self.at(z)
        k = min(abs(x) / max(w, 1e-6), 0.999)
        return (y0 + y1) / 2 + (y1 - y0) / 2 * (1 - k ** e) ** (1 / e)

    def side(self, y, z):
        y0, y1, w, e = self.at(z)
        k = min(abs(y - (y0 + y1) / 2) / max((y1 - y0) / 2, 1e-6), 0.999)
        return w * (1 - k ** e) ** (1 / e)


def top_patch(m, mat, body, z0, z1, xm, off=0.012, nx=6, nz=6):
    zs = np.linspace(z0, z1, nz)
    xs = np.linspace(-xm, xm, nx)
    P = np.array([[(x, body.top(x, z) + off, z) for x in xs] for z in zs])
    m.grid(mat, P, closed=False, ref=np.array([[0, 0.0, z] for z in zs]) + 0.0)


def side_patch(m, mat, body, z0, z1, y0, y1, sgn, off=0.008, nz=4, ny=3):
    zs = np.linspace(z0, z1, nz)
    ys = np.linspace(y0, y1, ny)
    P = np.array([[(sgn * (body.side(y, z) + off), y, z) for y in ys] for z in zs])
    m.grid(mat, P, closed=False, ref=np.array([[0, (y0 + y1) / 2, z] for z in zs]))


def _wells(m, xs_w, zs, r, side_w):
    for sx in (-1, 1):
        for z in zs:
            m.revolve("engine_dark", [(sx * (side_w - 0.01), 0.001), (sx * (side_w - 0.01), r * 1.2)], "x", (0, r, z), seg=20) if False else None
            wheel_well(m, sx * side_w, r, z, r, sx, depth=0.002)


def v_van():
    m = Model("van_delivery")
    P = "car_paint"
    st = [(-2.95, 0.55, 1.0, 0.72, 4), (-2.85, 0.42, 1.15, 0.90, 4), (-2.5, 0.36, 1.32, 0.99, 4), (-2.1, 0.33, 1.42, 1.0, 4.5),
          (-1.45, 0.32, 2.30, 1.0, 5), (-1.0, 0.32, 2.58, 1.0, 5.5), (2.78, 0.32, 2.58, 1.0, 5.5), (2.95, 0.40, 2.45, 0.94, 5)]
    # wheel-arch relief: raise the sill locally
    zf, zr = -2.0, 1.95
    r = 0.37
    ext = []
    for zc in (zf, zr):
        for z in np.linspace(zc - r * 1.3, zc + r * 1.3, 9):
            d = abs(z - zc) / (r * 1.3)
            lo = 0.33 + (r + r * 1.15 - 0.33) * math.sqrt(max(0, 1 - d * d))
            y0, y1, w, e = Body(st).at(z)
            ext.append((float(z), max(lo, y0), y1, w, e))
    st2 = sorted([s for s in st if all(abs(s[0] - zc) > r * 1.35 for zc in (zf, zr))] + ext, key=lambda s: s[0])
    body = Body(st2)
    loft(m, P, st2, nseg=22)
    top_patch(m, "glass", body, -2.1, -1.5, 0.86, 0.04, 7, 5)               # windscreen
    for sx in (-1, 1):
        side_patch(m, "glass", body, -1.55, -0.55, 1.62, 2.2, sx, 0.01, 4, 3)    # cab door glass
        m.box("dark_plastic", (sx * (body.side(1.9, -0.5) + 0.01), 1.4, -0.52), (0.012, 1.2, 0.035)) if False else None
        # sliding door seam + rear door seam + handle
        for z in (-0.4, 1.0, 2.5):
            m.box("dark_plastic", (sx * (body.side(1.3, z) + 0.008), 1.3, z), (0.008, 1.5, 0.015))
        m.box("steel", (sx * 1.01, 1.55, 0.7), (0.02, 0.04, 0.2))
        m.box("dark_plastic", (sx * (body.side(1.0, -2.8) + 0.008), 0.0 + 0.62, -2.75), (0.01, 0.01, 0.01)) if False else None
        # mirror
        m.cyl("steel", (sx * 0.98, 1.7, -1.55), (sx * 1.18, 1.8, -1.6), 0.015, seg=6)
        m.rbox("paint_black", (sx * 1.2, 1.78, -1.6), (0.08, 0.32, 0.2), 0.03)
        m.rbox("light_head", (sx * 0.62, 0.82, -2.92), (0.34, 0.12, 0.06), 0.03)
        m.box("light_amber", (sx * 0.86, 0.7, -2.9), (0.11, 0.07, 0.04))
        m.rbox("light_tail", (sx * 0.9, 1.0, 2.94), (0.1, 0.55, 0.05), 0.02)
        m.box("steel", (sx * 0.82, 0.42, 2.99), (0.1, 0.02, 0.01)) if False else None
        m.rbox("dark_plastic", (sx * 0.8, 0.42, 3.0), (0.4, 0.16, 0.12), 0.04)
    m.box("dark_plastic", (0, 0.72, -2.92), (1.3, 0.3, 0.06))
    m.box("chrome", (0, 0.85, -2.945), (0.5, 0.06, 0.02))
    m.box("dark_plastic", (0, 0.5, -2.88), (1.75, 0.2, 0.13))
    m.box("plate", (0, 0.52, -2.96), (0.5, 0.11, 0.012))
    m.box("plate", (0, 0.65, 2.98), (0.5, 0.11, 0.012))
    # rear doors with glazed upper part + roof rails/rack + stripe
    m.box("dark_plastic", (0, 1.4, 2.96), (0.012, 1.7, 0.012)) if False else None
    m.box("dark_plastic", (0, 1.55, 2.955), (0.015, 1.75, 0.02))
    m.box("dark_plastic", (-0.5, 1.9, 2.95), (0.9, 0.5, 0.01)) if False else None
    for sx in (-1, 1):
        m.rbox("glass", (sx * 0.47, 2.05, 2.93), (0.78, 0.5, 0.03), 0.03)
    m.box("paint_navy", (0, 1.05, -2.0), (0.0, 0.0, 0.0)) if False else None
    for sx in (-1, 1):
        m.box("paint_navy", (sx * 1.005, 0.95, 0.9), (0.004, 0.16, 3.6))
        m.box("paint_navy", (sx * 1.005, 1.2, 0.9), (0.004, 0.05, 3.6))
    m.box("paint_grey", (0, 2.62, 0.9), (0.9, 0.05, 1.2)) if False else None
    rbody(m, "paint_grey", -0.4, 0.4, 2.57, 2.7, -0.3, 1.5, e=4, ch=0.04)
    for sx in (-1, 1):
        m.cyl("steel", (sx * 0.62, 2.62, -0.9), (sx * 0.62, 2.62, 2.7), 0.022, seg=6)
    wheels(m, (-0.88, 0.88), (zf, zr), r, 0.24)
    for sx in (-1, 1):
        for z in (zf, zr):
            arch_liner(m, sx * 0.6, sx * 0.985, r, z, r * 1.15, sx)
            arch_lip(m, sx * 0.995, r, z, r * 0.95, sx, w=0.05)
    return m


def v_box_truck():
    m = Model("truck_box")
    cab_p = "car_paint"
    chassis_rails(m, -3.3, 3.8, 0.9, 0.5)
    rbody(m, "paint_grey", -1.1, 1.1, 0.78, 1.0, -3.2, 3.8, e=5, ch=0.04)
    cab(m, cab_p, -1, 1.12, -3.55, 1.7, 0.78, 2.5, 1.55, 2.3, e=5)
    m.box(cab_p, (0, 2.53, -2.7), (2.2, 0.06, 1.55))
    # air deflector
    stripe(m, cab_p, (0, 2.52, -2.0), (0, 3.1, -1.8), 2.1, 0.05)
    # cargo box
    rbody(m, "paint_white", -1.22, 1.22, 1.0, 3.55, -1.5, 3.9, e=12, ch=0.06)
    for sx in (-1, 1):
        for z in np.linspace(-1.2, 3.6, 8):
            m.box("steel", (sx * 1.225, 2.3, z), (0.012, 2.4, 0.03))
        m.box("paint_navy", (sx * 1.225, 2.0, 1.2), (0.006, 0.4, 3.8))
        m.box("light_amber", (sx * 1.23, 1.15, 0.4), (0.02, 0.06, 0.12))
    for z in np.linspace(-1.2, 3.7, 6):
        m.box("steel", (0, 3.56, z), (2.4, 0.015, 0.04))
    m.box("steel", (0, 2.3, -1.47), (2.2, 2.3, 0.04)) if False else None
    # rear roller shutter door + underride bar + lights
    m.box("steel", (0, 2.2, 3.93), (2.3, 2.2, 0.03))
    for k in range(10):
        m.box("alu", (0, 1.2 + k * 0.23, 3.95), (2.25, 0.016, 0.012))
    m.box("steel", (0, 0.85, 3.9), (2.2, 0.12, 0.1))
    for sx in (-1, 1):
        m.rbox("light_tail", (sx * 1.0, 1.25, 3.94), (0.25, 0.18, 0.04), 0.02)
        m.box("light_amber", (sx * 1.0, 1.5, 3.94), (0.2, 0.06, 0.03))
        m.box("light_white", (sx * 0.62, 0.85, 3.96), (0.08, 0.05, 0.02))
    m.box("plate", (0, 0.95, 3.97), (0.5, 0.11, 0.012))
    for k in range(10):
        m.box("paint_red" if k % 2 == 0 else "reflective", (-1.0 + k * 0.22 + 0.11, 0.85, 3.97), (0.22, 0.1, 0.01))
    zs = (-2.5, 2.7)
    wheels(m, (-1.12, 1.12), zs, 0.5, 0.4, dual=(2.7,))
    for sx in (-1, 1):
        for z in zs:
            fender(m, "paint_grey", sx * 1.12, 0.5, z, 0.5, 0.5, sx, clear=1.1)
    beacon(m, (0, 2.58, -3.0), 0.0001, 0.0001) if False else None
    bumper(m, -3.57, 2.35, 0.6, 0.26, 0.14)
    return m


def _bus_windows(m, sx, x, zlist, y0, y1, wz, frame="dark_plastic"):
    for z in zlist:
        m.box("glass", (sx * x, (y0 + y1) / 2, z), (0.014, y1 - y0, wz))
    m.box(frame, (sx * x, y1 + 0.03, (zlist[0] + zlist[-1]) / 2), (0.016, 0.05, abs(zlist[-1] - zlist[0]) + wz + 0.05))
    m.box(frame, (sx * x, y0 - 0.03, (zlist[0] + zlist[-1]) / 2), (0.016, 0.05, abs(zlist[-1] - zlist[0]) + wz + 0.05))
    for z in zlist:
        m.box(frame, (sx * x, (y0 + y1) / 2, z + wz / 2 + 0.02), (0.016, y1 - y0 + 0.05, 0.035))


def v_bus_city():
    """Low-floor 12 m city bus, doors on the +X (kerb) side."""
    m = Model("bus_city")
    P, S = "car_paint", "paint_white"
    L2 = 6.0
    rbody(m, P, -1.275, 1.275, 0.38, 3.12, -L2, L2, e=9, ch=0.2, nseg=18)
    m.box(S, (0, 0.78, 0), (2.56, 0.12, 11.5)) if False else None
    rbody(m, S, -1.285, 1.285, 0.55, 0.95, -5.95, 5.95, e=8, ch=0.08)
    rbody(m, "dark_plastic", -1.27, 1.27, 0.34, 0.5, -5.97, 5.97, e=8, ch=0.05)
    # glazed band, windscreen, rear window
    m.box("glass", (0, 2.2, -L2 - 0.004), (2.28, 1.35, 0.03))
    m.box("dark_plastic", (0, 2.2, -L2 - 0.012), (0.035, 1.35, 0.03))
    m.box("dark_plastic", (0, 2.88, -L2 - 0.012), (2.4, 0.06, 0.03))
    m.box("dark_plastic", (0, 1.52, -L2 - 0.012), (2.4, 0.08, 0.03))
    m.box("glass", (0, 2.35, L2 + 0.004), (1.4, 0.7, 0.03))
    for sx in (-1, 1):
        x = sx * 1.282
        if sx > 0:
            _bus_windows(m, sx, x, [-2.5, -1.35, 2.4, 3.55, 4.7], 1.45, 2.85, 1.05)
            for (z0, z1) in ((-4.6, -3.5), (-0.4, 0.8)):  # double doors
                zc = (z0 + z1) / 2
                m.box("glass", (x, 1.6, zc), (0.016, 2.5, 1.1))
                m.box("dark_plastic", (x, 1.6, zc), (0.02, 2.55, 0.03))
                m.box("dark_plastic", (x, 2.88, zc), (0.016, 0.05, 1.22))
                m.box("steel", (x + 0.015, 0.55, zc), (0.04, 0.03, 1.1))
        else:
            _bus_windows(m, sx, x, [-4.6, -3.45, -2.3, -1.15, 0.0, 1.15, 2.4, 3.55, 4.7], 1.45, 2.85, 1.05)
        # mirrors on stalks
        m.cyl("steel", (sx * 1.25, 2.95, -5.9), (sx * 1.62, 2.85, -6.12), 0.018, seg=6)
        m.rbox("paint_black", (sx * 1.65, 2.8, -6.12), (0.08, 0.5, 0.2), 0.03)
        m.rbox("light_head", (sx * 1.0, 0.8, -L2 - 0.01), (0.4, 0.14, 0.05), 0.03)
        m.rbox("light_tail", (sx * 0.9, 1.15, L2 + 0.01), (0.14, 0.9, 0.04), 0.03)
        m.box("light_amber", (sx * 1.1, 0.8, -L2 - 0.012), (0.12, 0.07, 0.03))
    m.box("paint_black", (0, 3.0, -L2 - 0.015), (1.5, 0.16, 0.02))
    m.box("light_amber", (0, 3.0, -L2 - 0.026), (1.3, 0.08, 0.01))
    # roof pod, vents
    rbody(m, "paint_grey", -0.9, 0.9, 3.12, 3.38, 1.5, 5.4, e=4, ch=0.08)
    for z in (-2.5, 0.0):
        m.cyl("dark_plastic", (0, 3.12, z), (0, 3.18, z), 0.28, seg=12)
    m.box("paint_car_e", (0, 2.2, 0), (0.0, 0.0, 0.0)) if False else None
    for sx in (-1, 1):
        m.box(S, (sx * 1.28, 1.3, 0.0), (0.004, 0.1, 11.4))
    zs = (-4.0, 3.9)
    wheels(m, (-1.12, 1.12), zs, 0.52, 0.4)
    for sx in (-1, 1):
        for z in zs:
            wheel_well(m, sx * 1.272, 0.52, z, 0.52, sx, depth=0.0)
            arch_lip(m, sx * 1.285, 0.52, z, 0.52, sx, w=0.06, mat="dark_plastic")
    m.box("plate", (0, 0.62, -L2 - 0.02), (0.52, 0.11, 0.012))
    m.box("plate", (0, 0.7, L2 + 0.02), (0.52, 0.11, 0.012))
    return m


def v_coach():
    """Airport shuttle coach, 12.2 m, high-deck: tinted panoramic glass, luggage bay doors, roof AC pod."""
    m = Model("airport_shuttle_coach")
    P, S = "car_paint", "paint_navy"
    rbody(m, P, -1.275, 1.275, 0.52, 3.45, -6.1, 6.1, e=10, ch=0.25, nseg=18)
    rbody(m, S, -1.282, 1.282, 0.52, 1.05, -5.9, 5.9, e=8, ch=0.1)           # lower dark-blue skirt
    rbody(m, "dark_plastic", -1.27, 1.27, 0.47, 0.6, -5.95, 5.95, e=8, ch=0.05)
    # panoramic glass (side band) + big raked windscreen
    for sx in (-1, 1):
        x = sx * 1.285
        m.box("glass", (x, 2.55, 0.0), (0.014, 1.12, 10.6)) if False else None
        zl = [-4.9 + k * 1.2 for k in range(9)]
        for z in zl:
            m.box("glass", (x, 2.5, z), (0.014, 1.15, 1.12))
            m.box("dark_plastic", (x, 2.5, z + 0.6), (0.016, 1.22, 0.05))
        m.box("dark_plastic", (x, 3.1, 0.0), (0.016, 0.06, 10.8))
        m.box("dark_plastic", (x, 1.9, 0.0), (0.016, 0.06, 10.8))
        # luggage bay doors (with hinge/handle) between the axles; passenger door on +x
        for z in (-1.7, 0.1, 1.9):
            m.box("alu", (x, 1.32, z), (0.008, 0.78, 1.7)) if False else None
            m.box("dark_plastic", (x, 1.35, z - 0.86), (0.01, 0.8, 0.015))
            m.box("steel", (x, 1.35, z + 0.6), (0.02, 0.03, 0.15))
        m.cyl("steel", (sx * 1.25, 3.2, -6.0), (sx * 1.6, 3.15, -6.25), 0.018, seg=6)
        m.rbox("paint_black", (sx * 1.64, 3.1, -6.25), (0.08, 0.55, 0.22), 0.03)
        m.rbox("light_head", (sx * 0.95, 0.95, -6.12), (0.45, 0.14, 0.05), 0.03)
        m.rbox("light_head", (sx * 0.95, 1.12, -6.12), (0.45, 0.06, 0.05), 0.02)
        m.rbox("light_tail", (sx * 0.95, 1.2, 6.12), (0.3, 0.2, 0.04), 0.03)
        m.box("light_amber", (sx * 1.1, 0.8, -6.12), (0.12, 0.07, 0.03))
    m.box("glass", (0, 2.55, -6.114), (2.3, 1.45, 0.03))
    m.box("dark_plastic", (0, 2.55, -6.125), (0.04, 1.45, 0.03))
    m.box("dark_plastic", (0, 3.31, -6.125), (2.4, 0.07, 0.03))
    m.box("dark_plastic", (0, 1.8, -6.125), (2.4, 0.07, 0.03))
    m.box("light_amber", (0, 3.32, -6.14), (1.2, 0.1, 0.01))
    m.box("glass", (0, 2.7, 6.114), (1.7, 0.75, 0.03))
    # passenger entry door (+x), front axle area
    m.box("glass", (1.288, 1.95, -4.9), (0.012, 2.1, 1.0)) if False else None
    m.box("dark_plastic", (1.29, 1.65, -5.2), (0.012, 2.4, 0.04))
    m.box("dark_plastic", (1.29, 1.65, -4.0), (0.012, 2.4, 0.04))
    m.box("steel", (1.3, 0.62, -4.6), (0.05, 0.03, 1.2))
    # roof: AC pods + hatches
    rbody(m, "paint_grey", -0.9, 0.9, 3.45, 3.68, 2.4, 5.6, e=4, ch=0.08)
    for z in (-3.0, 0.0):
        rbody(m, "paint_grey", -0.5, 0.5, 3.45, 3.52, z - 0.5, z + 0.5, e=4, ch=0.02)
    m.rbox("paint_black", (0, 3.52, -5.6), (1.1, 0.06, 0.3), 0.02) if False else None
    zs = (-4.2, 2.8, 4.25)
    wheels(m, (-1.12, 1.12), zs, 0.52, 0.4)
    for sx in (-1, 1):
        for z in zs:
            wheel_well(m, sx * 1.272, 0.52, z, 0.52, sx, depth=0.0)
            arch_lip(m, sx * 1.285, 0.52, z, 0.52, sx, w=0.06, mat="dark_plastic")
    m.box("plate", (0, 0.72, -6.14), (0.52, 0.11, 0.012))
    m.box("plate", (0, 0.72, 6.14), (0.52, 0.11, 0.012))
    # exhaust + rear engine grille
    m.box("mesh_dark", (0, 1.0, 6.13), (1.6, 0.4, 0.012))
    return m


def build_all():
    out = []
    out.append(build_car("car_sedan", "sedan", "car_paint"))
    out.append(build_car("car_suv", "suv", "car_paint"))
    out.append(build_car("car_hatch", "hatch", "car_paint"))
    out.append(build_car("car_taxi", "sedan", "car_paint", taxi=True))
    out += [v_van(), v_box_truck(), v_bus_city(), v_coach()]
    out += [v_tug(), v_stair(), v_pax_bus(), v_bag_tractor(), v_bag_cart(), v_fuel(), v_loader(), v_loader_belt(), v_toilet(), v_deice(),
            v_fire(), v_ambulance(), v_shuttle(), v_buggy(), v_person(), v_suitcase(), v_catering(), _CATERING_BOX, v_gpu(), v_water()]
    return out
