"""Cessna 172 built from the same watertight cell-skin machinery as the airliners."""
import math
import numpy as np
import make_models as mm
from make_models import norm
from aircraft_skin import fus_grid, merge_sorted, hd_wing_piece, revolve_segs, revolve_mask


class C172Body:
    """Duck-typed fuselage: point(t, theta, off), cy(t), scale(t) with sections from a table (z, halfwidth, centre y, half height)."""
    SEC = [(-3.60, 0.00, 1.02, 0.00), (-3.55, 0.20, 1.02, 0.20), (-3.38, 0.36, 1.03, 0.34), (-3.10, 0.47, 1.05, 0.43), (-2.55, 0.55, 1.08, 0.50),
           (-2.05, 0.58, 1.22, 0.62), (-1.10, 0.62, 1.38, 0.72), (0.35, 0.58, 1.40, 0.70), (1.20, 0.42, 1.43, 0.50), (2.50, 0.25, 1.52, 0.32),
           (3.60, 0.12, 1.66, 0.17), (4.15, 0.07, 1.73, 0.09)]
    Z0, Z1 = -3.60, 4.15

    def __init__(self):
        a = np.array(self.SEC)
        self.z, self.hw, self.cyv, self.hh = a[:, 0], a[:, 1], a[:, 2], a[:, 3]
        self.L = self.Z1 - self.Z0
        self.W = 1.24
        self.axis_h = 1.3

    def z_of(self, t):
        return self.Z0 + t * self.L

    def t_of(self, z):
        return (z - self.Z0) / self.L

    def scale(self, t):
        return 1.0

    def cy(self, t):
        return float(np.interp(self.z_of(t), self.z, self.cyv))

    def point(self, t, th, off=0.0):
        z = self.z_of(min(max(t, 0.0), 1.0))
        hw, hh, cy = (float(np.interp(z, self.z, v)) for v in (self.hw, self.hh, self.cyv))
        e = 2.5
        sa, ca = math.sin(th), math.cos(th)
        x = (hw + off) * math.copysign(abs(sa) ** (2 / e), sa)
        y = cy + (hh + off) * math.copysign(abs(ca) ** (2 / e), ca)
        return np.array([x, y, z])


def build_c172(HDModel):
    m = HDModel("C172")
    fb = C172Body()
    L = fb.L
    tz = fb.t_of
    twopi = 2 * math.pi
    fo = 0.03
    # ---- window layout (z ranges, theta ranges) ----
    wins = [  # (z0, z1, th0, th1)
        (-1.95, -1.30, math.radians(0), math.radians(40)),        # windscreen right half (wraps the crown)
        (-1.95, -1.30, twopi - math.radians(40), twopi),
        (-1.25, 0.25, math.radians(40), math.radians(88)),         # side windows R
        (-1.25, 0.25, twopi - math.radians(88), twopi - math.radians(40)),
        (0.45, 0.85, math.radians(0), math.radians(34)),           # rear window
        (0.45, 0.85, twopi - math.radians(34), twopi),
    ]
    posts = [(-1.25, 0.04), (-0.55, 0.025), (0.25, 0.04)]       # (z, half width) vertical pillars on the side window
    lines = [(-3.0, 0.004)]                                      # cowl split
    ang_cuts = [0.0, math.radians(40), math.radians(88), math.pi, twopi - math.radians(88), twopi - math.radians(40), twopi,
                math.radians(34), twopi - math.radians(34)]
    ang_cuts = sorted(set(ang_cuts))
    rows_z = [fb.Z0, fb.Z1, -3.0 - 0.004, -3.0 + 0.004]
    for (z0, z1, a0, a1) in wins:
        rows_z += [z0 - fo, z0, z1, z1 + fo]
    for (z, w) in posts:
        rows_z += [z - w, z + w]
    rows_z += list(np.arange(fb.Z0, fb.Z1, 0.35))
    rows = merge_sorted([fb.t_of(z) for z in rows_z if fb.Z0 - 1e-9 <= z <= fb.Z1 + 1e-9], 1e-6)
    # window frame dilation in angle: fo/hh
    def inwin(z, th, grow):
        for (z0, z1, a0, a1) in wins:
            hhz = np.interp(z, fb.z, fb.hh)
            ga = grow / max(hhz, 0.2)
            if z0 - grow <= z <= z1 + grow and a0 - ga <= th <= a1 + ga:
                if grow == 0 or True:
                    return True
        return False

    def cls(tc, thc):
        z = fb.z_of(tc)
        if abs(z + 3.0) < 0.0045:
            return "panel_line"
        if inwin(z, thc, 0.0):
            for (zp, w) in posts:
                if abs(z - zp) < w * 1.05 and math.radians(40) < thc < twopi - math.radians(40):
                    return "engine_dark"
            return "glass"
        if inwin(z, thc, fo * 1.2):
            return "engine_dark"
        # cowl air intake openings (two dark scoops front)
        if z < -3.2 and (math.radians(60) < thc < math.radians(120) or math.radians(240) < thc < math.radians(300)) and abs(z + 3.33) < 0.05:
            return "engine_dark"
        return "livery_body"
    cols_all = ang_cuts
    cols = []
    for a, b in zip(cols_all[:-1], cols_all[1:]):
        n = max(1, int(math.ceil((b - a) / math.radians(7))))
        cols += list(np.linspace(a, b, n + 1)[:-1])
    cols.append(cols_all[-1])
    # extra columns around the window frames so the dilated frame cells have real edges
    cols = merge_sorted(cols + [c + d for c in cols_all for d in (-fo / 0.6, fo / 0.6) if 0 < c + d < twopi], 1e-6)
    fus_grid(m, fb, rows, cols, cls)
    # ---- wing (high, strutted) ----
    wing = []
    for k in range(7):
        s = k / 6
        wing.append(dict(p=(0.55 + 5.0 * s, 2.18 - 0.03 * s, -0.55 + 0.35 * s), c=1.62 - 0.52 * s, t=0.13 - 0.02 * s, up=(0, 1, 0), twist=-2.0 * s))
    wtip = wing[-1]
    for sg in (1, -1):
        mir = sg < 0
        sd = "l" if mir else "r"
        hd_wing_piece(m, "wing", wing, 0, 1, 0, 0.70, mir, n=26, cf_lines=[(0.30, 0)], lw_u=0.004, ustep=0.17)
        hd_wing_piece(m, "wing", wing, 0, 0.45, 0.70, 1.0, mir, grp=1, ch="flap", k=0.6, name="flap_" + sd, n=20)
        hd_wing_piece(m, "wing", wing, 0.45, 1, 0.70, 1.0, mir, grp=1, ch="roll", k=(0.45 if mir else -0.45), name="aileron_" + sd, n=20)
        # lift strut (flattened) + jury strut, root fairing
        a0, a1 = np.array([sg * 0.56, 0.82, -0.25]), np.array([sg * 2.9, 2.42, -0.18])
        m.cyl("wing", a0, a1, 0.045, seg=10)
        m.cyl("steel", (sg * 1.75, 1.62, -0.215), (sg * 1.9, 2.12, -0.17), 0.016, seg=6)
        m.cyl("steel", a0 + np.array([0, 0, 0.0]), a0 + np.array([-sg * 0.05, 0.05, 0.0]), 0.06, seg=10)
        m.box("light_red" if mir else "light_green", (sg * 5.52, 2.14, 0.0), (0.08, 0.06, 0.14))
        m.box("light_white", (sg * 5.52, 2.14, 0.2), (0.06, 0.05, 0.06))
        m.cyl("steel", (sg * 3.2, 2.15, -0.58), (sg * 3.2, 2.15, -0.84), 0.01, seg=5) if sg > 0 else None   # pitot
    # ---- empennage ----
    fin = []
    for k in range(6):
        s_ = k / 5
        fin.append(dict(p=(0, 1.55 + 1.15 * s_, 2.65 + 1.05 * s_), c=1.55 - 0.78 * s_, t=0.10, up=(1, 0, 0)))
    hd_wing_piece(m, "livery_tail", fin, 0, 1, 0, 0.62, False, n=22, fills=[(0, 1, 0, 0.02, 0, "boot")])
    hd_wing_piece(m, "livery_tail", fin, 0, 1, 0.62, 1.0, False, grp=1, ch="yaw", k=0.45, name="rudder", hinge_c=0.62, n=18)
    hs = []
    for k in range(5):
        s_ = k / 4
        hs.append(dict(p=(0.15 + 1.6 * s_, 1.66, 3.25 + 0.3 * s_), c=1.0 - 0.35 * s_, t=0.10, up=(0, 1, 0)))
    for sg in (1, -1):
        mir = sg < 0
        hd_wing_piece(m, "wing", hs, 0, 1, 0, 0.60, mir, n=22)
        hd_wing_piece(m, "wing", hs, 0, 1, 0.60, 1.0, mir, grp=1, ch="pitch", k=-0.5, name="elev_" + ("l" if mir else "r"), hinge_c=0.60, n=18)
    m.box("light_white", (0, 2.72, 3.75), (0.1, 0.1, 0.1))
    m.box("beacon_amber", (0, 2.75, 2.6), (0.12, 0.08, 0.2))
    # ---- engine: spinner, prop, exhaust, oil door ----
    zc = fb.Z0
    with m.group("prop", "spin", (0, 1.02, zc), (0, 0, 1), 1.0):
        sp = mm.catmull if hasattr(mm, "catmull") else None
        m.revolve("spinner_white", [(zc - 0.32, 0.0), (zc - 0.27, 0.07), (zc - 0.17, 0.14), (zc - 0.03, 0.19), (zc + 0.03, 0.20)], "z", (0, 1.02, 0), seg=28)
        for a_ in (0.35, 0.35 + math.pi):
            c_, s2 = math.cos(a_), math.sin(a_)
            rs = [0.19, 0.45, 0.80, 1.05]
            ws = [0.10, 0.15, 0.13, 0.07]
            ring = []
            for r_, w_ in zip(rs, ws):
                for (tx, tz_) in ((-w_ / 2, -0.015), (w_ * 0.3, 0.02), (w_ / 2, 0.0), (w_ * 0.3, -0.012)):
                    tw = math.radians(28 - 18 * (r_ - 0.19) / 0.86)
                    ring.append((r_, tx * math.cos(tw), tz_ + tx * math.sin(tw)))
            P = np.zeros((len(rs), 5, 3))
            for i, r_ in enumerate(rs):
                pts = ring[i * 4:(i + 1) * 4]
                for j, (r2, tx, tzv) in enumerate(pts + [pts[0]]):
                    P[i, j] = (r2 * c_ - tx * s2, 1.02 + r2 * s2 + tx * c_, zc - 0.10 + tzv)
            m.grid("prop", P, closed=True, ref=np.array([(0, 1.02, zc - 0.1)] * len(rs)))
    m.cyl("engine_metal", (0.25, 0.82, -2.85), (0.45, 0.78, -2.1), 0.035, seg=8)     # exhaust
    m.cyl("engine_metal", (-0.25, 0.82, -2.85), (-0.45, 0.78, -2.1), 0.035, seg=8)
    # ---- landing gear: sprung main legs with wheel pants, steerable nose gear ----
    for sgn in (1, -1):
        m.cyl("gear_metal|gear", (sgn * 0.45, 0.93, -0.35), (sgn * 1.20, 0.34, -0.20), 0.045, seg=10)
        m.cyl("steel|gear", (sgn * 0.45, 0.93, -0.35), (sgn * 0.78, 0.60, -0.28), 0.06, seg=10)
        m.wheel("tyre|gear", "rim|gear", (sgn * 1.25, 0.31, -0.18), 0.31, 0.16)
        # wheel pant (streamlined fairing around the tyre, leaves the tyre tread visible below)
        m.revolve("paint_white|gear", [(-0.15, 0.0), (-0.12, 0.24), (0.0, 0.30), (0.12, 0.22), (0.22, 0.10), (0.30, 0.0)], "z", (sgn * 1.25, 0.42, -0.45), seg=20, scale=(0.55, 1.0))
        m.cyl("steel|gear", (sgn * 1.25, 0.31, -0.18), (sgn * 1.32, 0.31, -0.18), 0.03, seg=8)
    m.cyl("gear_metal|gear", (0, 1.00, -2.55), (0, 0.30, -2.62), 0.05, seg=10)
    m.cyl("steel|gear", (0, 0.55, -2.58), (0, 0.46, -2.58), 0.075, seg=10)
    m.cyl("steel|gear", (0, 0.50, -2.46), (0, 0.80, -2.30), 0.02, seg=6)
    m.wheel("tyre|gear", "rim|gear", (0, 0.27, -2.62), 0.27, 0.13)
    m.revolve("paint_white|gear", [(-0.14, 0.0), (-0.1, 0.17), (0.0, 0.21), (0.12, 0.14), (0.26, 0.0)], "z", (0, 0.36, -2.72), seg=16, scale=(0.5, 1.0))
    m.meta = dict(tip=[5.55, 2.47, 0.05], engines=[[0, 1.02, -3.6]], nose=[0, 1.1, -3.5], tail=[0, 2.75, 3.9], height=2.8, axis=1.3, len=L,
                  span=11.0, beacon_top=[0, 2.78, 2.6], beacon_bottom=[0, 0.9, 0.0])
    return m
