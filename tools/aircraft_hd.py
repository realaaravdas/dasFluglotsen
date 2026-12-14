#!/usr/bin/env python3
"""High-fidelity airliner / GA aircraft generator (hero-quality pass on top of make_models.py helpers).

Writes only the aircraft .glb files (A320 B737 B777 B787 A350 A380 B747F MD11F E190 C172) into assets/models/ and merges
their entries into models.json.  Same conventions, material names and animation groups as make_models.py (gear, gdoor, flap,
slat, spoiler, roll, pitch, yaw, spin) so the engine's Pose keeps driving every moving part.
Usage: python3 tools/aircraft_hd.py [A320 B737 ...]
"""
import json, math, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_models as mm
from aircraft_skin import revolve_mask, revolve_segs, merge_sorted, fus_grid, window_hole, emit_cells, hd_wing_piece, hd_loft
from make_models import norm, Fus, interp_stations, wing_piece, loft_wing
import aircraft_nose as an

mm.MATS.update({
    "glass": ((0.035, 0.06, 0.085, 1), 0.04, 0.85, (0, 0, 0)),
    "radome": ((0.80, 0.82, 0.84, 1), 0.30, 0.10, (0, 0, 0)),
    "dirt": ((0.10, 0.095, 0.09, 1), 0.88, 0.0, (0, 0, 0)),
    "soot": ((0.035, 0.032, 0.03, 1), 0.9, 0.0, (0, 0, 0)),
    "brake": ((0.30, 0.22, 0.18, 1), 0.55, 0.8, (0, 0, 0)),
    "chrome_hd": ((0.88, 0.89, 0.91, 1), 0.10, 1.0, (0, 0, 0)),
    "spinner_white": ((0.92, 0.92, 0.90, 1), 0.28, 0.2, (0, 0, 0)),
    "rim": ((0.68, 0.70, 0.74, 1), 0.28, 0.92, (0, 0, 0)),
    "boot": ((0.05, 0.05, 0.055, 1), 0.7, 0.0, (0, 0, 0)),
    "hose": ((0.02, 0.02, 0.022, 1), 0.6, 0.0, (0, 0, 0)),
    "seat_dark": ((0.05, 0.05, 0.06, 1), 0.85, 0.0, (0, 0, 0)),
    "light_cabin": ((0.02, 0.03, 0.045, 1), 0.08, 0.5, (0.05, 0.04, 0.025)),   # passenger windows: the engine lights "light_*" slots at night
    "panel_glow": ((0.02, 0.05, 0.06, 1), 0.2, 0.2, (0, 0, 0)),
})


# clear-coated paint: dielectric (low metal) with a tight highlight rather than a brushed-metal look
mm.MATS.update({
    "livery_body": ((1, 1, 1, 1), 0.17, 0.06, (0, 0, 0)),
    "livery_tail": ((1, 1, 1, 1), 0.19, 0.08, (0, 0, 0)),
    "livery_trim": ((0.9, 0.9, 0.9, 1), 0.26, 0.12, (0, 0, 0)),
    "wing": ((0.82, 0.84, 0.86, 1), 0.30, 0.12, (0, 0, 0)),
    "nacelle": ((0.90, 0.91, 0.92, 1), 0.26, 0.10, (0, 0, 0)),
    "door": ((0.80, 0.81, 0.83, 1), 0.30, 0.10, (0, 0, 0)),
    "belly": ((0.62, 0.64, 0.66, 1), 0.50, 0.15, (0, 0, 0)),
})


class HDFus(Fus):
    """Fuselage with a longer, more conical tail cone and a slightly sharper nose."""

    def scale(self, t):
        ne, te = self.nose / self.L, self.tail / self.L
        if t < ne:
            return an.ogive_scale(t * self.L, self.nose, self.W / 2, getattr(self, "tip_r", 0.17))
        if t > 1 - te:
            y = min(1.0, max(0.0, (t - (1 - te)) / te))
            return max(self.tail_r, (1 - y ** 1.55) ** 0.78)
        return 1.0


def _hdfus_point(self, t, ang, off=0.0):
    """Fus.point with the nose cross-section slightly flattened (real noses are wider than tall ahead of the windscreen)."""
    p = Fus.point(self, t, ang, 0.0)
    ne = self.nose / self.L
    if t < ne:
        x = t / ne
        f = getattr(self, "flat", 0.20) * 6.75 * x * (1 - x) ** 2
        cy = self.cy(t)
        p[1] = cy + (p[1] - cy) * (1 - f)
    kn = getattr(self, "knee", None)
    if kn:
        sf, D, kk = kn
        z = t * self.L
        if z < sf + 1.4 * kk:
            u = min(max((z - (sf - 0.3)) / (1.7 * kk), 0.0), 1.0)
            w = 1 - u * u * (3 - 2 * u)
            v = min(max((z - 0.3) / 1.5, 0.0), 1.0)
            tp = v * v * (3 - 2 * v)
            ca0 = max(math.cos(ang), 0.0)
            p[1] -= D * w * tp * ca0 ** 2
    if off:
        sa, ca = math.sin(ang), math.cos(ang)
        n = norm(np.array([p[0] / max(self.W / 2 * self.scale(t), 1e-6) ** 2, (p[1] - self.cy(t)) / max(self.H / 2 * self.scale(t), 1e-6) ** 2, 0.0]))
        p = p + n * off
    return p


HDFus.point = _hdfus_point


class HDModel(mm.Model):
    """Model that splits oversized primitives (u16 indices) and has a detailed aircraft wheel."""
    CAP = 60000

    _need = 0

    def add_tris(self, mat, P, N, UV, I):
        self._need = len(P)
        super().add_tris(mat, P, N, UV, I)

    def _p(self, mat):
        base = mat.split("|")[0]
        assert base in mm.MATS, mat
        k = mat
        n = 1
        while k in self.prims and sum(len(x) for x in self.prims[k]["P"]) + self._need > self.CAP:
            n += 1
            k = "%s|%d" % (mat if "|" not in mat else mat.split("|")[0], n)
        return self.prims.setdefault(k, dict(P=[], N=[], UV=[], I=[]))

    def wheel(self, tyre_mat, hub_mat, c, radius, width, axis="x"):
        r, w = radius, width
        # tyre: sidewall with raised ring, 4 circumferential tread ribs separated by grooves
        prof = [(-w * 0.50, r * 0.64), (-w * 0.50, r * 0.70), (-w * 0.47, r * 0.88), (-w * 0.43, r * 0.965), (-w * 0.36, r * 0.995),
                (-w * 0.30, r * 1.0), (-w * 0.27, r * 0.982), (-w * 0.20, r * 0.982), (-w * 0.17, r * 1.0),
                (-w * 0.03, r * 1.0), (-w * 0.0, r * 0.982), (w * 0.03, r * 1.0),
                (w * 0.17, r * 1.0), (w * 0.20, r * 0.982), (w * 0.27, r * 0.982), (w * 0.30, r * 1.0), (w * 0.36, r * 0.995),
                (w * 0.43, r * 0.965), (w * 0.47, r * 0.88), (w * 0.50, r * 0.70), (w * 0.50, r * 0.64)]
        self.revolve(tyre_mat, prof, axis, c, seg=24)
        # rim: flanges + well, stepped hub with bolt circle
        rim = [(-w * 0.50, r * 0.64), (-w * 0.52, r * 0.62), (-w * 0.52, r * 0.50), (-w * 0.44, r * 0.46), (-w * 0.30, r * 0.50),
               (-w * 0.30, r * 0.30), (-w * 0.56, r * 0.28), (-w * 0.56, r * 0.12), (-w * 0.60, r * 0.10), (-w * 0.60, 0.001)]
        self.revolve(hub_mat, rim, axis, c, seg=28)
        rim2 = [(w * 0.50, r * 0.64), (w * 0.52, r * 0.62), (w * 0.52, r * 0.50), (w * 0.44, r * 0.46), (w * 0.30, r * 0.50),
                (w * 0.30, r * 0.30), (w * 0.52, r * 0.26), (w * 0.52, 0.001)]
        self.revolve(hub_mat, rim2, axis, c, seg=28)
        # bolt heads + vent holes around the outer hub face
        ax = {"x": 0, "y": 1, "z": 2}[axis]
        for k in range(6):
            a = 2 * math.pi * k / 6
            ca, sa = math.cos(a) * r * 0.40, math.sin(a) * r * 0.40
            for sg in (-1, 1):
                p = np.array(c, float)
                off = sg * w * 0.545
                if ax == 0:
                    p = p + np.array([off, ca, sa])
                elif ax == 2:
                    p = p + np.array([ca, sa, off])
                else:
                    p = p + np.array([ca, off, sa])
                d = np.zeros(3)
                d[ax] = sg * r * 0.03
                self.cyl("engine_dark", p - d, p + d, r * 0.035, seg=5)


# ----------------------------------------------------------------------------------------------------
#                                        shared helpers
# ----------------------------------------------------------------------------------------------------
def catmull(pts, sub=4):
    """Catmull-Rom subdivision of a polyline [(a, r), ...] (endpoints kept)."""
    p = np.asarray(pts, float)
    q = np.concatenate([p[:1], p, p[-1:]], 0)
    out = []
    for i in range(1, len(q) - 2):
        p0, p1, p2, p3 = q[i - 1], q[i], q[i + 1], q[i + 2]
        for k in range(sub):
            t = k / sub
            out.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (-p0 + 3 * p1 - 3 * p2 + p3) * t ** 3))
    out.append(p[-1])
    return np.array(out)


def frame(s):
    up = norm(np.array(s.get("up", (0, 1, 0)), float))
    zhat = np.array([0, 0, 1.0])
    tw = math.radians(s.get("twist", 0.0))
    ax = np.cross(up, zhat)
    return mm._rot(zhat, tw, ax), mm._rot(up, tw, ax)


def af_y(t, x, mc=0.015, p=0.4):
    x = float(np.clip(x, 0.0, 1.0))
    yt = 5 * t * (0.2969 * math.sqrt(x) - 0.1260 * x - 0.3516 * x ** 2 + 0.2843 * x ** 3 - 0.1036 * x ** 4)
    yc = mc / p ** 2 * (2 * p * x - x * x) if x < p else mc / (1 - p) ** 2 * ((1 - 2 * p) + 2 * p * x - x * x)
    return yc, yt


def wsurf(s, cf, side, off=0.0, mirror=False):
    """Point on a wing-like section: chord fraction cf, side +1 upper / -1 lower, offset along the thickness axis."""
    zz, uu = frame(s)
    yc, yt = af_y(s["t"], cf)
    p = np.array(s["p"], float) + s["c"] * cf * zz + (s["c"] * (yc + side * yt) + side * off) * uu
    return p * np.array([-1, 1, 1]) if mirror else p


def ribbon(m, mat, centers, widths, refs):
    P = np.stack([[c - w / 2, c + w / 2] for c, w in zip(centers, widths)])
    m.grid(mat, P, closed=False, ref=np.array(refs))


def wline_span(m, mat, st, u0, u1, cf, side, mirror, w=0.012, off=0.005, n=None):
    sts = interp_stations(st, u0, u1)
    if n:   # densify
        sts = interp_stations(st, u0, u1) if n <= len(sts) else sts
    C = [wsurf(s, cf, side, off, mirror) for s in sts]
    R = [wsurf(s, cf, side, -side * 0.2 * s["c"], mirror) for s in sts]
    ribbon(m, mat, C, [np.array([0, 0, w])] * len(sts), R)


def wline_chord(m, mat, st, u, cf0, cf1, side, mirror, w=0.012, off=0.005, n=10):
    s = interp_stations(st, u, u)[0]
    cfs = np.linspace(cf0, cf1, n)
    C = [wsurf(s, cf, side, off, mirror) for cf in cfs]
    R = [wsurf(s, cf, side, -side * 0.2 * s["c"], mirror) for cf in cfs]
    ribbon(m, mat, C, [np.array([-1.0 if mirror else 1.0, 0, 0]) * w] * n, R)


def wpatch(m, mat, st, u0, u1, cf0, cf1, side, mirror, off=0.005, nu=None, nc=5):
    """Surface patch on a wing between spans u0..u1 and chord fractions cf0..cf1 (nu spanwise samples)."""
    base = interp_stations(st, u0, u1)
    sts = [interp_stations(st, u0 + (u1 - u0) * k / max(1, (nu or 4)), u0 + (u1 - u0) * k / max(1, (nu or 4)))[0] for k in range(0, (nu or 4) + 1)]
    cfs = np.linspace(cf0, cf1, nc)
    P = np.array([[wsurf(s, cf, side, off, mirror) for cf in cfs] for s in sts])
    R = np.array([wsurf(s, 0.5 * (cf0 + cf1), side, -side * 0.3 * s["c"], mirror) for s in sts])
    R = np.repeat(R[:, None, :], nc, axis=1).mean(1)
    m.grid(mat, P, closed=False, ref=R)


def fl_t(m, fus, t, a0, a1, side, w=0.012, mat="panel_line", off=0.004, n=8):
    """Circumferential line on the fuselage at station t from angle a0 to a1 (from the crown)."""
    angs = np.linspace(a0, a1, n)
    if side < 0:
        angs = 2 * math.pi - angs
    d = w / 2 / fus.L
    P = np.array([[fus.point(t + dd, a, off) for dd in (-d, d)] for a in angs])
    m.grid(mat, P, closed=False, ref=np.array([(0, fus.cy(t), -fus.L / 2 + t * fus.L)] * n))


def fl_a(m, fus, a, t0, t1, side, w=0.012, mat="panel_line", off=0.004, n=8):
    """Longitudinal line on the fuselage at angle a from station t0 to t1."""
    ts = np.linspace(t0, t1, n)
    aa = a if side > 0 else 2 * math.pi - a
    da = w / 2 / (fus.W / 2)
    P = np.array([[fus.point(t, aa + k * da, off) for k in (-1, 1)] for t in ts])
    m.grid(mat, P, closed=False, ref=np.array([(0, fus.cy(t), -fus.L / 2 + t * fus.L) for t in ts]))


def fus_rect(m, fus, t0, t1, a0, a1, side, w=0.012, mat="panel_line", off=0.004, nn=6):
    fl_t(m, fus, t0, a0, a1, side, w, mat, off, nn)
    fl_t(m, fus, t1, a0, a1, side, w, mat, off, nn)
    fl_a(m, fus, a0, t0, t1, side, w, mat, off, nn)
    fl_a(m, fus, a1, t0, t1, side, w, mat, off, nn)


def fus_patch(m, fus, t0, t1, a0, a1, side, mat, off=0.004, nt=4, na=4):
    P = np.zeros((nt + 1, na + 1, 3))
    for i, t in enumerate(np.linspace(t0, t1, nt + 1)):
        for j, a in enumerate(np.linspace(a0, a1, na + 1)):
            P[i, j] = fus.point(t, a if side > 0 else 2 * math.pi - a, off)
    m.grid(mat, P, closed=False, ref=np.array([(0, fus.cy(t), -fus.L / 2 + t * fus.L) for t in np.linspace(t0, t1, nt + 1)]))


def rrect(hw, hh, r, k=3):
    """Rounded-rectangle outline (CCW) in a 2-D (u, v) plane."""
    r = min(r, hw, hh)
    pts = []
    for (cx, cy, a0) in ((hw - r, hh - r, 0), (-hw + r, hh - r, 90), (-hw + r, -hh + r, 180), (hw - r, -hh + r, 270)):
        for i in range(k + 1):
            a = math.radians(a0 + 90 * i / k)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return np.array(pts)


def planar_frame(fus, t, ang, side, off):
    """Centre, outward normal, in-surface 'up' and fore-aft axes at fuselage station t / angle (from crown)."""
    aa = ang if side > 0 else 2 * math.pi - ang
    c = fus.point(t, aa, off)
    sa, ca = math.sin(ang), math.cos(ang)
    out = np.array([side * sa, ca, 0.0])
    up = norm(np.array([-ca * side, sa, 0.0]))
    return c, out, up, np.array([0, 0, 1.0])


def hd_windows(m, fus, z0, z1, row_y_frac, pitch=0.508, size=(0.23, 0.34), off=0.011, skip=()):
    n = int((z1 - z0) / pitch)
    hw, hh = size[0] / 2, size[1] / 2
    ang = math.acos(max(-1, min(1, row_y_frac)))
    gl = rrect(hw, hh, 0.09)
    fr_o = rrect(hw + 0.035, hh + 0.035, 0.125)
    for side in (1, -1):
        for k in range(n):
            if (k, side) in skip:
                continue
            z = z0 + k * pitch
            t = (z + fus.L / 2) / fus.L
            if fus.scale(t) < 0.93:
                continue
            c, out, up, zh = planar_frame(fus, t, ang, side, off)
            P3 = lambda poly, o=0.0: [c + zh * p[0] + up * p[1] + out * o for p in poly]
            m.poly_flat("glass", P3(gl, 0.002), out)
            # moulded frame: ring between inner and outer outline (slightly proud of the skin)
            outer, inner = P3(fr_o, -0.003), P3(gl, 0.0005)
            for i in range(len(gl)):
                j = (i + 1) % len(gl)
                m.quad("rubber_seal", inner[i], inner[j], outer[j], outer[i], n=out)


def hd_doors(m, fus, fracs, y_frac=0.10, size=(1.0, 1.9), cargo=False):
    ang = math.acos(max(-1, min(1, y_frac)))
    for side in (1, -1):
        for fr in fracs:
            hw, hh = size[0] / 2, size[1] / 2
            R = fus.W / 2 * fus.scale(fr)
            da = hh / R
            dt = hw / fus.L
            fus_rect(m, fus, fr - dt, fr + dt, ang - da, ang + da, side, 0.016, "panel_line", 0.005, 7)
            # door plug panel slightly proud, lighter than skin
            fus_patch(m, fus, fr - dt + 0.0004, fr + dt - 0.0004, ang - da + 0.01, ang + da - 0.01, side, "door", 0.0035, 3, 4)
            c, out, up, zh = planar_frame(fus, fr, ang, side, 0.012)
            if not cargo:
                # door window, handle recess, hinge arm
                poly = rrect(0.10, 0.15, 0.06, 2)
                m.poly_flat("glass", [c + zh * p[0] + up * (p[1] + hh * 0.42) + out * 0.003 for p in poly], out)
                m.box("engine_metal", c + out * 0.01 + zh * 0.34 + up * (-0.05), (0.02 if abs(out[0]) > 0.5 else 0.14, 0.14, 0.02 if abs(out[0]) < 0.5 else 0.14))
                m.box("panel_line", c + out * 0.008 + zh * 0.34 + up * (-0.05), (0.025 if abs(out[0]) > 0.5 else 0.2, 0.2, 0.025 if abs(out[0]) < 0.5 else 0.2))
            else:
                # big freighter side door: hinge line, latch handle row
                for k in range(5):
                    cc, o2, u2, z2 = planar_frame(fus, fr + (k - 2) * dt * 0.38, ang - da * 0.9, side, 0.012)
                    m.box("engine_metal", cc, (0.03, 0.03, 0.12) if abs(o2[0]) > 0.5 else (0.12, 0.03, 0.03))


def hd_cockpit(m, fus, S):
    ne = S["nose"] / fus.L
    L = fus.L
    t0, t1 = ne * 0.50, ne * 0.985
    tw0, tw1 = t0, t0 + (t1 - t0) * 0.50
    band = lambda t, u_, z_: cockpit_band(fus, ne, t)
    # wipers: pivot at the lower edge of the windscreen, arm + blade sweeping up the glass
    for side in (1, -1):
        sg = lambda a_: a_ if side > 0 else 2 * math.pi - a_
        tp = tw0 + (tw1 - tw0) * 0.9
        pv = fus.point(tp, sg(band(tp, (tp - t0) / (t1 - t0), 0)[1] - 0.12), 0.034)
        tt = tw0 + (tw1 - tw0) * 0.18
        tip = fus.point(tt, sg(band(tt, (tt - t0) / (t1 - t0), 0)[0] + 0.12), 0.034)
        tm = (tp + tt) / 2
        mid = fus.point(tm, sg(0.5 * (band(tm, (tm - t0) / (t1 - t0), 0)[0] + band(tm, (tm - t0) / (t1 - t0), 0)[1])), 0.034)
        m.cyl("engine_dark", pv, mid, 0.007, seg=6)
        m.cyl("engine_dark", mid, tip, 0.014, seg=6)
        m.cyl("engine_metal", pv, pv + (pv - mid) * 0.04, 0.02, seg=8)
    # cockpit interior behind the glass: seats, glareshield, panel, overhead
    ah = fus.axis_h
    zc = -L / 2 + S["nose"] * 0.72
    for sx in (-0.52, 0.52):
        m.box("seat_dark", (sx, ah - 0.32, zc + 0.55), (0.46, 0.62, 0.14))
        m.box("seat_dark", (sx, ah - 0.62, zc + 0.30), (0.46, 0.14, 0.52))
        m.box("seat_dark", (sx, ah - 0.12, zc + 0.62), (0.28, 0.2, 0.1))
    m.box("seat_dark", (0, ah - 0.35, zc - 0.28), (1.45, 0.34, 0.5))
    m.box("panel_glow", (0, ah - 0.15, zc - 0.5), (1.3, 0.3, 0.05))
    m.box("seat_dark", (0, ah + 0.38, zc + 0.15), (1.3, 0.16, 0.7))
    m.box("seat_dark", (0, ah - 0.2, zc + 1.25), (fus.W * 0.8, 1.6, 0.1))
    # probes: 3 pitot / 3 static plates / AoA vane / TAT per side
    for side in (1, -1):
        sg = lambda a: a if side > 0 else 2 * math.pi - a
        for k, deg in enumerate((70, 78, 86)):
            pp = fus.point(0.052 + 0.002 * k, sg(math.radians(deg)), 0.008)
            if k < 2:
                m.cyl("chrome_hd", pp, pp + np.array([0, 0, -0.30]), 0.011, seg=8)
                m.cyl("chrome_hd", pp, pp + np.array([side * 0.0, -0.01, 0.0]) + np.array([side * 0.035, 0, 0]), 0.008, seg=6)
            else:
                m.cyl("chrome_hd", pp, pp + np.array([0, 0, -0.30]), 0.011, seg=8)
        pa = fus.point(0.085, sg(math.radians(88)), 0.01)
        m.box("engine_dark", pa, (0.012, 0.09, 0.12))
        m.box("engine_metal", pa + np.array([side * 0.02, 0, -0.03]), (0.02, 0.05, 0.12))
        for deg in (96, 100):
            pp = fus.point(0.07, sg(math.radians(deg)), 0.006)
            m.box("panel_line", pp, (0.014, 0.07, 0.07))
    m.cyl("engine_metal", fus.point(0.07, math.radians(14), 0.01), fus.point(0.07, math.radians(14), 0.01) + np.array([0, 0.07, -0.02]), 0.016, seg=6)


# ---------------------------------------------------------------------------------------------------- engines
def hd_fan(m, c, R, nb=22):
    """Fan blades (call inside a spin group): twisted wide-chord blades + white spinner with a painted spiral."""
    r0, r1 = 0.20 * R, 0.84 * R
    stations = np.linspace(r0, r1, 6)
    zc = np.array([0, 0, 1.0])
    c = np.array(c, float)
    loop = [(-0.5, 0.0), (-0.25, 0.065), (0.1, 0.07), (0.5, 0.0), (0.1, -0.03), (-0.25, -0.05)]
    for k in range(nb):
        a = 2 * math.pi * k / nb
        u = np.array([math.cos(a), math.sin(a), 0.0])
        t = np.array([-math.sin(a), math.cos(a), 0.0])
        rings = []
        for r in stations:
            f = (r - r0) / (r1 - r0)
            ch = (0.20 + 0.09 * f) * R
            stag = math.radians(64 - 34 * f)
            d = t * math.sin(stag) + zc * math.cos(stag) * 0.6
            n_ = -t * math.cos(stag) * 0.6 + zc * math.sin(stag)
            ring = [c + u * r + d * (lx * ch) + n_ * (ly * ch * 0.5) - zc * 0.03 * R for (lx, ly) in loop]
            ring.append(ring[0])
            rings.append(ring)
        m.grid("engine_metal", np.array(rings), closed=True, ref=np.array([np.mean(r_[:-1], 0) for r_ in rings]))
    prof = catmull([(-0.30 * R, 0.0), (-0.27 * R, 0.06 * R), (-0.20 * R, 0.12 * R), (-0.10 * R, 0.17 * R), (0.0, 0.20 * R), (0.03 * R, 0.20 * R)], 5)
    n = len(prof)

    def spin_cls(i, j, ang):
        sfrac = (i + 0.5) / (n - 1)
        a0 = (2 * math.pi * sfrac ** 0.85) % (2 * math.pi)
        d = abs((ang - a0 + math.pi) % (2 * math.pi) - math.pi)
        return "engine_dark" if d < 0.32 and sfrac > 0.08 else "spinner_white"
    revolve_mask(m, [(a_, r_) for a_, r_ in prof], c, 48, spin_cls)


def hd_engine(m, c, length, diam, mat="nacelle", chevrons=False, flat=False):
    """Turbofan along +z, c = intake-lip centre.  One continuous cowl surface (liner / lip / seams / soot are profile
    segments, not overlays), fan face with outlet guide vanes, core cowl + plug, optional chevrons."""
    R = diam / 2
    Lg = length
    c = np.array(c, float)
    z = lambda f: f * Lg
    key = [(0.115, 0.775), (0.07, 0.80), (0.03, 0.835), (0.008, 0.865), (0.0, 0.905), (0.006, 0.955), (0.022, 0.985), (0.06, 1.0),
           (0.20, 1.0), (0.34, 0.985), (0.55, 0.945), (0.75, 0.88), (0.90, 0.78), (0.985, 0.70), (1.0, 0.665), (0.985, 0.64)]
    pf = catmull([(a * Lg, r * R) for a, r in key], 4)
    i_front = int(np.argmin(pf[:, 0]))
    inner, outer = pf[: i_front + 1], pf[i_front:]
    seams = [0.12, 0.30, 0.34, 0.58, 0.64, 0.835]
    cut = sorted([(f - 0.0028) * Lg for f in seams] + [(f + 0.0028) * Lg for f in seams] + [0.0165 * Lg, 0.93 * Lg, 0.975 * Lg])
    op = [tuple(x) for x in outer]
    dense = [op[0]]
    for (a0, r0), (a1, r1) in zip(op[:-1], op[1:]):
        if abs(a1 - a0) > 1e-9:
            for cp in cut:
                if min(a0, a1) < cp < max(a0, a1):
                    dense.append((cp, r0 + (r1 - r0) * (cp - a0) / (a1 - a0)))
        dense.append((a1, r1))
    pts = [tuple(x) for x in inner] + dense[1:]
    mats = ["engine_dark"] * (len(inner) - 1)
    for (a0, r0), (a1, r1) in zip(dense[:-1], dense[1:]):
        am = 0.5 * (a0 + a1) / Lg
        if am < 0.0165 or am > 0.975:
            mt = "engine_metal"
        elif any(abs(am - f) < 0.0029 for f in seams):
            mt = "panel_line"
        elif 0.93 <= am <= 0.975:
            mt = "soot"
        else:
            mt = mat
        mats.append(mt)
    revolve_segs(m, pts, mats, c, seg=56)
    # fan face: dark disc + outlet guide vanes (vanes stand clear of the disc, they never share its plane)
    m.revolve("engine_dark", [(z(0.115), 0.0), (z(0.115), 0.775 * R)], "z", c, seg=40)
    for k in range(40):
        a = 2 * math.pi * k / 40
        u = np.array([math.cos(a), math.sin(a), 0.0])
        t = np.array([-math.sin(a), math.cos(a), 0.0]) * 0.012 * R
        for sg in (1, -1):
            p0 = c + u * 0.22 * R + np.array([0, 0, z(0.105)])
            p1 = c + u * 0.76 * R + np.array([0, 0, z(0.112)])
            m.add_tris("engine_metal", [p0 + t, p1 + t, p1 - t, p0 - t], [(0, 0, -1)] * 4 if sg > 0 else [(0, 0, 1)] * 4, [(0, 0)] * 4, [0, 1, 2, 0, 2, 3])
    # core cowl + plug in one surface (soot on the nozzle tail), dark inner bypass wall
    core = [(z(0.80), 0.50 * R), (z(0.93), 0.49 * R), (z(0.995), 0.462 * R), (z(1.10), 0.31 * R), (z(1.18), 0.12 * R), (z(1.215), 0.0)]
    revolve_segs(m, core, ["engine_metal", "engine_metal", "soot", "soot", "soot"], c, seg=36)
    m.revolve("engine_dark", [(z(0.80), 0.66 * R), (z(0.99), 0.625 * R), (z(1.0), 0.50 * R)], "z", c, seg=36)
    if chevrons:
        n = 18
        r0 = 0.668 * R
        for k in range(n):
            a0, a1 = 2 * math.pi * k / n, 2 * math.pi * (k + 1) / n
            am = (a0 + a1) / 2
            p0 = (c[0] + r0 * math.sin(a0), c[1] + r0 * math.cos(a0), c[2] + Lg * 1.0)
            p1 = (c[0] + r0 * math.sin(a1), c[1] + r0 * math.cos(a1), c[2] + Lg * 1.0)
            p2 = (c[0] + (r0 * 0.93) * math.sin(am), c[1] + (r0 * 0.93) * math.cos(am), c[2] + Lg * 1.0 + 0.34 * R * 0.5)
            nrm = (math.sin(am), math.cos(am), 0.15)
            m.poly_flat("nacelle", [p0, p1, p2], nrm)
            m.poly_flat("nacelle", [p0, p2, p1], (-nrm[0], -nrm[1], -nrm[2]))
    if flat:   # 737 style flattened lower cowl: a scoop that intersects the cowl rather than lying on it
        m.box(mat, (c[0], c[1] - R * 0.92, c[2] + Lg * 0.28), (R * 0.9, 0.12, Lg * 0.5))


# ---------------------------------------------------------------------------------------------------- wing / tail detail
def streak(m, mat, st, u, cf0, cf1, side, mir, w0, w1, off=0.006, n=8):
    s = interp_stations(st, u, u)[0]
    cfs = np.linspace(cf0, cf1, n)
    C = [wsurf(s, cf, side, off, mir) for cf in cfs]
    R = [wsurf(s, cf, side, -side * 0.2 * s["c"], mir) for cf in cfs]
    W = [np.array([1.0, 0, 0]) * (w0 + (w1 - w0) * k / (n - 1)) for k in range(n)]
    ribbon(m, mat, C, W, R)


def wrect(m, st, u0, u1, cf0, cf1, side, mir, w=0.010, off=0.004, mat="panel_line"):
    wline_span(m, mat, st, u0, u1, cf0, side, mir, w, off)
    wline_span(m, mat, st, u0, u1, cf1, side, mir, w, off)
    wline_chord(m, mat, st, u0, cf0, cf1, side, mir, w, off, 5)
    wline_chord(m, mat, st, u1, cf0, cf1, side, mir, w, off, 5)


def hd_wing_details(m, S, st, mir, eng_us):
    """3-D wing furniture (all of it intersects the skin; nothing is coplanar): static dischargers, vents, vortex generators."""
    for u in (0.30, 0.55, 0.72, 0.88, 0.995):
        s_ = interp_stations(st, u, u)[0]
        p0 = wsurf(s_, 1.0, 1, 0.0, mir)
        m.cyl("engine_metal", p0 - np.array([0, 0, 0.03]), p0 + np.array([0, 0, 0.32]), 0.004, seg=5)
    s_ = interp_stations(st, 0.93, 0.93)[0]
    m.cyl("engine_metal", wsurf(s_, 0.45, -1, 0, mir), wsurf(s_, 0.45, -1, 0, mir) + np.array([0, -0.12, 0]), 0.012, seg=6)
    for k in range(6):
        ss = interp_stations(st, 0.55 + 0.065 * k, 0.55 + 0.065 * k)[0]
        p = wsurf(ss, 0.55, 1, 0.0, mir)
        m.box("wing", p + np.array([0, 0.015, 0]), (0.01, 0.05, 0.12))


def hd_tail_details(m, S, fs, hs, fus):
    for mir in (False, True):
        for u in (0.40, 0.98):
            s_ = interp_stations(hs, u, u)[0]
            p0 = wsurf(s_, 1.0, 1, 0.0, mir)
            m.cyl("engine_metal", p0 - np.array([0, 0, 0.03]), p0 + np.array([0, 0, 0.28]), 0.004, seg=5)
    s_ = fs[-1]
    m.box("radome", (0, s_["p"][1] - 0.04, s_["p"][2] + s_["c"] * 0.35), (0.15, 0.10, s_["c"] * 0.7))


def hd_fuselage_details(m, fus, S):
    L = fus.L
    ne, te = S["nose"] / L, 1 - S["tail"] / L
    win_a = math.acos(S.get("win_y", 0.30))
    wz = S["wing_x"]
    # belly: outflow valve, drain masts, ram-air, GPU / ground-service hatches, antenna blades
    ah = fus.axis_h
    for t, a_ in ((0.20, 180.0), (0.62, 180.0), (0.88, 180.0)):
        c = fus.point(t, math.radians(a_), 0.0)
        m.box("engine_metal", c + np.array([0, -0.06, 0]), (0.05, 0.14, 0.45))
    # shark-fin SATCOM / VHF blades on the crown (prism side profiles)
    top = lambda t: fus.point(t, 0.0)
    p = top(0.36)
    zb = p[2]
    yb = p[1] - 0.02
    m.prism("engine_metal", [(zb - 0.30, yb), (zb + 0.30, yb), (zb + 0.20, yb + 0.14), (zb - 0.18, yb + 0.30)], -0.012, 0.012, crease=70)
    p = top(0.55)
    zb, yb = p[2], p[1] - 0.02
    m.prism("engine_metal", [(zb - 0.25, yb), (zb + 0.25, yb), (zb + 0.12, yb + 0.20), (zb - 0.12, yb + 0.22)], -0.01, 0.01, crease=70)
    m.revolve("panel_line", [(0, 0.001), (0, 0.19), (0.07, 0.17), (0.12, 0.10), (0.14, 0.001)], "y", (0.0, top(0.43)[1] - 0.04, top(0.43)[2]), seg=18)
    # satcom radome blister (bigger on widebodies)
    if S["L"] > 55:
        pc = top(0.26)
        m.revolve("radome", [(0, 0.40), (0.05, 0.36), (0.12, 0.25), (0.17, 0.10), (0.19, 0.001)], "y", (0.0, pc[1] - 0.1, pc[2]), seg=24, scale=(1.0, 1.5))


# ---------------------------------------------------------------------------------------------------- landing gear
def hd_leg(m, gx, gz, top, tr, axles, wx, ru_, steer=False, main=True):
    """Detailed oleo leg: trunnion, outer cylinder, chrome piston, torque-link scissors, drag/side braces, retract actuator,
    hydraulic lines, axle/bogie, brake units + wheels."""
    sgx = (1 if gx >= 0 else -1) if abs(gx) > 0.01 else 1
    mid = top - (top - tr) * 0.46
    ru = ru_
    P = lambda y, z=0.0, x=0.0: np.array([gx + x, y, gz + z], float)
    # trunnion + outer cylinder (dark grey-green gear paint) + chrome piston
    m.cyl("steel", P(top, 0, -0.17 * (1.5 if main else 0.8)), P(top, 0, 0.17 * (1.5 if main else 0.8)), ru * 0.62, seg=10)
    m.cyl("gear_metal", P(top + 0.02), P(mid), ru * 1.12, seg=16)
    m.revolve("steel", [(top - 0.10, ru * 1.30), (top - 0.30, ru * 1.30)], "y", (gx, 0, gz), seg=16) if False else None
    m.cyl("steel", P(top - 0.18), P(top - 0.28), ru * 1.32, seg=16)
    m.cyl("steel", P(mid + 0.05), P(mid - 0.04), ru * 1.38, seg=16)       # gland nut
    m.cyl("chrome_hd", P(mid - 0.04), P(tr + 0.16), ru * 0.80, seg=14)
    # torque-link scissors: upper link from collar, lower link from piston clevis, apex pin
    ax_ = 1.0 if main else 1.0
    c_up, c_lo = P(mid + 0.02), P(tr + 0.34)
    apex = P((mid + tr) / 2 + 0.10, -0.30 if main else 0.28)
    m.cyl("steel", c_up + np.array([0, 0, 0.0]), apex, ru * 0.36, seg=8)
    m.cyl("steel", apex, c_lo, ru * 0.36, seg=8)
    m.cyl("steel", apex - np.array([0.07, 0, 0]), apex + np.array([0.07, 0, 0]), ru * 0.22, seg=8)
    m.cyl("steel", c_up - np.array([0.06, 0, 0]), c_up + np.array([0.06, 0, 0]), ru * 0.24, seg=8)
    m.cyl("steel", c_lo - np.array([0.06, 0, 0]), c_lo + np.array([0.06, 0, 0]), ru * 0.24, seg=8)
    if main:
        # drag strut (two-piece) and side brace (two-piece) + lock link
        knee = P(top - (top - mid) * 0.55, -0.55)
        m.cyl("steel", P(top - 0.05, -1.05), knee, ru * 0.46, seg=10)
        m.cyl("steel", knee, P(mid + 0.12, 0.0), ru * 0.46, seg=10)
        m.cyl("steel", knee - np.array([0.1, 0, 0]), knee + np.array([0.1, 0, 0]), ru * 0.26, seg=8)
        kn2 = P(top - (top - mid) * 0.35, 0.0, -sgx * 0.45)
        m.cyl("steel", P(top + 0.14, 0, -sgx * 1.05), kn2, ru * 0.44, seg=10)
        m.cyl("steel", kn2, P(mid + 0.20), ru * 0.44, seg=10)
        # retraction actuator: barrel + chrome rod
        a0 = P(top + 0.1, 0.55, sgx * 0.45)
        a1 = P(top - (top - mid) * 0.50, 0.12, 0.05 * sgx)
        mid_a = a0 + (a1 - a0) * 0.55
        m.cyl("gear_metal", a0, mid_a, ru * 0.52, seg=10)
        m.cyl("chrome_hd", mid_a, a1, ru * 0.30, seg=8)
    else:
        # nose gear: drag brace folding forward, steering collar, taxi/landing lights
        knee = P(top - (top - mid) * 0.50, 0.55)
        m.cyl("steel", P(top - 0.1, 1.2), knee, ru * 0.44, seg=10)
        m.cyl("steel", knee, P(mid + 0.1, 0.0), ru * 0.44, seg=10)
        m.cyl("steel", P(top - 0.45), P(top - 0.62), ru * 1.7, seg=16)         # steering collar
        m.cyl("steel", P(tr + 0.3, 0, -0.05), P(tr + 0.3, 0.55, -0.05), ru * 0.3, seg=6)  # tow lug / bar stub
    # hydraulic lines
    for off in (-0.05, 0.05):
        pa, pb = P(top - 0.05, -0.12, off), P(mid + 0.1, -0.16, off)
        m.cyl("hose", pa, pb, 0.012, seg=5)
        m.cyl("hose", pb, P(tr + 0.25, -0.10, off + 0.04), 0.011, seg=5)
    # axle / bogie
    if axles > 1:
        span_ = (axles - 1) * tr * 2.35
        m.cyl("gear_metal", P(tr + 0.18, -span_ / 2 - 0.1), P(tr + 0.18, span_ / 2 + 0.1), ru * 0.80, seg=12)
        m.cyl("steel", P(tr + 0.12), P(tr + 0.34), ru * 1.10, seg=12)
    for a in range(axles):
        az = (a - (axles - 1) / 2) * tr * 2.35
        m.cyl("gear_metal", P(tr, az, -wx), P(tr, az, wx), ru * 0.38, seg=10)
        if axles > 1:
            m.cyl("gear_metal", P(tr + 0.18), P(tr, az), ru * 0.34, seg=8)
        for sw_ in (-1, 1):
            m.wheel("tyre", "rim", (gx + sw_ * wx * 0.98, tr, gz + az), tr, tr * 0.58)
            # brake unit on the inboard side: housing, torque tube, calipers
            bx = gx + sw_ * wx * 0.98 - sw_ * tr * 0.34
            m.cyl("brake", (bx, tr, gz + az), (bx + sw_ * tr * 0.20, tr, gz + az), tr * 0.42, seg=18)
            for k in range(4):
                th = math.radians(40 + 90 * k)
                m.cyl("steel", (bx, tr + math.cos(th) * tr * 0.43, gz + az + math.sin(th) * tr * 0.43),
                      (bx + sw_ * tr * 0.2, tr + math.cos(th) * tr * 0.43, gz + az + math.sin(th) * tr * 0.43), tr * 0.06, seg=6)
            m.cyl("engine_dark", (gx + sw_ * wx * 0.98 + sw_ * tr * 0.30, tr, gz + az), (gx + sw_ * wx * 0.98 + sw_ * tr * 0.37, tr, gz + az), tr * 0.18, seg=12)
    # small gear-leg light (nose) / brake-cooling hint handled by materials


# ----------------------------------------------------------------------------------------------------
#                         fuselage skin: windows / doors / cockpit / seams are cells of the skin
# ----------------------------------------------------------------------------------------------------
def cockpit_band(fus, ne, t, Rr=None):
    """Window band on the nose at station t: (theta_top, theta_bottom) from the crown (radians)."""
    Rr = fus.W / 2
    t0, t1 = ne * 0.50, ne * 0.985
    u = (t - t0) / (t1 - t0)
    rr = Rr * max(fus.scale(t), 0.2)
    lo = Rr * 0.10
    hi = lo + 0.40 + 0.20 * min(max(u, 0), 1) ** 0.8          # window height in metres (not scaled with the fuselage)
    return math.acos(min(0.97, hi / rr)), math.acos(min(0.97, lo / rr))


def hd_skin(m, fus, S):
    L = fus.L
    Rf = fus.W / 2
    cpt = an.Cockpit(S["_name"], fus, S)
    ne = cpt.s_end / L                 # barrel starts behind the cockpit side windows
    te = 1 - S["tail"] / L
    cargo = bool(S.get("cargo"))
    dl = 0.005          # half line width (m)
    twopi = 2 * math.pi
    Lm = lambda dm: dm / L
    # ---------------- features in (t, theta) space ----------------
    doors = []
    dsz = S.get("door_size", (1.0, 1.9))
    if cargo:
        dsz = (3.4, 2.5)
    door_y = 0.05 if cargo else S.get("door_y", 0.10)
    a_d = math.acos(max(-1, min(1, door_y)))
    for fr in (S["doors"] if not cargo else [0.30]):
        doors.append((fr, Lm(dsz[0] / 2), dsz[1] / 2 / Rf, a_d))
    frames = []
    pitch = 3.4 if L < 50 else 4.2
    f = ne
    while f < te - 0.005:
        frames.append(f)
        f += pitch / L
    rects = []                 # outline rectangles (t0,t1,th0,th1) right side; mirrored automatically
    wz = S["wing_x"]
    for (a0, a1, b0, b1) in ((ne * 1.02, ne * 1.02 + 0.020, 112, 150), (wz - 0.095, wz - 0.045, 118, 152), (te - 0.05, te - 0.005, 122, 152),
                             (wz + 0.18, wz + 0.23, 120, 152)):
        if ne < a0 and a1 < te:
            rects.append((a0, a1, math.radians(b0), math.radians(b1)))
    for (fr, hwt, hat, ad) in doors:
        rects.append((fr - hwt, fr + hwt, ad - hat, ad + hat))
    seams = [math.radians(x) for x in (22, 108, 138)]
    # ---------------- windows ----------------
    wins = []                  # (tc, a_w, hw, hh)
    rows = []
    if not cargo:
        z0 = -L / 2 + S["doors"][0] * L + 0.95
        z1 = L / 2 - S["tail"] * 0.95
        rows.append((math.acos(S.get("win_y", 0.26)), z0, z1, 0.508, (0.23, 0.34)))
        if S.get("win2"):
            rows.append((math.acos(S["win2"]), -L / 2 + L * 0.13, -L / 2 + L * 0.62, 0.62, (0.22, 0.30)))
    fo = 0.032
    row_bands = []
    for (aw, z0, z1, pitch_, (ww, wh)) in rows:
        hw, hh = ww / 2, wh / 2
        n = int((z1 - z0) / pitch_)
        row_bands.append((aw - (hh + fo) / Rf, aw + (hh + fo) / Rf, aw))
        for k in range(n):
            tc = (z0 + k * pitch_ + L / 2) / L
            if tc - Lm(hw + fo) < ne + 0.002 or tc + Lm(hw + fo) > te - 0.002:
                continue
            bad = False
            for (fr, hwt, hat, ad) in doors:
                if abs(tc - fr) < hwt + Lm(hw + fo + 0.12):
                    bad = True
            for f_ in frames:
                if abs(tc - f_) < Lm(hw + fo + dl + 0.01):
                    bad = True
            if not bad:
                wins.append((tc, aw, hw, hh))
    # door windows (small) in the first window row
    if rows and not cargo:
        aw, _, _, _, _ = rows[0]
        for (fr, hwt, hat, ad) in doors:
            wins.append((fr, aw, 0.10, 0.16))
    # ---------------- rows shared by every barrel band ----------------
    base_rows = [ne, te] + list(np.arange(ne, te, 0.55 / L))
    feat_rows = []
    for f_ in frames:
        feat_rows += [f_ - Lm(dl), f_ + Lm(dl)]
    for (a0, a1, b0, b1) in rects:
        feat_rows += [a0 - Lm(dl), a0 + Lm(dl), a1 - Lm(dl), a1 + Lm(dl)]
    barrel_rows = merge_sorted([x for x in base_rows + feat_rows if ne - 1e-9 <= x <= te + 1e-9], 2e-5)
    # frames at the nose/barrel junction: let the first line cell start exactly at ne
    # ---------------- angular bands ----------------
    bands = []   # (lo, hi, is_window_row)
    edges_r = [(0.0, None)]
    cur = 0.0
    for (lo, hi, aw) in sorted(row_bands):
        bands.append((cur, lo, False))
        bands.append((lo, hi, True))
        cur = hi
    last_hi = cur
    right = list(bands)
    belly = (last_hi, twopi - last_hi, False)
    left = [(twopi - hi, twopi - lo, w) for (lo, hi, w) in reversed(right)]
    allb = right + [belly] + left if row_bands else [(0.0, twopi, False)]
    if not row_bands:
        allb = [(0.0, math.pi, False), (math.pi, twopi, False)]
    else:
        allb = right + [belly] + left
        # tail-end of right list was (…, last_hi)
    # ---------------- classification ----------------
    def line_cell(tc, thc, dth_half, dt_half):
        a = thc if thc <= math.pi else twopi - thc
        for f_ in frames:
            if abs(tc - f_) < Lm(dl) * 1.05:
                return True
        for s_ in seams + [0.0, math.pi]:
            if abs(a - s_) < (dl / Rf) * 1.05:
                return True
        for (a0, a1, b0, b1) in rects:
            e = dl / Rf
            et = Lm(dl)
            outer = (a0 - et * 1.02 <= tc <= a1 + et * 1.02) and (b0 - e * 1.02 <= a <= b1 + e * 1.02)
            inner = (a0 + et * 1.02 < tc < a1 - et * 1.02) and (b0 + e * 1.02 < a < b1 - e * 1.02)
            if outer and not inner:
                return True
        return False

    for (lo, hi, isw) in allb:
        if hi - lo < 1e-6:
            continue
        rws = barrel_rows
        if isw:
            # window band: only window / feature rows (cells alternate skin | window)
            wrows = list(feat_rows) + [ne, te]
            for (tc, aw, hw, hh) in wins:
                if lo - 1e-6 <= aw <= hi + 1e-6 or lo - 1e-6 <= twopi - aw <= hi + 1e-6:
                    wrows += [tc - Lm(hw + fo), tc + Lm(hw + fo)]
            rws = merge_sorted([x for x in wrows if ne - 1e-9 <= x <= te + 1e-9], 2e-5)
            cols = np.array([lo, hi])
        else:
            nb = max(1, int(math.ceil((hi - lo) / math.radians(5.5))))
            cl = list(np.linspace(lo, hi, nb + 1))
            e = dl / Rf
            for s_ in seams + [0.0, math.pi]:
                for sg in (1, -1):
                    ang = s_ if sg > 0 else twopi - s_
                    for dd in (-e, e):
                        if lo < ang + dd < hi:
                            cl.append(ang + dd)
            for (a0, a1, b0, b1) in rects:
                for b in (b0, b1):
                    for sg in (1, -1):
                        ang = b if sg > 0 else twopi - b
                        for dd in (-e, e):
                            if lo < ang + dd < hi:
                                cl.append(ang + dd)
            cols = merge_sorted(cl, 1e-6)
        wlist = [w for w in wins if (isw and (lo - 1e-6 <= w[1] <= hi + 1e-6 or lo - 1e-6 <= twopi - w[1] <= hi + 1e-6))]
        def cls(tc, thc, wlist=wlist, isw=isw):
            if isw:
                for (wt, aw, hw, hh) in wlist:
                    if abs(tc - wt) < Lm(hw + fo):
                        return None
            return "panel_line" if line_cell(tc, thc, 0, 0) else "livery_body"
        fus_grid(m, fus, rws, cols, cls)
        if isw:
            for (wt, aw, hw, hh) in wlist:
                for sg in (1, -1):
                    th_ = aw if sg > 0 else twopi - aw
                    if lo - 1e-6 <= th_ <= hi + 1e-6:
                        window_hole(m, fus, wt, th_, hw, hh, fo)
    # ---------------- tail cone ----------------
    tr_rows = merge_sorted(list(np.linspace(te, 1.0, 34) ** 1.0) + [te], 2e-5)
    cols = np.linspace(0, twopi, 73)
    fus_grid(m, fus, tr_rows, cols, lambda tc, thc: "livery_body")
    ring = np.array([fus.point(1.0, a) for a in np.linspace(0, twopi, 73)[:-1]])
    m.poly_flat("belly", ring[::-1], (0, 0, 1))
    # ---------------- nose (radome + cockpit) ----------------
    cpt.build_skin(m, ne)
    return cpt


def hd_nose(m, fus, S, ne):
    L = fus.L
    Rf = fus.W / 2
    twopi = 2 * math.pi
    tr = ne * 0.34
    t0, t1 = ne * 0.50, ne * 0.985
    tw0, tw1 = t0, t0 + (t1 - t0) * 0.50
    ts0, ts1 = t0 + (t1 - t0) * 0.54, t0 + (t1 - t0) * 0.82
    tf0, tf1 = t0 + (t1 - t0) * 0.86, t1
    panes = [(tw0, tw1), (ts0, ts1), (tf0, tf1)]
    mar = 0.028
    dtm = mar / L

    def pane_of(tc, a):
        """0 = none, 1 = glass, 2 = frame (dark surround)."""
        res = 0
        for (pa, pb) in panes:
            ah, al = cockpit_band(fus, ne, min(max(tc, pa), pb))
            amar = mar / Rf
            if pa - dtm <= tc <= pb + dtm and ah - amar <= a <= al + amar:
                res = max(res, 2)
                if pa <= tc <= pb and ah <= a <= al:
                    return 1
        return res

    def cls_fine(tc, thc):
        a = thc if thc <= math.pi else twopi - thc
        if tr - 0.0035 / L <= tc <= tr + 0.0035 / L:
            return "panel_line"
        if tc < tr:
            return "radome"
        p = pane_of(tc, a)
        if p == 1:
            return "glass"
        if p == 2:
            return "engine_dark"
        return "livery_body"

    zone = (t0 - dtm - 0.002, t1 + dtm + 0.002)
    fine_rows = [0.0004, tr - 0.0035 / L, tr + 0.0035 / L, ne]
    fine_rows += list(np.arange(0.0004, zone[0], 0.14 / L)) + list(np.arange(zone[0], zone[1], 0.035 / L)) + list(np.arange(zone[1], ne, 0.14 / L))
    fine_rows = merge_sorted([x for x in fine_rows if 0.0004 <= x <= ne], 1e-5)
    coarse_rows = merge_sorted(list(np.arange(0.0004, ne, 0.12 / L)) + [tr - 0.0035 / L, tr + 0.0035 / L, ne], 1e-5)
    a_f0, a_f1 = math.radians(3.0), math.radians(100.0)
    fine_cols_r = np.linspace(a_f0, a_f1, int((a_f1 - a_f0) / math.radians(2.4)) + 1)
    bands = [
        (np.linspace(0.0, a_f0, 2), coarse_rows),
        (fine_cols_r, fine_rows),
        (np.linspace(a_f1, twopi - a_f1, 24), coarse_rows),
        (twopi - fine_cols_r[::-1], fine_rows),
        (np.linspace(twopi - a_f0, twopi, 2), coarse_rows),
    ]
    for cols, rws in bands:
        fus_grid(m, fus, rws, cols, cls_fine)
    # lightning-diverter strips on the radome as real ridges (thin boxes sunk into the cone)
    for deg in (0, 60, 120, 180, 240, 300):
        a = math.radians(deg)
        p0, p1 = fus.point(0.0006, a), fus.point(tr * 0.97, a)
        m.cyl("engine_metal", p0, p1 + (p0 - p1) * 0.0, 0.007, seg=5)


def build_airliner(name, S):
    m = HDModel(name)
    L, W = S["L"], S["W"]
    H = S.get("H", W)
    ah = S["axis_h"]
    fus = HDFus(L, W, H, S["nose"], S["tail"], S.get("droop", 0.28 * W / 2 * 0.0 + 0.35), S.get("upsweep", 0.55 * W / 2),
              ah, hump=S.get("hump", 0.0), hump_t=S.get("hump_t", (0.07, 0.33)))
    S = dict(S, _name=name)
    _c = an.COCKPIT[name]
    fus.knee = (_c["sf"], S.get("knee", 0.22) * _c["k"], _c["k"])
    cpt = hd_skin(m, fus, S)
    R = W / 2
    # ---- cockpit + windows + doors
    ne = S["nose"] / L
    cpt.build_details(m, S)
    hd_fuselage_details(m, fus, S)
    # belly fairing (wing-body)
    wz = -L / 2 + S["wing_x"] * L  # LE root z
    fair_len = S["root_chord"] * 0.95
    # wing-body fairing: lofted canoe that blends into the fuselage skin at both ends
    fz0, fz1 = wz + fair_len * 0.05, wz + fair_len * 1.95
    FP, FR = [], []
    for q in np.linspace(0, 1, 20):
        z_ = fz0 + (fz1 - fz0) * q
        env = max(0.03, math.sin(math.pi * q ** 0.85) ** 0.75)
        cyc = fus.cy((z_ + L / 2) / L)
        w_ = R * 0.90 * env
        top_ = cyc - R * 0.55
        bot_ = cyc - R * (0.99 + 0.075 * env)
        FP.append([(w_ * math.sin(th), top_ - (top_ - bot_) * math.cos(th), z_) for th in np.linspace(-math.pi / 2, math.pi / 2, 25)])
        FR.append((0, top_ + 0.2, z_))
    m.grid("belly", np.array(FP), closed=False, ref=np.array(FR), flip=False)

    # ---- wings
    sp = S["span"] / 2
    root_x = R * 0.55
    yr = ah - R * S.get("wing_low", 0.48)
    dih = math.radians(S["dihedral"])
    sw = math.tan(math.radians(S["sweep"]))
    kink = S.get("kink", 0.36)
    stations = []
    ns = 20
    tipx = sp
    wing_tip = S.get("tip", "none")
    flex = S.get("flex", 0.0)
    for k in range(ns + 1):
        s = k / ns
        x = root_x + (sp - root_x) * s
        if s <= kink:
            ch = S["root_chord"] + (S["mid_chord"] - S["root_chord"]) * (s / kink)
            sweep_mul = 0.55
        else:
            ch = S["mid_chord"] + (S["tip_chord"] - S["mid_chord"]) * ((s - kink) / (1 - kink))
            sweep_mul = 1.0
        le_z = wz + (x - root_x) * sw * (1.0 if s > kink else sweep_mul)
        if s > kink:
            le_z = wz + (sp * kink + (-root_x * (1 - kink))) * sw * 0 + (root_x + (sp - root_x) * kink - root_x) * sw * 0.55 + (x - (root_x + (sp - root_x) * kink)) * sw
        y = yr + math.tan(dih) * (x - root_x) + flex * (x - root_x) ** 2 / (sp**2) * sp * 0.06
        t = 0.145 - 0.06 * s
        stations.append(dict(p=(x, y, le_z), c=ch, t=t, up=(0, 1, 0), twist=-2.5 * s))
    # tips
    wing_st = list(stations)
    last = stations[-1]
    if wing_tip == "sharklet" or wing_tip == "blended":
        hgt = S.get("tip_h", 1.9)
        for k in range(1, 7):
            u = k / 6
            ang = math.radians(S.get("cant", 78)) * (u**0.8)  # rotates from horizontal to vertical
            cx = last["p"][0] + math.sin(0.2) * hgt * u * 0.6 + hgt * 0.15 * u**2
            cy = last["p"][1] + hgt * (u**0.9)
            cz = last["p"][2] + hgt * u * 0.9 + (0.3 * u**2) * hgt
            ch = last["c"] * (1 - 0.62 * u)
            up = (math.cos(ang), math.sin(ang) * 0 + (1 - u * 0.97), 0)
            up = norm(np.array([math.sin(ang * 0.95), math.cos(ang * 0.95), 0]))
            stations.append(dict(p=(cx, cy, cz), c=max(ch, 0.35), t=0.09, up=tuple(up), twist=0))
    elif wing_tip == "raked":
        ext = S.get("tip_h", 2.4)
        for k in range(1, 4):
            u = k / 3
            stations.append(dict(p=(last["p"][0] + ext * u, last["p"][1] + ext * 0.18 * u, last["p"][2] + ext * 1.15 * u * (0.6 + 0.4 * u)),
                                 c=last["c"] * (1 - 0.78 * u) + 0.2, t=0.08, up=(0, 1, 0)))
    tip_x = max(st["p"][0] for st in stations)
    tip_y = max(st["p"][1] for st in stations)
    tip_z = [st["p"][2] for st in stations if st["p"][0] == tip_x][0]
    tip_st = stations[len(wing_st) - 1:]
    # ---- wing: fixed box + animated slats, flaps, spoilers and ailerons (each its own glTF node)
    for sg in (1, -1):
        mir = sg < 0
        sd = "l" if mir else "r"
        WP = lambda mat, u0, u1, c0, c1, **kw: hd_wing_piece(m, mat, wing_st, u0, u1, c0, c1, mir, **kw)
        eng_u = [(e_["x"] - root_x) / (sp - root_x) for e_ in S["engines"]]
        main_rects = [(a_, b_, 0.20, 0.50, -1) for (a_, b_) in ((0.14, 0.30), (0.31, 0.46), (0.47, 0.62), (0.66, 0.84))]
        main_rects += [(a_, b_, 0.20, 0.40, 1) for (a_, b_) in ((0.16, 0.40), (0.42, 0.70))]
        main_fills = [(0.02, 0.14, 0.28, 0.38, 1, "boot")]
        WP("wing", 0, 1, 0.13, 0.62, n=26, cf_lines=[(0.40, 0)], rects=main_rects, fills=main_fills, lw_u=0.008 / sp, ustep=0.1)
        WP("wing", 0, 0.12, 0.62, 0.76)
        WP("wing", 0.60, 1, 0.62, 0.76)
        for i, (a_, b_) in enumerate(((0.12, 0.36), (0.36, 0.60))):
            WP("wing", a_, b_, 0.62, 0.76, grp=1, ch="spoiler", k=-0.9, name="spoiler%d_%s" % (i, sd), hinge_c=0.62)
        WP("wing", 0, 0.10, 0, 0.13)
        WP("wing", 0.92, 1, 0, 0.13)
        WP("wing_dark", 0.10, 0.92, 0, 0.13, grp=1, ch="slat", k=-0.28, name="slat_" + sd, hinge_c=0.10) if False else \
            WP("wing", 0.10, 0.92, 0, 0.13, grp=1, ch="slat", k=-0.28, name="slat_" + sd, hinge_c=0.10)
        for (a_, b_) in ((0, 0.08), (0.62, 0.68), (0.93, 1)):
            WP("wing", a_, b_, 0.76, 1.0)
        WP("wing", 0.08, 0.34, 0.76, 1.0, grp=1, ch="flap", k=0.75, name="flap_in_" + sd)
        WP("wing", 0.34, 0.62, 0.76, 1.0, grp=1, ch="flap", k=0.75, name="flap_out_" + sd)
        WP("wing", 0.68, 0.93, 0.76, 1.0, grp=1, ch="roll", k=(0.5 if mir else -0.5), name="aileron_" + sd)
        if len(tip_st) >= 2:
            hd_loft(m, "livery_trim" if wing_tip in ("sharklet", "blended") else "wing", tip_st, 0, 1, 0.0, 1.0, mir, n=34, close_root=True, close_tip=True, ustep=0.1)
        # flap-track canoe fairings under the trailing edge
        for u in (0.16, 0.30, 0.46, 0.60):
            st0 = interp_stations(wing_st, u, u)[0]
            x, y, z = st0["p"]
            ch_ = st0["c"]
            ln = 0.42 * ch_
            r_ = 0.05 + 0.011 * ch_
            m.revolve("flap_track", [(0, 0.0), (0.18 * ln, r_ * 0.9), (0.55 * ln, r_), (0.85 * ln, r_ * 0.6), (ln, 0.0)], "z",
                      (sg * x, y - 0.10 - 0.015 * ch_, z + 0.72 * ch_), seg=12)
        if S.get("fence"):
            for u_ in S["fence"]:
                st_ = interp_stations(wing_st, u_, u_)[0]
                x_, y_, z_ = st_["p"]
                m.box("wing", (sg * x_, y_ + 0.05, z_ + st_["c"] * 0.25), (0.03, 0.42, st_["c"] * 0.5))
        hd_wing_details(m, S, wing_st, mir, [])
        # wing-tip strobe (white) at the trailing edge
        m.box("light_white", (sg * tip_x, tip_y + 0.02, tip_z + 1.1), (0.1, 0.1, 0.16))
        # wing-tip navigation light + strobe, landing light at the root
        m.box("light_red" if mir else "light_green", (sg * tip_x, tip_y + 0.02, tip_z + 0.55), (0.14, 0.14, 0.28))
        m.box("light_white", (sg * (root_x + 3.2), yr - 0.28, wz + 0.4), (0.4, 0.1, 0.5))
    # ---- engines
    anchors = []
    for ei, ex in enumerate(S["engines"]):
        xe, de, le, fwd, drop = ex["x"], ex["d"], ex["len"], ex["fwd"], ex["drop"]
        frac = (xe - root_x) / (sp - root_x)
        i = min(int(frac * ns), ns - 1)
        st0, st1 = wing_st[i], wing_st[i + 1]
        u = frac * ns - i
        le_z = st0["p"][2] + (st1["p"][2] - st0["p"][2]) * u
        wy = st0["p"][1] + (st1["p"][1] - st0["p"][1]) * u
        cz = le_z - fwd
        cy = wy - drop
        for sgn in (1, -1):
            hd_engine(m, (sgn * xe, cy, cz), le, de, chevrons=S.get("chevrons", False), flat=bool(S.get("nac_flat")))
            with m.group("fan%d_%s" % (ei, "l" if sgn < 0 else "r"), "spin", (sgn * xe, cy, cz), (0, 0, 1), 1.0):
                hd_fan(m, (sgn * xe, cy, cz + 0.10 * le), de / 2, nb=22)
            pz0, pz1 = cz + le * 0.18, cz + le * 0.92
            pol = [(pz0, cy + de * 0.46), (pz1, cy + de * 0.40), (le_z + 2.8, wy + 0.1), (le_z - 0.2, wy + 0.18)]
            xx = sgn * xe
            m.prism("nacelle", pol, xx - 0.17, xx + 0.17, crease=70)
            # pylon trailing fairing + nacelle strake + exhaust chevron ring
            m.revolve("engine_metal", [(le * 0.95, de * 0.34), (le * 1.02, de * 0.33), (le * 1.04, de * 0.30)], "z", (xx, cy, cz), seg=24)
        anchors.append([xe, cy, cz])
    # ---- tail: fixed fin + rudder, fixed stabiliser + elevators
    tz = L / 2 - S["tail"] * 0.55 - S["fin_root"] * 0.75
    fh = S["fin_h"]
    base_y = ah + R * 0.55
    fs = []
    for k in range(9):
        s_ = k / 8
        y = base_y + fh * s_
        z = tz + math.tan(math.radians(S["fin_sweep"])) * fh * s_
        ch = S["fin_root"] + (S["fin_tip"] - S["fin_root"]) * s_
        fs.append(dict(p=(0.0, y, z), c=ch, t=0.11 - 0.03 * s_, up=(1, 0, 0)))
    fin_fills = [(0.0, 1.0, 0.0, 0.016, 0, "boot")]
    hd_wing_piece(m, "livery_tail", fs, 0, 1, 0.0, 0.70, False, cf_lines=[(0.08, 0)], fills=fin_fills, rects=[(0.15, 0.40, 0.72 - 0.1, 0.62, 0), (0.45, 0.80, 0.30, 0.62, 0)], lw_u=0.0012, ustep=0.05)
    hd_wing_piece(m, "livery_tail", fs, 0, 1, 0.70, 1.0, False, grp=1, ch="yaw", k=0.45, name="rudder", hinge_c=0.70, ustep=0.1)
    m.box("light_white", (0, base_y + fh + 0.05, fs[-1]["p"][2] + fs[-1]["c"] * 0.98), (0.12, 0.14, 0.3))
    hz = L / 2 - S["tail"] * 0.75 - S["hs_root"]
    hy = ah + R * (0.45 + S.get("hs_up", 0.1))
    hx0 = R * 0.35
    hsp = S["hs_span"] / 2
    hs = []
    for k in range(9):
        s_ = k / 8
        x = hx0 + (hsp - hx0) * s_
        z = hz + math.tan(math.radians(S["hs_sweep"])) * (x - hx0)
        ch = S["hs_root"] + (S["hs_tip"] - S["hs_root"]) * s_
        hs.append(dict(p=(x, hy + 0.06 * x, z), c=ch, t=0.10 - 0.03 * s_, up=(0, 1, 0)))
    for sg in (1, -1):
        mir = sg < 0
        hd_wing_piece(m, "wing", hs, 0, 1, 0.0, 0.68, mir, fills=[(0.0, 1.0, 0.0, 0.016, 0, "boot")], cf_lines=[(0.30, 0)], rects=[(0.20, 0.55, 0.36, 0.62, 0)], lw_u=0.002, ustep=0.1)
        hd_wing_piece(m, "wing", hs, 0, 1, 0.68, 1.0, mir, grp=1, ch="pitch", k=-0.5, name="elevator_" + ("l" if mir else "r"), hinge_c=0.68, ustep=0.1)
    hd_tail_details(m, S, fs, hs, fus)
    # ---- extra tail engine (MD-11 style)
    if S.get("tail_engine"):
        te = S["tail_engine"]
        tc = (0, base_y + fh * 0.12 + 0.2, L / 2 - te["len"] - S["tail"] * 0.35)
        hd_engine(m, tc, te["len"], te["d"])
        with m.group("fan_tail", "spin", tc, (0, 0, 1), 1.0):
            hd_fan(m, (tc[0], tc[1], tc[2] + 0.10 * te["len"]), te["d"] / 2, nb=20)
        anchors.append([0, tc[1], L / 2 - 6])
    # ---- landing gear: animated groups (retract on the `gear` channel, doors on `gdoor`)
    ng = S["nose_gear_t"]
    nz = -L / 2 + ng * L
    tyre_r = S["nose_tyre"]
    belly = float(fus.point(ng, math.pi)[1])
    ru = 0.075 * R
    def leg(gx, gz, top, tr, axles, wx, ru_, steer=False):
        hd_leg(m, gx, gz, top, tr, axles, wx, ru_, steer=steer, main=not steer)
    # nose gear (retracts forward)
    with m.group("gear_nose", "gear", (0, belly + 0.5, nz), (1, 0, 0), 1.5):
        leg(0.0, nz, belly + 0.5, tyre_r, 1, tyre_r * 0.62, ru * 0.9, steer=True)
        m.box("light_white", (0.0, belly + 0.9, nz + 0.3), (0.16, 0.1, 0.16))
    for sg in (-1, 1):
        with m.group("gdoor_n_" + ("l" if sg < 0 else "r"), "gdoor", (sg * 0.62, belly + 0.08, nz), (0, 0, 1), 1.25 * sg):
            m.box("belly", (sg * 0.30, belly + 0.08, nz), (0.62, 0.04, 1.5))
    # main gear (retracts inward)
    mg = S["main_gear"]
    mr = mg["tyre"]
    for sg in (-1, 1):
        gx = sg * mg["x"]
        gz = wz + mg["z"]
        topy = yr + 0.15 if not mg.get("body") else belly + 0.9
        with m.group("gear_main_" + ("l" if sg < 0 else "r"), "gear", (gx, topy, gz), (0, 0, 1), -1.5 * sg):
            leg(gx, gz, topy, mr, mg["axles"], mr * 0.66, ru * 1.5)
    for bi, extra in enumerate(S.get("body_gear", [])):
        for sg in ((-1, 1) if extra["x"] > 0 else (0,)):
            gx = sg * extra["x"]
            gz = wz + extra["z"]
            top = belly + 1.0
            if sg:
                with m.group("gear_body%d_%s" % (bi, "l" if sg < 0 else "r"), "gear", (gx, top, gz), (0, 0, 1), -1.5 * sg):
                    leg(gx, gz, top, mr, extra["axles"], mr * 0.66, ru * 1.3)
            else:
                with m.group("gear_body%d_c" % bi, "gear", (gx, top, gz), (1, 0, 0), 1.5):
                    leg(gx, gz, top, mr, extra["axles"], mr * 0.66, ru * 1.3)
    # ---- fuselage furniture: APU exhaust, antennas, pitot tubes, beacons, strobes
    m.revolve("engine_dark", [(0, 0.22), (0.4, 0.2)], "z", (0, ah + fus.up * 0.95 + R * 0.05, L / 2 + 0.0), seg=12)
    m.box("engine_metal", (0, ah + fus.H / 2 + fus.hump + 0.12, -L / 2 + L * 0.38), (0.06, 0.3, 0.5))
    m.box("engine_metal", (0, ah - fus.H / 2 - 0.12, -L / 2 + L * 0.34), (0.06, 0.22, 0.6))
    m.box("engine_metal", (0, ah + fus.H / 2 + fus.hump + 0.1, -L / 2 + L * 0.58), (0.05, 0.22, 0.4))
    m.box("beacon_amber", (0, ah + fus.H / 2 + fus.hump + 0.08, -L / 2 + L * 0.42), (0.28, 0.12, 0.28))
    m.box("light_red", (0, ah - fus.H / 2 - 0.08, -L / 2 + L * 0.40), (0.28, 0.12, 0.28))
    if S.get("cargo"):
        pass
    m.meta = dict(
        tip=[tip_x, tip_y, tip_z + 0.6],
        engines=anchors,
        nose=[0, ah - 0.3, -L / 2 + 0.5],
        tail=[0, base_y + fh, tz + math.tan(math.radians(S["fin_sweep"])) * fh + S["fin_tip"]],
        height=base_y + fh,
        axis=ah,
        len=L,
        span=S["span"],
        fus_w=W,
        win_y=S.get("win_y", 0.30),
        doors=[float(x) for x in S.get("doors", [])],
        wing_t=float(S["wing_x"]),
        cargo=bool(S.get("cargo")),
        beacon_top=[0, ah + fus.H / 2 + fus.hump + 0.15, -L / 2 + L * 0.42],
        beacon_bottom=[0, ah - fus.H / 2 - 0.1, -L / 2 + L * 0.40],
    )
    return m


SPECS = {
    "A320": dict(L=37.6, W=3.95, H=4.14, axis_h=3.55, nose=5.4, tail=9.6, droop=0.45, upsweep=1.0, wing_x=0.385, root_chord=6.2, mid_chord=3.9,
                 tip_chord=1.55, span=35.8, sweep=25, dihedral=5.0, tip="sharklet", tip_h=1.9, wing_low=0.52,
                 engines=[dict(x=5.75, d=2.35, len=4.5, fwd=2.2, drop=1.5)], fin_h=6.2, fin_root=6.2, fin_tip=2.3, fin_sweep=34,
                 hs_span=12.45, hs_root=3.6, hs_tip=1.2, hs_sweep=29, nose_gear_t=0.115, nose_tyre=0.38,
                 main_gear=dict(x=3.8, z=3.1, tyre=0.58, axles=1), doors=[0.194, 0.46, 0.60, 0.885], win_y=0.30),
    "B737": dict(L=38.5, W=3.76, H=4.0, axis_h=3.4, nose=5.2, tail=9.2, droop=0.35, upsweep=0.95, wing_x=0.385, root_chord=7.0, mid_chord=4.2,
                 tip_chord=1.7, span=35.8, sweep=25.5, dihedral=6.0, tip="blended", tip_h=2.4, wing_low=0.55, nac_flat=1,
                 engines=[dict(x=5.15, d=2.3, len=4.2, fwd=2.5, drop=1.15)], fin_h=6.3, fin_root=6.0, fin_tip=2.1, fin_sweep=36,
                 hs_span=14.3, hs_root=3.5, hs_tip=1.3, hs_sweep=32, nose_gear_t=0.12, nose_tyre=0.36,
                 main_gear=dict(x=3.5, z=3.0, tyre=0.55, axles=1), doors=[0.172, 0.42, 0.58, 0.86], win_y=0.30),
    "B777": dict(L=73.9, W=6.2, H=6.3, axis_h=5.3, nose=9.6, tail=17.5, droop=0.55, upsweep=1.6, wing_x=0.395, root_chord=14.0, mid_chord=8.0,
                 tip_chord=3.0, span=64.8, sweep=31.6, dihedral=5.5, tip="raked", tip_h=2.6, wing_low=0.50, flex=1.0,
                 engines=[dict(x=9.6, d=4.1, len=7.4, fwd=4.2, drop=2.9)], fin_h=9.8, fin_root=10.5, fin_tip=3.9, fin_sweep=40,
                 hs_span=21.8, hs_root=7.0, hs_tip=2.3, hs_sweep=36, nose_gear_t=0.105, nose_tyre=0.55,
                 main_gear=dict(x=5.5, z=9.5, tyre=0.65, axles=3), doors=[0.140, 0.27, 0.46, 0.64, 0.86], win_y=0.30),
    "B787": dict(L=62.8, W=5.77, H=5.97, axis_h=4.9, nose=9.0, tail=14.0, droop=0.5, upsweep=1.4, wing_x=0.40, root_chord=11.0, mid_chord=6.2,
                 tip_chord=2.0, span=60.1, sweep=32.2, dihedral=5.0, tip="raked", tip_h=2.4, wing_low=0.50, flex=2.2, chevrons=True, mask=True,
                 engines=[dict(x=9.0, d=3.55, len=6.2, fwd=3.6, drop=2.5)], fin_h=8.2, fin_root=8.8, fin_tip=3.2, fin_sweep=38,
                 hs_span=19.0, hs_root=5.6, hs_tip=1.9, hs_sweep=34, nose_gear_t=0.105, nose_tyre=0.5,
                 main_gear=dict(x=5.1, z=8.0, tyre=0.6, axles=2), doors=[0.150, 0.28, 0.50, 0.70, 0.88], win_y=0.30),
    "A350": dict(L=66.8, W=5.96, H=6.09, axis_h=5.0, nose=9.4, tail=15.0, droop=0.5, upsweep=1.5, wing_x=0.40, root_chord=11.5, mid_chord=6.4,
                 tip_chord=2.1, span=64.8, sweep=31.9, dihedral=5.0, tip="blended", tip_h=3.2, cant=72, wing_low=0.50, flex=1.6, chevrons=True, mask=True,
                 engines=[dict(x=9.6, d=3.75, len=6.5, fwd=3.8, drop=2.7)], fin_h=8.6, fin_root=9.0, fin_tip=3.4, fin_sweep=38,
                 hs_span=20.0, hs_root=5.8, hs_tip=2.0, hs_sweep=35, nose_gear_t=0.105, nose_tyre=0.52,
                 main_gear=dict(x=5.2, z=8.4, tyre=0.62, axles=3), doors=[0.150, 0.28, 0.50, 0.70, 0.88], win_y=0.30),
    "A380": dict(L=72.7, W=7.14, H=8.4, axis_h=6.2, nose=10.0, tail=19.0, droop=0.6, upsweep=1.9, wing_x=0.385, root_chord=17.0, mid_chord=9.0,
                 tip_chord=2.8, span=79.8, sweep=33.5, dihedral=5.5, tip="blended", tip_h=3.3, cant=82, wing_low=0.52, flex=1.4, hump=1.1, hump_t=(0.075, 0.80), fence=[0.45],
                 engines=[dict(x=12.0, d=3.7, len=6.8, fwd=4.0, drop=2.6), dict(x=25.0, d=3.7, len=6.8, fwd=3.6, drop=2.9)],
                 fin_h=10.8, fin_root=11.0, fin_tip=4.8, fin_sweep=42, hs_span=30.4, hs_root=9.0, hs_tip=3.0, hs_sweep=38,
                 nose_gear_t=0.10, nose_tyre=0.58, main_gear=dict(x=6.0, z=11.5, tyre=0.65, axles=2),
                 body_gear=[dict(x=2.2, z=14.0, axles=3)], doors=[0.165, 0.25, 0.46, 0.62, 0.85], win_y=0.22, win2=0.74,
                 door_y=0.0, door_size=(1.1, 2.0)),
    "B747F": dict(L=76.3, W=6.5, H=7.0, axis_h=5.6, nose=10.0, tail=17.0, droop=0.5, upsweep=1.7, wing_x=0.385, root_chord=15.5, mid_chord=8.4,
                  tip_chord=2.8, span=68.4, sweep=37.5, dihedral=6.5, tip="blended", tip_h=3.6, cant=80, wing_low=0.50, flex=1.2, fence=[0.5],
                  engines=[dict(x=11.4, d=3.0, len=6.0, fwd=3.6, drop=2.4), dict(x=23.5, d=3.0, len=6.0, fwd=3.2, drop=2.6)],
                  fin_h=11.0, fin_root=10.2, fin_tip=4.3, fin_sweep=40, hs_span=22.0, hs_root=8.0, hs_tip=2.6, hs_sweep=37,
                  nose_gear_t=0.115, nose_tyre=0.58, main_gear=dict(x=5.3, z=9.0, tyre=0.62, axles=2),
                  body_gear=[dict(x=2.3, z=12.0, axles=2)], doors=[0.12, 0.7], hump=1.9, cargo=True),
    "MD11F": dict(L=61.2, W=6.0, H=6.1, axis_h=5.0, nose=8.6, tail=14.0, droop=0.45, upsweep=1.6, wing_x=0.40, root_chord=12.0, mid_chord=6.6,
                  tip_chord=2.3, span=51.7, sweep=35, dihedral=6.0, tip="blended", tip_h=2.8, cant=80, wing_low=0.52, fence=[0.55],
                  engines=[dict(x=10.0, d=2.95, len=5.8, fwd=3.4, drop=2.1)], fin_h=7.2, fin_root=8.5, fin_tip=3.4, fin_sweep=44,
                  hs_span=17.0, hs_root=6.5, hs_tip=2.2, hs_sweep=36, nose_gear_t=0.10, nose_tyre=0.5,
                  main_gear=dict(x=5.0, z=8.0, tyre=0.58, axles=2), body_gear=[dict(x=0.0, z=9.5, axles=2)],
                  tail_engine=dict(d=2.9, len=5.4), doors=[0.12, 0.7], cargo=True),
    "E190": dict(L=36.2, W=3.01, H=3.4, axis_h=2.9, nose=4.8, tail=8.6, droop=0.3, upsweep=0.9, wing_x=0.40, root_chord=5.2, mid_chord=3.1,
                 tip_chord=1.3, span=28.7, sweep=23, dihedral=4.5, tip="sharklet", tip_h=1.3, wing_low=0.42,
                 engines=[dict(x=4.4, d=1.95, len=3.7, fwd=1.9, drop=1.35)], fin_h=5.0, fin_root=5.0, fin_tip=1.9, fin_sweep=36,
                 hs_span=10.0, hs_root=3.2, hs_tip=1.1, hs_sweep=28, nose_gear_t=0.12, nose_tyre=0.32,
                 main_gear=dict(x=2.95, z=2.4, tyre=0.5, axles=1), doors=[0.152, 0.58, 0.86], win_y=0.30, door_size=(0.9, 1.7)),
}



def main():
    out = os.environ.get("DFL_MODELS_OUT") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "models")
    mm.Model = HDModel
    mm.SPECS.update(SPECS)
    want = sys.argv[1:] or list(mm.SPECS) + ["C172"]
    mj_path = os.path.join(out, "models.json")
    meta = json.load(open(mj_path)) if os.path.exists(mj_path) else {}
    for name in want:
        m = build_airliner(name, mm.SPECS[name]) if name in mm.SPECS else __import__('aircraft_c172').build_c172(HDModel)
        tris = m.write_glb(os.path.join(out, name + ".glb"))
        meta[name] = m.meta
        print(f"{name:8s} {tris:8d} tris")
    with open(mj_path, "w") as f:
        json.dump(meta, f, indent=1)


if __name__ == "__main__":
    main()
