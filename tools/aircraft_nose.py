"""Airliner nose: tangent-ogive radome in paint colour, correctly placed 3-per-side cockpit windows (+ eyebrow / mask variants),
wipers, pitot / static / AoA / TAT probes and a visible cockpit interior.

All window outlines are given in *side-view* coordinates (s = metres aft of the nose tip, y = metres above the fuselage axis)
and are projected onto the skin: a cell of the nose grid is glass when its surface point (s, y) falls inside a pane polygon
(and outboard of the windscreen centre post), a rubber frame when it is within `mar` metres of one.  That way the glass sits on
the real double-curved skin (sloped windscreen above the cheek, side panes at the correct height) with no overlay geometry.
"""
import math
import numpy as np
from make_models import norm
from aircraft_skin import fus_grid, merge_sorted


def ogive_scale(z, Ln, R, tip_r=0.17):
    """Radius fraction of the nose at distance z from the tip: tangent ogive blended with an ellipse (rounded, never needle-like)."""
    if z >= Ln:
        return 1.0
    rho = (R * R + Ln * Ln) / (2 * R)
    og = (math.sqrt(max(rho * rho - (Ln - z) ** 2, 0.0)) + R - rho) / R
    el = math.sqrt(max(0.0, 1 - (1 - z / Ln) ** 2.0))
    return min(max(0.52 * og + 0.48 * el, 0.0), 1.0)


# ------------------------------------------------------------------------------------------------ pane layouts
def _rel(sf, ys, k, pts):
    return [(sf + a * k, ys + b * k) for (a, b) in pts]


def make_panes(style, sf, ys, k):
    """Returns list of dicts(view, poly, xmin, xmax, ymin, ymax, kind).  view 'side' polygons are in (s, y), view 'top' in (s, x)."""
    P = []
    st = style
    if st in ("a320", "e190", "md11", "b777", "a380", "b747", "a350"):
        # two raked front panes (top-view outline), side pane, sliding window
        P.append(dict(kind="front", view="top", poly=[(sf, 0.045), (sf + 0.42 * k, 0.99 * k), (sf + 1.50 * k, 1.03 * k), (sf + 1.12 * k, 0.045)]))
        P.append(dict(kind="side", view="side", poly=_rel(sf, ys, k, [(1.56, -0.14), (2.30, -0.14), (2.30, 0.50), (1.56, 0.84)])))
        P.append(dict(kind="slide", view="side", poly=_rel(sf, ys, k, [(2.42, -0.14), (3.44, -0.14), (3.44, 0.40), (2.42, 0.50)])))
    elif st == "b737":
        # tall, nearly rectangular front panes; narrow side pane; small rear window; eyebrow windows above
        P.append(dict(kind="front", view="side", xmin=0.045, xmax=0.95 * k, poly=_rel(sf, ys, k, [(0.0, -0.02), (1.20, 0.06), (1.34, 1.00), (0.52, 1.00)])))
        P.append(dict(kind="side", view="side", poly=_rel(sf, ys, k, [(1.46, -0.10), (2.16, -0.10), (2.16, 0.46), (1.46, 0.84)])))
        P.append(dict(kind="slide", view="side", poly=_rel(sf, ys, k, [(2.28, -0.10), (3.20, -0.10), (3.20, 0.40), (2.28, 0.48)])))
        P.append(dict(kind="eyebrow", view="side", xmin=0.50 * k, xmax=1.12 * k, poly=_rel(sf, ys, k, [(0.78, 1.10), (1.62, 1.10), (1.50, 1.36), (0.98, 1.36)])))
    elif st == "b787":
        # very large swept front panes with a pointed outer top corner ("cat-eye"), slim side pane, sliding window
        P.append(dict(kind="front", view="top", poly=[(sf, 0.045), (sf + 0.50 * k, 1.02 * k), (sf + 1.70 * k, 1.04 * k), (sf + 1.30 * k, 0.045)]))
        P.append(dict(kind="side", view="side", poly=_rel(sf, ys, k, [(1.80, -0.14), (2.46, -0.14), (2.46, 0.46), (1.80, 0.90)])))
        P.append(dict(kind="slide", view="side", poly=_rel(sf, ys, k, [(2.58, -0.14), (3.50, -0.14), (3.50, 0.38), (2.58, 0.48)])))
    return P


COCKPIT = {
    # nose = ogive length, sf/ys = front-bottom corner of the windscreen, k = window scale, radome = radome joint (m from tip)
    "A320": dict(style="a320", sf=3.05, ys=0.80, k=1.0, radome=1.65, mar=0.032),
    "B737": dict(style="b737", sf=2.85, ys=0.76, k=0.98, radome=1.75, mar=0.032),
    "B777": dict(style="b777", sf=4.70, ys=1.30, k=1.32, radome=2.45, mar=0.034),
    "B787": dict(style="b787", sf=4.45, ys=1.26, k=1.36, radome=2.30, mar=0.040),
    "A350": dict(style="a350", sf=4.60, ys=1.25, k=1.30, radome=2.40, mar=0.034, mask=0.13),
    "A380": dict(style="a380", sf=5.00, ys=2.05, k=1.30, radome=2.80, mar=0.034),
    "B747F": dict(style="b747", sf=5.40, ys=2.15, k=1.28, radome=2.70, mar=0.034),
    "MD11F": dict(style="md11", sf=4.30, ys=1.30, k=1.28, radome=2.20, mar=0.034),
    "E190": dict(style="e190", sf=2.62, ys=0.64, k=0.80, radome=1.45, mar=0.028),
}


def zone_end(name):
    c = COCKPIT[name]
    return c["sf"] + 3.35 * c["k"] + 0.22


class Cockpit:
    def __init__(self, name, fus, S):
        self.name = name
        self.fus = fus
        self.c = COCKPIT[name]
        self.k = self.c["k"]
        self.panes = make_panes(self.c["style"], self.c["sf"], self.c["ys"], self.k)
        self.mar = self.c["mar"]
        self.mask = self.c.get("mask", 0.0)
        self.s_end = zone_end(name)
        self.s_start = self.c["sf"] - 0.12 - self.mask

    # -------- geometry helpers
    @staticmethod
    def _dist_poly(px, py, poly):
        """Signed distance (negative inside) of point to polygon in the (s, y) plane."""
        n = len(poly)
        inside = False
        dmin = 1e9
        for i in range(n):
            ax, ay = poly[i]
            bx, by = poly[(i + 1) % n]
            if (ay > py) != (by > py):
                if px < (bx - ax) * (py - ay) / (by - ay) + ax:
                    inside = not inside
            vx, vy = bx - ax, by - ay
            wx, wy = px - ax, py - ay
            t = max(0.0, min(1.0, (wx * vx + wy * vy) / (vx * vx + vy * vy + 1e-12)))
            dx, dy = wx - t * vx, wy - t * vy
            d = dx * dx + dy * dy
            if d < dmin:
                dmin = d
        d = math.sqrt(dmin)
        return -d if inside else d

    def classify(self, tc, thc):
        fus = self.fus
        L = fus.L
        a = thc if thc <= math.pi else 2 * math.pi - thc
        s = tc * L
        if s < self.c["radome"] - 0.004:
            return "livery_body"
        if abs(s - self.c["radome"]) <= 0.0045:
            return "panel_line"
        if s > self.s_end + 0.01:
            return "livery_body"
        p = fus.point(tc, a)
        x = p[0]
        y = p[1] - fus.cy(tc)
        best = "livery_body"
        mar = self.mar
        for pn in self.panes:
            u, v = (s, x) if pn["view"] == "top" else (s, y)
            d = self._dist_poly(u, v, pn["poly"])
            xmin, xmax = pn.get("xmin", 0.0), pn.get("xmax", 9.0)
            ymin, ymax = pn.get("ymin", 0.6 if pn["view"] == "top" else -9.0), pn.get("ymax", 99.0)
            inside = d <= 0.0 and xmin <= x <= xmax and ymin <= y <= ymax
            if inside:
                # keep a frame ring inside the x/y limits too
                if x - xmin < mar and xmin > 0.0 or xmax - x < mar or (y - ymin < mar and ymin > 0.5) or (ymax - y < mar and ymax < 99):
                    best = "rubber_seal"
                    continue
                if d > -mar:
                    best = "rubber_seal"
                    continue
                return "glass"
            if self.mask > 0 and best == "livery_body" and d <= mar + self.mask and xmin - mar - self.mask <= x <= xmax + mar + self.mask:
                best = "paint_black"
        return best

    # -------- skin
    def build_skin(self, m, ne_c):
        """Nose grid from the tip to ne_c (station fraction) incl. radome, windscreen, side windows."""
        fus = self.fus
        L = fus.L
        twopi = 2 * math.pi
        R = fus.W / 2
        zs0, zs1 = self.s_start, self.s_end
        step_f = 0.035
        step_c = 0.14
        rows = [0.0004, self.c["radome"] / L - 0.0045 / L, self.c["radome"] / L + 0.0045 / L, ne_c]
        rows += list(np.arange(0.0004, zs0 / L, step_c / L)) + list(np.arange(zs0 / L, zs1 / L, step_f / L)) + list(np.arange(zs1 / L, ne_c, step_c / L))
        rows = merge_sorted([x for x in rows if 0.0004 <= x <= ne_c], 1e-5)
        a_f1 = math.radians(92.0)
        dth = max(math.radians(0.55), 0.036 / R)
        fine = np.linspace(0.0, a_f1, int(a_f1 / dth) + 1)
        coarse = np.linspace(a_f1, twopi - a_f1, max(8, int((twopi - 2 * a_f1) / math.radians(7))))
        bands = [fine, coarse, twopi - fine[::-1]]
        for cols in bands:
            fus_grid(m, fus, rows, cols, self.classify, refine=3)
        # lightning-diverter strips on the radome (thin metal ridges)
        for deg in (0, 90, 180, 270):
            a = math.radians(deg)
            p0, p1 = fus.point(0.0008, a), fus.point(self.c["radome"] / L * 0.97, a)
            m.cyl("engine_metal", p0, p1, 0.006, seg=5)

    # -------- surface points
    def surf(self, s, y, side=1, off=0.0):
        """Point on the skin at s metres from the tip and y metres above the axis (side +1 = right / +x)."""
        fus = self.fus
        L = fus.L
        t = s / L
        lo, hi = 0.0, math.pi
        for _ in range(40):
            mid = 0.5 * (lo + hi)
            yy = fus.point(t, mid)[1] - fus.cy(t)
            if yy > y:
                lo = mid
            else:
                hi = mid
        th = 0.5 * (lo + hi)
        return fus.point(t, th if side > 0 else 2 * math.pi - th, off)

    # -------- details
    def build_details(self, m, S):
        fus = self.fus
        L, R = fus.L, fus.W / 2
        sf, ys, k = self.c["sf"], self.c["ys"], self.k
        ah = fus.axis_h
        for side in (1, -1):
            # wipers: pivot below the lower edge of the front pane, blade resting at the inboard edge
            pv = self.surf(sf + 0.82 * k, ys + 0.10 * k, side, 0.02)
            bl = self.surf(sf + 0.70 * k, ys + 0.70 * k, side, 0.025)
            arm = self.surf(sf + 0.76 * k, ys + 0.42 * k, side, 0.028)
            m.cyl("engine_dark", pv, arm, 0.006, seg=6)
            m.cyl("engine_dark", arm, bl, 0.013, seg=6)
            m.cyl("engine_metal", pv, pv + (pv - arm) * 0.05, 0.018, seg=8)
            # pitot x3, static ports, AoA vanes, TAT below the windscreen on the cheek
            for j, (ds, dy) in enumerate(((-0.55, 0.22), (-0.55, 0.02), (-0.55, -0.18))):
                pp = self.surf(sf + ds * k, ys + dy * k - 0.10, side, 0.006)
                m.cyl("chrome_hd", pp, pp + np.array([0, 0, -0.26]), 0.010, seg=8)
                m.cyl("chrome_hd", pp, pp + np.array([side * 0.03, 0, 0]), 0.007, seg=6)
            pa = self.surf(sf - 0.05 * k, ys - 0.28 * k, side, 0.008)
            m.box("engine_dark", pa, (0.014, 0.10, 0.13))
            m.box("engine_metal", pa + np.array([side * 0.02, 0.0, -0.035]), (0.022, 0.05, 0.13))
            for j, (ds, dy) in enumerate(((0.35, -0.42), (0.55, -0.46))):
                pp = self.surf(sf + ds * k, ys + dy * k, side, 0.004)
                m.box("panel_line", pp, (0.012, 0.06, 0.06))
        tat = self.surf(sf - 0.55 * k, ys + 0.42 * k, 1, 0.004)
        m.cyl("engine_metal", tat, tat + np.array([0.0, 0.07, -0.02]), 0.016, seg=6)
        # cockpit interior behind the glass: glareshield, instrument panel, 2 seats, centre pedestal, overhead
        sz = lambda s_: -L / 2 + s_
        gs = sf + 0.50 * k
        m.box("seat_dark", (0, ah + ys - 0.02 * k, sz(gs + 0.30)), (fus.W * 0.40, 0.09, 0.62))
        m.box("panel_glow", (0, ah + ys - 0.28 * k, sz(gs + 0.58)), (fus.W * 0.38, 0.40 * k, 0.05))
        m.box("seat_dark", (0, ah + ys - 0.52 * k, sz(gs + 0.95)), (0.34, 0.5, 0.5))
        for sx in (-0.52 * k, 0.52 * k):
            sb = gs + 1.60 * k
            m.box("seat_dark", (sx, ah + ys - 0.78 * k, sz(sb)), (0.46, 0.10, 0.50))
            m.box("seat_dark", (sx, ah + ys - 0.45 * k, sz(sb + 0.30)), (0.46, 0.62, 0.12))
            m.box("seat_dark", (sx, ah + ys - 0.15 * k, sz(sb + 0.31)), (0.28, 0.20, 0.10))
        m.box("seat_dark", (0, ah + ys + 0.55 * k, sz(gs + 1.5 * k)), (0.9, 0.16, 1.1))
        m.box("seat_dark", (0, ah + ys - 1.05 * k, sz(gs + 1.4 * k)), (fus.W * 0.6, 0.1, 3.0))
