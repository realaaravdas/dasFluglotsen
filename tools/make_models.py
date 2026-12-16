#!/usr/bin/env python3
"""Procedural-but-authored 3D asset generator for dasFluglotsen.

Writes real glTF binaries (.glb, openable in Blender) to assets/models/ plus assets/models/models.json
(sidecar with light/engine anchor points). The game loads these files at runtime; no geometry for
aircraft or ground vehicles is hard-coded in Rust any more.

Conventions: metres, +Y up, aircraft/vehicle nose or front points to -Z, origin on the ground (y=0),
x/z origin at the centre of the length.  Material names carry meaning for the engine:
    livery_body / livery_tail / livery_trim  -> tinted with the airline colours (pattern texture layers)
    "<name>|gear"                            -> part belongs to the landing gear (hidden when retracted)
Usage: python3 tools/make_models.py
"""
import contextlib, json, math, os, struct, sys
import numpy as np

OUT = os.environ.get("DFL_MODELS_OUT") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "models")

# name -> (rgba, roughness, metallic, emissive rgb)
MATS = {
    "livery_body": ((1, 1, 1, 1), 0.22, 0.35, (0, 0, 0)),
    "livery_tail": ((1, 1, 1, 1), 0.26, 0.30, (0, 0, 0)),
    "livery_trim": ((0.9, 0.9, 0.9, 1), 0.30, 0.40, (0, 0, 0)),
    "wing": ((0.80, 0.82, 0.85, 1), 0.34, 0.45, (0, 0, 0)),
    "wing_dark": ((0.30, 0.32, 0.35, 1), 0.55, 0.30, (0, 0, 0)),
    "nacelle": ((0.88, 0.89, 0.91, 1), 0.28, 0.55, (0, 0, 0)),
    "engine_dark": ((0.04, 0.045, 0.05, 1), 0.55, 0.60, (0, 0, 0)),
    "engine_metal": ((0.62, 0.64, 0.68, 1), 0.30, 0.90, (0, 0, 0)),
    "glass": ((0.015, 0.03, 0.05, 1), 0.04, 0.85, (0, 0, 0)),
    "door": ((0.74, 0.75, 0.77, 1), 0.45, 0.30, (0, 0, 0)),
    "tyre": ((0.025, 0.025, 0.028, 1), 0.92, 0.0, (0, 0, 0)),
    "gear_metal": ((0.70, 0.72, 0.75, 1), 0.32, 0.88, (0, 0, 0)),
    "hub": ((0.55, 0.56, 0.60, 1), 0.35, 0.85, (0, 0, 0)),
    "belly": ((0.55, 0.57, 0.60, 1), 0.55, 0.40, (0, 0, 0)),
    "prop": ((0.06, 0.06, 0.07, 1), 0.5, 0.2, (0, 0, 0)),
    # vehicles
    "paint_yellow": ((0.96, 0.74, 0.08, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_white": ((0.93, 0.94, 0.95, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_blue": ((0.12, 0.38, 0.74, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_red": ((0.80, 0.08, 0.07, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_orange": ((0.95, 0.42, 0.08, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_green": ((0.14, 0.52, 0.36, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_grey": ((0.46, 0.48, 0.52, 1), 0.55, 0.30, (0, 0, 0)),
    "steel": ((0.62, 0.64, 0.68, 1), 0.40, 0.85, (0, 0, 0)),
    "dark_plastic": ((0.06, 0.065, 0.07, 1), 0.7, 0.05, (0, 0, 0)),
    "belt_rubber": ((0.035, 0.035, 0.04, 1), 0.85, 0.0, (0, 0, 0)),
    "beacon_amber": ((1.0, 0.55, 0.05, 1), 0.2, 0.0, (0.9, 0.35, 0.02)),
    "light_white": ((1, 1, 0.95, 1), 0.2, 0.0, (0.8, 0.8, 0.7)),
    "light_red": ((0.9, 0.05, 0.05, 1), 0.2, 0.0, (0.6, 0.03, 0.03)),
    "light_green": ((0.05, 0.9, 0.25, 1), 0.2, 0.0, (0.03, 0.6, 0.12)),
    "flap_track": ((0.62, 0.64, 0.68, 1), 0.4, 0.5, (0, 0, 0)),
    "rubber_seal": ((0.02, 0.02, 0.02, 1), 0.9, 0.0, (0, 0, 0)),
    "seat_fabric": ((0.12, 0.13, 0.15, 1), 0.9, 0.0, (0, 0, 0)),
    "skin": ((0.80, 0.60, 0.48, 1), 0.7, 0.0, (0, 0, 0)),
    "hivis": ((0.95, 0.80, 0.08, 1), 0.7, 0.0, (0, 0, 0)),
    "trousers": ((0.10, 0.12, 0.20, 1), 0.8, 0.0, (0, 0, 0)),
    "suitcase_a": ((0.08, 0.09, 0.11, 1), 0.6, 0.05, (0, 0, 0)),
    "suitcase_b": ((0.60, 0.10, 0.09, 1), 0.6, 0.05, (0, 0, 0)),
    "suitcase_c": ((0.15, 0.25, 0.48, 1), 0.6, 0.05, (0, 0, 0)),
    # road vehicles: several body colours so ambient traffic can vary (game may tint paint_car_*)
    "panel_line": ((0.30, 0.32, 0.36, 1), 0.7, 0.2, (0, 0, 0)),
    "car_paint": ((0.9, 0.9, 0.9, 1), 0.28, 0.45, (0, 0, 0)),   # tinted per vehicle at runtime (livery path)
    "paint_car_a": ((0.72, 0.74, 0.78, 1), 0.28, 0.45, (0, 0, 0)),   # silver
    "paint_car_b": ((0.07, 0.08, 0.10, 1), 0.25, 0.40, (0, 0, 0)),   # black
    "paint_car_c": ((0.62, 0.07, 0.08, 1), 0.28, 0.35, (0, 0, 0)),   # red
    "paint_car_d": ((0.10, 0.20, 0.45, 1), 0.28, 0.35, (0, 0, 0)),   # blue
    "paint_car_e": ((0.90, 0.91, 0.90, 1), 0.30, 0.25, (0, 0, 0)),   # white
    "paint_car_f": ((0.22, 0.34, 0.26, 1), 0.30, 0.30, (0, 0, 0)),   # green
    "paint_black": ((0.03, 0.03, 0.035, 1), 0.45, 0.20, (0, 0, 0)),
    "chrome": ((0.85, 0.86, 0.88, 1), 0.12, 1.0, (0, 0, 0)),
    "plate": ((0.92, 0.92, 0.88, 1), 0.5, 0.0, (0, 0, 0)),
    "light_head": ((1, 1, 0.92, 1), 0.1, 0.0, (0.85, 0.85, 0.75)),
    "light_tail": ((0.75, 0.03, 0.03, 1), 0.15, 0.0, (0.55, 0.02, 0.02)),
    "light_amber": ((1.0, 0.6, 0.1, 1), 0.2, 0.0, (0.7, 0.3, 0.02)),
    "reflective": ((0.78, 0.80, 0.82, 1), 0.25, 0.7, (0.0, 0.0, 0.0)),
    "helmet": ((0.96, 0.96, 0.94, 1), 0.4, 0.05, (0, 0, 0)),
    "boots": ((0.04, 0.04, 0.045, 1), 0.8, 0.0, (0, 0, 0)),
    "hivis_orange": ((0.98, 0.42, 0.05, 1), 0.7, 0.0, (0, 0, 0)),
    "paint_navy": ((0.06, 0.10, 0.22, 1), 0.34, 0.25, (0, 0, 0)),
    "paint_lime": ((0.62, 0.78, 0.10, 1), 0.34, 0.25, (0, 0, 0)),
    "alu": ((0.80, 0.82, 0.85, 1), 0.38, 0.85, (0, 0, 0)),
    "mesh_dark": ((0.10, 0.10, 0.11, 1), 0.8, 0.3, (0, 0, 0)),
}


def norm(v):
    v = np.asarray(v, dtype=np.float64)
    n = np.linalg.norm(v, axis=-1, keepdims=True)
    return v / np.maximum(n, 1e-12)


class Model:
    def __init__(self, name):
        self.name = name
        self.prims = {}  # material -> dict(P,N,UV,I)
        self.groups = {}  # name -> (info, prims)  animated parts, each its own glTF node
        self.meta = {}

    @contextlib.contextmanager
    def group(self, name, ch, pivot, axis=(1, 0, 0), k=1.0):
        """Geometry added inside belongs to an animated part. The engine rotates it about `pivot` around `axis`
        by  k * channel_value  (channels: gear, gdoor, flap, slat, roll, pitch, yaw, spoiler, spin)."""
        g = self.groups.get(name)
        if g is None:
            g = (dict(ch=ch, pivot=[float(x) for x in pivot], axis=[float(x) for x in norm(axis)], k=float(k)), {})
            self.groups[name] = g
        saved = self.prims
        self.prims = g[1]
        try:
            yield
        finally:
            self.prims = saved

    @contextlib.contextmanager
    def chain(self, name, links):
        """Articulated part: `links` = [(channel, k, pivot, axis), ...] outermost first. The node name carries all of them
        joined by '+' and the engine composes the rotations parent->child (torso -> shoulder -> elbow ...)."""
        infos = [dict(ch=c, k=float(k), pivot=[float(x) for x in p], axis=[float(x) for x in norm(a)]) for (c, k, p, a) in links]
        g = self.groups.get(name)
        if g is None:
            g = (infos, {})
            self.groups[name] = g
        saved = self.prims
        self.prims = g[1]
        try:
            yield
        finally:
            self.prims = saved

    def _p(self, mat):
        base = mat.split("|")[0]
        assert base in MATS, mat
        return self.prims.setdefault(mat, dict(P=[], N=[], UV=[], I=[]))

    def add_tris(self, mat, P, N, UV, I):
        d = self._p(mat)
        off = sum(len(x) for x in d["P"])
        P = np.asarray(P, np.float32)
        N = np.asarray(N, np.float32)
        t = np.asarray(I, np.uint32).reshape(-1, 3).copy()
        e = np.cross(P[t[:, 1]] - P[t[:, 0]], P[t[:, 2]] - P[t[:, 0]])
        bad = np.einsum("ij,ij->i", e, N[t[:, 0]] + N[t[:, 1]] + N[t[:, 2]]) < 0
        t[bad] = t[bad][:, [0, 2, 1]]
        ok = np.linalg.norm(e, axis=1) > 1e-14
        t = t[ok]
        d["P"].append(P)
        d["N"].append(N)
        d["UV"].append(np.asarray(UV, np.float32))
        d["I"].append(t.reshape(-1) + off)

    # ---- grid surface (ni stations x nj around). closed => last column duplicates first
    def grid(self, mat, P, UV=None, closed=False, ref=None, flip=False):
        P = np.asarray(P, np.float64)
        ni, nj = P.shape[:2]
        if UV is None:
            UV = np.zeros((ni, nj, 2))
            UV[:, :, 0] = np.linspace(0, 1, ni)[:, None]
            UV[:, :, 1] = np.linspace(0, 1, nj)[None, :]
        core = P[:, : nj - 1] if closed else P
        di = np.gradient(core, axis=0)
        if closed:
            dj = np.roll(core, -1, axis=1) - np.roll(core, 1, axis=1)
        else:
            dj = np.gradient(core, axis=1)
        n = np.cross(di, dj)
        ln = np.linalg.norm(n, axis=-1)
        # degenerate rows (poles): borrow from nearest healthy row
        good = [i for i in range(ni) if not np.all(ln[i] < 1e-9)]
        if good:
            for i in range(ni):
                if np.all(ln[i] < 1e-9):
                    j = min(good, key=lambda g: abs(g - i))
                    n[i] = n[j]
        n = norm(n)
        if ref is not None:
            ref = np.asarray(ref, np.float64)
            out = np.einsum("ijk,ijk->", n, core - ref[:, None, :])
            if out < 0:
                n = -n
        if flip:
            n = -n
        if closed:
            n = np.concatenate([n, n[:, :1]], axis=1)
        # triangles
        idx = []
        for i in range(ni - 1):
            for j in range(nj - 1):
                a, b, c, d = i * nj + j, (i + 1) * nj + j, (i + 1) * nj + j + 1, i * nj + j + 1
                idx += [(a, b, c), (a, c, d)]
        idx = np.array(idx, np.uint32)
        Pf = P.reshape(-1, 3)
        Nf = n.reshape(-1, 3)
        # fix winding against normals
        t = idx.reshape(-1, 3)
        e = np.cross(Pf[t[:, 1]] - Pf[t[:, 0]], Pf[t[:, 2]] - Pf[t[:, 0]])
        bad = np.einsum("ij,ij->i", e, Nf[t[:, 0]] + Nf[t[:, 1]] + Nf[t[:, 2]]) < 0
        t[bad] = t[bad][:, [0, 2, 1]]
        keep = np.linalg.norm(e, axis=1) > 1e-14
        self.add_tris(mat, Pf, Nf, np.asarray(UV).reshape(-1, 2), t[keep].reshape(-1))

    def poly_flat(self, mat, pts3, normal):
        """Convex or simple planar polygon fan with a fixed normal."""
        pts3 = np.asarray(pts3, np.float64)
        n = len(pts3)
        N = np.tile(norm(normal), (n, 1))
        idx = []
        for k in range(1, n - 1):
            idx.append((0, k, k + 1))
        idx = np.array(idx, np.uint32)
        e = np.cross(pts3[idx[:, 1]] - pts3[idx[:, 0]], pts3[idx[:, 2]] - pts3[idx[:, 0]])
        bad = e @ norm(normal) < 0
        idx[bad] = idx[bad][:, [0, 2, 1]]
        self.add_tris(mat, pts3, N, np.zeros((n, 2)), idx.reshape(-1))

    def quad(self, mat, a, b, c, d, n=None):
        a, b, c, d = [np.asarray(x, np.float64) for x in (a, b, c, d)]
        if n is None:
            n = np.cross(b - a, c - a)
        self.poly_flat(mat, [a, b, c, d], n)

    # ---- revolve a profile [(axial, radius)...] about an axis ('x','y','z') through centre c
    def revolve(self, mat, profile, axis="z", c=(0, 0, 0), seg=28, rot0=0.0, scale=(1, 1)):
        prof = np.asarray(profile, np.float64)
        ni = len(prof)
        th = rot0 + np.linspace(0, 2 * math.pi, seg + 1)
        P = np.zeros((ni, seg + 1, 3))
        for i, (a, r) in enumerate(prof):
            ct, st = np.cos(th) * r * scale[0], np.sin(th) * r * scale[1]
            if axis == "z":
                P[i] = np.stack([c[0] + ct, c[1] + st, np.full_like(th, c[2] + a)], -1)
            elif axis == "x":
                P[i] = np.stack([np.full_like(th, c[0] + a), c[1] + ct, c[2] + st], -1)
            else:
                P[i] = np.stack([c[0] + ct, np.full_like(th, c[1] + a), c[2] + st], -1)
        refc = np.zeros((ni, 3))
        for i, (a, r) in enumerate(prof):
            refc[i] = {"z": (c[0], c[1], c[2] + a), "x": (c[0] + a, c[1], c[2]), "y": (c[0], c[1] + a, c[2])}[axis]
        UV = np.zeros((ni, seg + 1, 2))
        UV[:, :, 0] = np.linspace(0, 1, ni)[:, None]
        UV[:, :, 1] = np.linspace(0, 1, seg + 1)[None, :]
        self.grid(mat, P, UV, closed=True, ref=refc)

    # ---- extrude a (z,y) side-profile polygon across x in [x0,x1]; walls smooth unless sharper than crease deg
    def prism(self, mat, poly, x0, x1, crease=38.0, caps=True):
        poly = np.asarray(poly, np.float64)
        if signed_area(poly) < 0:
            poly = poly[::-1]
        n = len(poly)
        en = []
        for k in range(n):
            a, b = poly[k], poly[(k + 1) % n]
            d = b - a
            nn = norm(np.array([d[1], -d[0]]))  # outward for CCW (z,y)
            en.append(nn)
        cs = math.cos(math.radians(crease))
        for k in range(n):
            a, b = poly[k], poly[(k + 1) % n]
            if np.linalg.norm(b - a) < 1e-9:
                continue
            e0, e1 = en[k], en[(k + 1) % n]
            ep = en[k - 1]
            na = norm(e0 + ep) if np.dot(e0, ep) > cs else e0
            nb = norm(e0 + e1) if np.dot(e0, e1) > cs else e0
            P = [(x0, a[1], a[0]), (x1, a[1], a[0]), (x1, b[1], b[0]), (x0, b[1], b[0])]
            N = [(0, na[1], na[0]), (0, na[1], na[0]), (0, nb[1], nb[0]), (0, nb[1], nb[0])]
            UV = [(0, 0), (1, 0), (1, 1), (0, 1)]
            self.add_tris(mat, P, N, UV, [0, 1, 2, 0, 2, 3])
        if caps:
            tri = ear_clip(poly)
            for xx, sgn in ((x1, 1.0), (x0, -1.0)):
                P = [(xx, p[1], p[0]) for p in poly]
                N = [(sgn, 0, 0)] * n
                I = []
                for (i, j, k) in tri:
                    I += [i, j, k] if sgn > 0 else [i, k, j]
                self.add_tris(mat, P, N, np.zeros((n, 2)), I)

    def box(self, mat, c, s, rot=0.0):
        """Axis-aligned (optionally y-rotated) box centred at c with size s=(x,y,z)."""
        hx, hy, hz = s[0] / 2, s[1] / 2, s[2] / 2
        cr, sr = math.cos(rot), math.sin(rot)
        def tp(x, y, z):
            return (c[0] + x * cr + z * sr, c[1] + y, c[2] - x * sr + z * cr)
        faces = [
            ((-hx, -hy, hz), (hx, -hy, hz), (hx, hy, hz), (-hx, hy, hz), (0, 0, 1)),
            ((hx, -hy, -hz), (-hx, -hy, -hz), (-hx, hy, -hz), (hx, hy, -hz), (0, 0, -1)),
            ((hx, -hy, hz), (hx, -hy, -hz), (hx, hy, -hz), (hx, hy, hz), (1, 0, 0)),
            ((-hx, -hy, -hz), (-hx, -hy, hz), (-hx, hy, hz), (-hx, hy, -hz), (-1, 0, 0)),
            ((-hx, hy, hz), (hx, hy, hz), (hx, hy, -hz), (-hx, hy, -hz), (0, 1, 0)),
            ((-hx, -hy, -hz), (hx, -hy, -hz), (hx, -hy, hz), (-hx, -hy, hz), (0, -1, 0)),
        ]
        for a, b, cc, d, nrm in faces:
            P = [tp(*a), tp(*b), tp(*cc), tp(*d)]
            nn = np.array(tp(*nrm)) - np.array(tp(0, 0, 0))
            self.add_tris(mat, P, [nn] * 4, [(0, 0), (1, 0), (1, 1), (0, 1)], [0, 1, 2, 0, 2, 3])

    def rbox(self, mat, c, s, r=0.12, rot=0.0):
        """Box with rounded side-profile (z,y) corners."""
        hz, hy = s[2] / 2, s[1] / 2
        r = min(r, hz * 0.9, hy * 0.9)
        pts = []
        for (cz, cy, a0) in ((hz - r, hy - r, 0), (-hz + r, hy - r, 90), (-hz + r, -hy + r, 180), (hz - r, -hy + r, 270)):
            for k in range(5):
                a = math.radians(a0 + k * 22.5)
                pts.append((cz + r * math.cos(a), cy + r * math.sin(a)))
        poly = [(c[2] + p[0], c[1] + p[1]) for p in pts]
        self.prism(mat, poly, c[0] - s[0] / 2, c[0] + s[0] / 2)

    def wheel(self, tyre_mat, hub_mat, c, radius, width, axis="x"):
        r = radius
        prof = [(-width / 2, r * 0.62), (-width * 0.47, r * 0.93), (-width * 0.32, r), (width * 0.32, r),
                (width * 0.47, r * 0.93), (width / 2, r * 0.62)]
        self.revolve(tyre_mat, prof, axis, c, seg=20)
        hubp = [(-width * 0.52, 0.001), (-width * 0.52, r * 0.55), (width * 0.52, r * 0.55), (width * 0.52, 0.001)]
        self.revolve(hub_mat, hubp, axis, c, seg=14)

    def cyl(self, mat, p0, p1, r, seg=14, cap=True):
        p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
        d = p1 - p0
        L = np.linalg.norm(d)
        a = norm(d)
        u = norm(np.cross(a, [0, 1, 0] if abs(a[1]) < 0.9 else [1, 0, 0]))
        v = np.cross(a, u)
        th = np.linspace(0, 2 * math.pi, seg + 1)
        P = np.zeros((2 if not cap else 4, seg + 1, 3))
        ring = lambda t: (np.outer(np.cos(th), u) + np.outer(np.sin(th), v)) * r
        if cap:
            P[0] = p0
            P[1] = p0 + ring(0)
            P[2] = p1 + ring(0)
            P[3] = p1
        else:
            P[0] = p0 + ring(0)
            P[1] = p1 + ring(0)
        ref = np.array([p0 if i in (0, 1) else p1 for i in range(len(P))]) if cap else np.array([p0, p1])
        ref = np.array([p0, p0, p1, p1]) if cap else ref
        self.grid(mat, P, closed=True, ref=ref)

    # ---------------------------------------------------------------------------------------------
    # material -> texture family embedded in the .glb (see tools/texgen.py); UVs of these are regenerated by triplanar projection
    TEXMAP = {
        "wing": ("alu_panel", 1.0), "wing_dark": ("alu_panel", 1.0), "nacelle": ("alu_panel", 1.2), "door": ("alu_panel", 1.0),
        "belly": ("alu_panel", 1.0), "flap_track": ("alu_panel", 0.8), "alu": ("alu_panel", 1.0),
        "steel": ("steel_rust", 0.8), "gear_metal": ("steel_rust", 0.6), "hub": ("steel_rust", 0.6), "rim": ("steel_rust", 0.6),
        "engine_metal": ("steel_rust", 0.5), "reflective": ("steel_rust", 0.8),
        "dark_plastic": ("rubber", 0.5), "belt_rubber": ("rubber", 0.5), "rubber_seal": ("rubber", 0.4), "boot": ("rubber", 0.5), "hose": ("rubber", 0.4),
        "paint_yellow": ("paint_veh", 1.0), "paint_white": ("paint_veh", 1.0), "paint_blue": ("paint_veh", 1.0), "paint_red": ("paint_veh", 1.0),
        "paint_orange": ("paint_veh", 1.0), "paint_green": ("paint_veh", 1.0), "paint_grey": ("paint_veh", 1.0), "paint_navy": ("paint_veh", 1.0),
        "paint_lime": ("paint_veh", 1.0), "car_paint": ("paint_veh", 1.0), "paint_black": ("paint_veh", 1.0),
        "paint_car_a": ("paint_veh", 1.0), "paint_car_b": ("paint_veh", 1.0), "paint_car_c": ("paint_veh", 1.0), "paint_car_d": ("paint_veh", 1.0),
        "paint_car_e": ("paint_veh", 1.0), "paint_car_f": ("paint_veh", 1.0),
    }
    # control-tower cab: interior material -> interior texture family (overrides the aircraft / vehicle mapping above for tower_* models)
    TEXMAP_TOWER = {
        "carpet_a": ("carpet", 1.0), "carpet_b": ("carpet", 1.0), "carpet_c": ("carpet", 1.0), "carpet_d": ("carpet", 1.0),
        "carpet_e": ("carpet", 1.0), "carpet_worn": ("carpet", 1.0), "floor_dark": ("rubber", 1.0),
        "wall_paint": ("paint_wall", 1.0), "cream": ("paint_wall", 1.0), "wall_panel": ("laminate", 1.0),
        "ceil_tile": ("ceiling", 1.0), "ceil_grid": ("brushed", 1.0),
        "console_top": ("worktop", 1.0), "console_body": ("laminate", 1.0), "console_kick": ("plastic", 1.0),
        "trim_dark": ("brushed", 1.0), "mullion": ("brushed", 1.0), "alu": ("brushed", 1.0), "steel": ("brushed", 1.0),
        "rack_plate": ("brushed", 1.0), "rack_body": ("plastic", 1.0), "monitor_shell": ("plastic", 1.0),
        "bezel": ("plastic", 1.0), "keyboard": ("plastic", 1.0), "keycap": ("plastic", 1.0), "chair_plastic": ("plastic", 1.0),
        "chair_mesh": ("fabric", 1.0), "chair_seat": ("fabric", 1.0),
        "wood_walnut": ("wood", 1.0), "granite": ("granite", 1.0), "door_steel": ("paint_wall", 1.0),
        "leaf_a": ("leaf", 1.0), "leaf_b": ("leaf", 1.0),
    }
    PAINT_AIR_MATS = ("livery_tail", "livery_trim", "radome", "spinner_white")
    FUSELAGE_MATS = ("livery_body",)   # keep the engine's UVs (t, theta/2pi); fuselage atlas embedded when meta has len

    @staticmethod
    def _triplanar(P, N, scale):
        ax = np.argmax(np.abs(N), axis=1)
        UV = np.zeros((len(P), 2), np.float32)
        for a, (i, j) in enumerate(((1, 2), (0, 2), (0, 1))):     # |nx| -> (y,z), |ny| -> (x,z), |nz| -> (x,y)
            m = ax == a
            UV[m, 0] = P[m, i] / scale
            UV[m, 1] = P[m, j] / scale
        return UV

    def write_glb(self, path):
        mats, meshes, nodes, bufs = [], [], [], []
        views, accs = [], []
        offset = 0
        images, textures, tex_ids = [], [], {}
        use_tex = os.environ.get("DFL_NO_TEX") is None
        is_air = "len" in self.meta and "span" in self.meta

        def add_blob(raw):
            nonlocal offset
            pad = (-len(raw)) % 4
            views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(raw)})
            bufs.append(raw + b"\0" * pad)
            offset += len(raw) + pad
            return len(views) - 1

        def tex_index(key, kind, data, mime):
            # image names are global keys for the engine loader ("<key>_base|mr|normal"): identical names are decoded once
            k = (key, kind)
            if k not in tex_ids:
                images.append({"bufferView": add_blob(data), "mimeType": mime, "name": "%s_%s" % (key, kind)})
                textures.append({"sampler": 0, "source": len(images) - 1, "name": "%s_%s" % (key, kind)})
                tex_ids[k] = len(textures) - 1
            return tex_ids[k]

        def tex_set(fam, key=None, **kw):
            import texgen
            key = key or fam
            e = texgen.encoded(fam, **kw)
            return dict(baseColorTexture={"index": tex_index(key, "base", e["base"], e["base_mime"])},
                        mr={"index": tex_index(key, "mr", e["mr"], e["mr_mime"])},
                        normal={"index": tex_index(key, "normal", e["normal"], e["normal_mime"])})
        sets = [(self.name, None, self.prims)] + [(n, info, pr) for n, (info, pr) in self.groups.items()]
        for gname, info, prim_dict in sets:
            prims = []
            for name, d in prim_dict.items():
                P = np.concatenate(d["P"]).astype(np.float32)
                N = np.concatenate(d["N"]).astype(np.float32)
                UV = np.concatenate(d["UV"]).astype(np.float32)
                I = np.concatenate(d["I"]).astype(np.uint32)
                assert len(P) < 65000, (self.name, gname, name, len(P))
                I = I.astype(np.uint16)
                base = name.split("|")[0]
                rgba, rough, metal, em = MATS[base]
                mat = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": list(rgba), "metallicFactor": metal, "roughnessFactor": rough},
                       "emissiveFactor": list(em)}
                if use_tex:
                    ts = None
                    tmap = self.TEXMAP_TOWER if self.name.startswith("tower_") else self.TEXMAP
                    if self.name.startswith(("staff_", "civ")):
                        fam_p = {"vest": "fabric", "helm": "fabric", "trousers": "fabric", "jeans": "fabric", "skin_1": "skin", "skin_2": "skin", "skin_3": "skin",
                                 "skin_4": "skin", "hair_black": "hair", "hair_brown": "hair", "hair_blond": "hair", "hair_grey": "hair", "hair_red": "hair"}
                        for _h in ("black", "brown", "blond", "grey", "red"):
                            fam_p["hair_" + _h + "_u"] = "hair"
                        tmap = {k: (v, 1.0) for k, v in fam_p.items()}
                    if base in tmap:
                        fam, sc = tmap[base]
                        ts = tex_set(fam)
                        if fam != "leaf":   # a leaf keeps its authored grid UVs (one whole-leaf texture)
                            UV = self._triplanar(P, N, {"alu_panel": 1.6, "steel_rust": 0.8, "rubber": 0.5, "paint_veh": 1.2}.get(fam, 1.0) / sc)
                    elif base == "tyre":
                        ts = tex_set("tyre")
                    elif base in self.FUSELAGE_MATS and is_air:
                        ts = tex_set("fuselage", key="fuselage_" + self.name, L=float(self.meta["len"]), D=float(self.meta.get("fus_w", 3.5)),
                                     seed=sum(map(ord, self.name)), cargo=bool(self.meta.get("cargo", False)),
                                     win_y=float(self.meta.get("win_y", 0.30)), doors=tuple(self.meta.get("doors", ())), wing_t=float(self.meta.get("wing_t", 0.4)))
                    elif base in self.PAINT_AIR_MATS and is_air:
                        ts = tex_set("paint_air")
                    if ts:
                        mat["pbrMetallicRoughness"]["baseColorTexture"] = ts["baseColorTexture"]
                        mat["pbrMetallicRoughness"]["metallicRoughnessTexture"] = ts["mr"]
                        mat["normalTexture"] = ts["normal"]
                mats.append(mat)
                pr = {"attributes": {}, "material": len(mats) - 1, "mode": 4}
                for key, arr, comp, typ, target in (
                    ("POSITION", P, 5126, "VEC3", 34962),
                    ("NORMAL", N, 5126, "VEC3", 34962),
                    ("TEXCOORD_0", UV, 5126, "VEC2", 34962),
                    ("indices", I, 5123, "SCALAR", 34963),
                ):
                    raw = arr.tobytes()
                    pad = (-len(raw)) % 4
                    views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(raw), "target": target})
                    acc = {"bufferView": len(views) - 1, "componentType": comp, "count": len(arr), "type": typ}
                    if key == "POSITION":
                        acc["min"] = P.min(0).tolist()
                        acc["max"] = P.max(0).tolist()
                    accs.append(acc)
                    bufs.append(raw + b"\0" * pad)
                    offset += len(raw) + pad
                    if key == "indices":
                        pr["indices"] = len(accs) - 1
                    else:
                        pr["attributes"][key] = len(accs) - 1
                prims.append(pr)
            if not prims:
                continue
            meshes.append({"name": gname, "primitives": prims})
            if info is None:
                nodes.append({"mesh": len(meshes) - 1, "name": gname})
            else:  # animated part: the node name carries the animation tag
                tag = "+".join("g:%s,%g,%s,%s" % (i["ch"], i["k"], ",".join("%.4f" % x for x in i["pivot"]), ",".join("%.5f" % x for x in i["axis"])) for i in (info if isinstance(info, list) else [info]))
                nodes.append({"mesh": len(meshes) - 1, "name": tag})
        gltf = {
            "asset": {"version": "2.0", "generator": "dasFluglotsen tools/make_models.py"},
            "scene": 0,
            "scenes": [{"nodes": list(range(len(nodes)))}],
            "nodes": nodes,
            "meshes": meshes,
            "materials": mats,
            "buffers": [{"byteLength": offset}],
            "bufferViews": views,
            "accessors": accs,
        }
        if images:
            gltf["images"] = images
            gltf["textures"] = textures
            gltf["samplers"] = [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]
        js = json.dumps(gltf, separators=(",", ":")).encode()
        js += b" " * ((-len(js)) % 4)
        bin_ = b"".join(bufs)
        total = 12 + 8 + len(js) + 8 + len(bin_)
        with open(path, "wb") as f:
            f.write(struct.pack("<III", 0x46546C67, 2, total))
            f.write(struct.pack("<II", len(js), 0x4E4F534A) + js)
            f.write(struct.pack("<II", len(bin_), 0x004E4942) + bin_)
        tris = sum(len(np.concatenate(d["I"])) // 3 for _, _, pd in sets for d in pd.values())
        return tris


def signed_area(p):
    x, y = p[:, 0], p[:, 1]
    return 0.5 * np.sum(x * np.roll(y, -1) - np.roll(x, -1) * y)


def ear_clip(poly):
    n = len(poly)
    idx = list(range(n))
    tris = []
    def cross(o, a, b):
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    def inside(p, a, b, c):
        return cross(a, b, p) >= -1e-12 and cross(b, c, p) >= -1e-12 and cross(c, a, p) >= -1e-12
    guard = 0
    while len(idx) > 3 and guard < 10000:
        guard += 1
        ear = False
        for k in range(len(idx)):
            i0, i1, i2 = idx[k - 1], idx[k], idx[(k + 1) % len(idx)]
            a, b, c = poly[i0], poly[i1], poly[i2]
            if cross(a, b, c) <= 1e-12:
                continue
            if any(inside(poly[j], a, b, c) for j in idx if j not in (i0, i1, i2)):
                continue
            tris.append((i0, i1, i2))
            idx.pop(k)
            ear = True
            break
        if not ear:
            break
    if len(idx) == 3:
        tris.append(tuple(idx))
    return tris


# ====================================================================================================
#                                           AIRCRAFT
# ====================================================================================================
def airfoil(n=40, t=0.12, m=0.015, p=0.4, c0=0.0, c1=1.0):
    """Closed loop around a cambered airfoil restricted to chord range [c0,c1] (upper LE->TE, then lower back)."""
    beta = np.linspace(0, math.pi, n)
    x = c0 + (c1 - c0) * 0.5 * (1 - np.cos(beta))
    yt = 5 * t * (0.2969 * np.sqrt(x) - 0.1260 * x - 0.3516 * x**2 + 0.2843 * x**3 - 0.1036 * x**4)
    yc = np.where(x < p, m / p**2 * (2 * p * x - x**2), m / (1 - p) ** 2 * ((1 - 2 * p) + 2 * p * x - x**2))
    up = np.stack([x, yc + yt], -1)
    lo = np.stack([x, yc - yt], -1)
    low = lo[::-1][1:] if c1 >= 0.9999 else lo[::-1]
    return np.concatenate([up, low], 0)


def _rot(v, ang, ax):
    ax = norm(ax)
    return v * math.cos(ang) + np.cross(ax, v) * math.sin(ang) + ax * np.dot(ax, v) * (1 - math.cos(ang))


def loft_wing(model, mat, stations, mirror=False, close_tip=True, uvscale=1.0, c0=0.0, c1=1.0, close_root=False, n=40):
    """stations: list of dict(p=LE point (x,y,z), c=chord, t=thickness ratio, up=unit thickness direction,
    twist=deg). Chord runs +Z (towards the tail). [c0,c1] restricts the section to a chord range (flaps etc.)."""
    rings = []
    refs = []
    mid = (c0 + c1) / 2
    for s in stations:
        af = airfoil(n=n, t=s["t"], c0=c0, c1=c1)
        up = norm(np.array(s.get("up", (0, 1, 0)), float))
        zhat = np.array([0, 0, 1.0])
        tw = math.radians(s.get("twist", 0.0))
        span_axis = np.cross(up, zhat)
        zz, uu = _rot(zhat, tw, span_axis), _rot(up, tw, span_axis)
        pts = np.array(s["p"], float) + np.outer(af[:, 0] * s["c"], zz) + np.outer(af[:, 1] * s["c"], uu)
        if mirror:
            pts = pts * np.array([-1, 1, 1])
        rings.append(pts)
        refs.append(np.array(s["p"], float) * (np.array([-1, 1, 1]) if mirror else 1) + zhat * s["c"] * mid)
    P = np.stack(rings)  # (ni, nj, 3)
    P = np.concatenate([P, P[:, :1]], axis=1)
    UV = np.zeros(P.shape[:2] + (2,))
    UV[:, :, 0] = np.linspace(0, 1, P.shape[0])[:, None]
    UV[:, :, 1] = np.linspace(0, 1, P.shape[1])[None, :]
    model.grid(mat, P, UV, closed=True, ref=np.array(refs))
    def cap(ring, outward):
        ring = ring[:-1]
        ctr = ring.mean(0)
        for k in range(len(ring)):
            a, b = ring[k], ring[(k + 1) % len(ring)]
            model.add_tris(mat, [ctr, a, b], [norm(outward)] * 3, [(0, 0)] * 3, [0, 1, 2])
    if len(P) >= 2:
        if close_tip:
            cap(P[-1], P[-1][:-1].mean(0) - P[-2][:-1].mean(0))
        if close_root:
            cap(P[0], P[0][:-1].mean(0) - P[1][:-1].mean(0))


def interp_stations(st, u0, u1):
    """Sub-range [u0,u1] (0..1 along the station list) with interpolated end stations."""
    n = len(st) - 1

    def at(u):
        f = min(max(u, 0.0), 1.0) * n
        i = min(int(f), n - 1)
        w = f - i
        a, b = st[i], st[i + 1]
        L = lambda x, y: np.array(x, float) * (1 - w) + np.array(y, float) * w
        up = norm(L(a.get("up", (0, 1, 0)), b.get("up", (0, 1, 0))))
        return dict(p=tuple(L(a["p"], b["p"])), c=a["c"] * (1 - w) + b["c"] * w, t=a["t"] * (1 - w) + b["t"] * w, up=tuple(up),
                    twist=a.get("twist", 0) * (1 - w) + b.get("twist", 0) * w)

    us = [u0] + [k / n for k in range(n + 1) if u0 + 1e-6 < k / n < u1 - 1e-6] + [u1]
    return [at(u) for u in us]


def hinge(sts, cfrac, mirror):
    """Pivot and (+x outboard) axis of a hinge line at chord fraction cfrac along stations."""
    a = np.array(sts[0]["p"], float) + np.array([0, 0, sts[0]["c"] * cfrac])
    b = np.array(sts[-1]["p"], float) + np.array([0, 0, sts[-1]["c"] * cfrac])
    if mirror:
        a, b = a * np.array([-1, 1, 1]), b * np.array([-1, 1, 1])
    ax = b - a
    if ax[0] < 0:
        ax = -ax
    return (a + b) / 2 if False else a, norm(ax)


def wing_piece(m, mat, st, u0, u1, c0, c1, mirror, grp=None, ch=None, k=1.0, name=None, hinge_c=None, n=34):
    """One lofted wing/tail section, optionally an animated group hinged at chord fraction hinge_c (default c0)."""
    sub = interp_stations(st, u0, u1)
    if grp is None:
        loft_wing(m, mat, sub, mirror=mirror, c0=c0, c1=c1, close_root=True, n=n)
        return
    piv, ax = hinge(sub, c0 if hinge_c is None else hinge_c, mirror)
    # pivot at the inboard end of the hinge line
    with m.group(name, ch, piv, ax, k):
        loft_wing(m, mat, sub, mirror=mirror, c0=c0, c1=c1, close_root=True, n=n)


def fan_blades(m, c, R, nb=18, z_off=-0.12):
    """Fan blades (spinning group must be active). c = intake-lip centre; blades sit in front of the fan face."""
    r0, r1 = 0.17 * R, 0.82 * R
    for k in range(nb):
        a = 2 * math.pi * k / nb
        u = np.array([math.cos(a), math.sin(a), 0.0])
        t = np.array([-math.sin(a), math.cos(a), 0.0])
        zc = np.array([0, 0, 1.0])
        corners = {}
        phi = math.radians(38)
        for ri, r in enumerate((r0, r1)):
            w = 0.19 * R * (1.0 if ri == 0 else 1.18)
            for ti, tt in enumerate((-w / 2, w / 2)):
                for zi, zz in enumerate((-0.012 * R, 0.012 * R)):
                    ta = tt * math.cos(phi) - zz * math.sin(phi)
                    za = tt * math.sin(phi) + zz * math.cos(phi)
                    corners[(ri, ti, zi)] = np.array(c, float) + zc * z_off + u * r + t * ta + zc * za
        def Q(a_, b_, c_, d_, nrm):
            m.quad("engine_metal", corners[a_], corners[b_], corners[c_], corners[d_], n=nrm)
        Q((0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), -zc)
        Q((0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1), zc)
        for (ti, sg) in ((0, -1), (1, 1)):
            Q((0, ti, 0), (1, ti, 0), (1, ti, 1), (0, ti, 1), t * sg)
        Q((1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1), u)
    m.revolve("engine_metal", [(z_off - 0.10, 0.0), (z_off - 0.02, 0.10 * R), (z_off + 0.14, 0.18 * R)], "z", c, seg=20)


class Fus:
    def __init__(self, L, W, H, nose, tail, droop, upsweep, axis_h, hump=0.0, hump_t=(0.06, 0.34), squash=2.0, tail_r=0.04):
        self.L, self.W, self.H, self.nose, self.tail = L, W, H, nose, tail
        self.droop, self.up, self.axis_h = droop, upsweep, axis_h
        self.hump, self.hump_t, self.squash, self.tail_r = hump, hump_t, squash, tail_r

    def scale(self, t):
        ne = self.nose / self.L
        te = self.tail / self.L
        if t < ne:
            x = t / ne
            return math.sqrt(max(0.0, 1 - (1 - x) ** 2.15)) * 0.985 + 0.0
        if t > 1 - te:
            y = min(1.0, max(0.0, (t - (1 - te)) / te))
            return max(self.tail_r, (1 - y**1.75) ** 0.62)
        return 1.0

    def cy(self, t):
        ne = self.nose / self.L
        te = self.tail / self.L
        c = self.axis_h
        if t < ne:
            x = t / ne
            c -= self.droop * (1 - x) ** 2
        if t > 1 - te:
            y = (t - (1 - te)) / te
            c += self.up * y**1.6
        return c

    def hump_h(self, t):
        a, b = self.hump_t
        if self.hump <= 0 or t < a or t > b:
            return 0.0
        u = (t - a) / (b - a)
        return self.hump * math.sin(math.pi * min(1, u * 1.15)) ** 0.8 * (1 if u < 0.87 else max(0, (1 - u) / 0.13))

    def point(self, t, ang, off=0.0):
        """ang from top (0) clockwise looking from the nose; +x side first."""
        s = self.scale(t)
        W, H = self.W / 2 * s, self.H / 2 * s
        e = self.squash
        sa, ca = math.sin(ang), math.cos(ang)
        x = W * math.copysign(abs(sa) ** (2 / e), sa)
        y = H * math.copysign(abs(ca) ** (2 / e), ca)
        if ca > 0:
            y += self.hump_h(t) * ca**1.5
        cy = self.cy(t)
        p = np.array([x, cy + y, -self.L / 2 + t * self.L])
        if off:
            n = norm(np.array([x / max(W, 1e-6) ** 2 if W > 1e-6 else 0, y / max(H, 1e-6) ** 2 if H > 1e-6 else 0, 0]))
            p = p + n * off
        return p

    def build(self, model, mat="livery_body", nt=84, nseg=40):
        ts = 0.5 * (1 - np.cos(np.linspace(0, math.pi, nt)))
        # extra density at nose / tail via monotone remap
        ts = np.unique(np.concatenate([ts, np.linspace(0, self.nose / self.L, 14), np.linspace(1 - self.tail / self.L, 1, 14)]))
        angs = np.linspace(0, 2 * math.pi, nseg + 1)
        P = np.zeros((len(ts), nseg + 1, 3))
        ref = np.zeros((len(ts), 3))
        for i, t in enumerate(ts):
            for j, a in enumerate(angs):
                P[i, j] = self.point(t, a)
            ref[i] = (0, self.cy(t), -self.L / 2 + t * self.L)
        UV = np.zeros(P.shape[:2] + (2,))
        UV[:, :, 0] = ts[:, None]
        UV[:, :, 1] = (angs / (2 * math.pi))[None, :]
        model.grid(mat, P, UV, closed=True, ref=ref)
        # tail cap
        t = 1.0
        ring = P[-1][:-1]
        model.poly_flat("belly", ring[::-1], (0, 0, 1))


def add_windows(model, fus, z0, z1, row_y_frac, pitch=0.508, size=(0.23, 0.34), both=True, off=0.012, mat="glass"):
    n = int((z1 - z0) / pitch)
    for side in ((1,) if not both else (1, -1)):
        for k in range(n):
            z = z0 + k * pitch
            t = (z + fus.L / 2) / fus.L
            s = fus.scale(t)
            if s < 0.93:
                continue
            ca = row_y_frac
            ang = math.acos(max(-1, min(1, ca)))
            c = fus.point(t, ang if side > 0 else 2 * math.pi - ang, off)
            sa, cca = math.sin(ang), math.cos(ang)
            up = np.array([-side * cca * 0.0 + (-cca) * side * 1.0, sa, 0.0]) if False else np.array([-cca * side, sa, 0])
            up = norm(up)
            zh = np.array([0, 0, 1.0])
            hw, hh = size[0] / 2, size[1] / 2
            q = [c - zh * hw - up * hh, c + zh * hw - up * hh, c + zh * hw + up * hh, c - zh * hw + up * hh]
            nrm = norm(np.cross(q[1] - q[0], q[2] - q[0]))
            outward = np.array([side * sa, cca, 0])
            if nrm @ outward < 0:
                q = q[::-1]
            model.quad(mat, *q, n=outward)
            # dark rubber frame behind the glass
            cf = fus.point(t, ang if side > 0 else 2 * math.pi - ang, off - 0.004)
            fw, fh = hw + 0.03, hh + 0.03
            qf = [cf - zh * fw - up * fh, cf + zh * fw - up * fh, cf + zh * fw + up * fh, cf - zh * fw + up * fh]
            if norm(np.cross(qf[1] - qf[0], qf[2] - qf[0])) @ outward < 0:
                qf = qf[::-1]
            model.quad("panel_line", *qf, n=outward)


def add_panel(model, fus, t0, t1, a0, a1, mat="glass", off=0.02, nx=4, ny=4):
    """A curved window panel following the fuselage surface, both sides."""
    for side in (1, -1):
        P = np.zeros((nx + 1, ny + 1, 3))
        for i, t in enumerate(np.linspace(t0, t1, nx + 1)):
            for j, a in enumerate(np.linspace(a0, a1, ny + 1)):
                aa = a if side > 0 else 2 * math.pi - a
                P[i, j] = fus.point(t, aa, off)
        ref = np.array([[0, fus.cy((t0 + t1) / 2), -fus.L / 2 + t * fus.L] for t in np.linspace(t0, t1, nx + 1)])
        model.grid(mat, P, closed=False, ref=ref)


def add_doors(model, fus, fracs, y_frac=0.12, size=(1.0, 1.85), mat="door"):
    for side in (1, -1):
        for fr in fracs:
            t = fr
            ang = math.acos(max(-1, min(1, y_frac)))
            c = fus.point(t, ang if side > 0 else 2 * math.pi - ang, 0.014)
            sa, ca = math.sin(ang), math.cos(ang)
            up = norm(np.array([-ca * side, sa, 0]))
            zh = np.array([0, 0, 1.0])
            hw, hh = size[0] / 2, size[1] / 2
            outward = np.array([side * sa, ca, 0])
            # frame as 4 thin strips so the door reads as an outline
            w = 0.05
            def strip(a, b, c2, d):
                model.quad(mat, a, b, c2, d, n=outward)
            tl, tr, br, bl = c - zh * hw + up * hh, c + zh * hw + up * hh, c + zh * hw - up * hh, c - zh * hw - up * hh
            for (p0, p1, dz, du) in ((tl, tr, 0, -1), (bl, br, 0, 1), (tl, bl, 1, 0), (tr, br, -1, 0)):
                o = zh * dz * w + up * du * w
                strip(p0, p1, p1 + o, p0 + o)


def add_engine(model, c, length, diam, mat="nacelle", spin=True, tail_cone=0.0):
    """Turbofan along z centred at c (c is the intake-lip centre); intake faces -Z."""
    R = diam / 2
    prof = [
        (0.10 * length, 0.80 * R), (0.03 * length, 0.835 * R), (0.0, 0.89 * R), (0.012 * length, 0.97 * R),
        (0.06 * length, 1.0 * R), (0.28 * length, 0.995 * R), (0.62 * length, 0.93 * R), (0.88 * length, 0.80 * R),
        (1.0 * length, 0.68 * R), (0.97 * length, 0.62 * R),
    ]
    model.revolve(mat, prof, "z", c, seg=32)
    # fan face + spinner
    model.revolve("engine_dark", [(0.10 * length, 0.0), (0.10 * length, 0.80 * R)], "z", c, seg=28)
    if spin:
        model.revolve("engine_metal", [(0.04 * length, 0.0), (0.075 * length, 0.10 * R), (0.10 * length, 0.17 * R)], "z", c, seg=16)
    # core exhaust plug
    z1 = c[2] + length
    model.revolve("engine_metal", [(0.86 * length, 0.50 * R), (1.0 * length, 0.46 * R), (1.16 * length, 0.14 * R), (1.20 * length, 0.0)], "z", c, seg=20)
    model.revolve("engine_dark", [(0.88 * length, 0.62 * R), (0.99 * length, 0.62 * R), (1.0 * length, 0.47 * R)], "z", c, seg=20)



def add_panel_lines(m, fus, S):
    """Fuselage skin joints: circumferential frames + longitudinal lap lines as thin dark strips."""
    L = fus.L
    ne, te = S["nose"] / L, 1 - S["tail"] / L
    d = 0.0055 / L
    nseg = 30
    angs = np.linspace(0, 2 * math.pi, nseg + 1)
    pitch = 3.4 if L < 50 else 4.2
    ts = np.arange(ne * 0.55, te + 0.01, pitch / L)
    for t in ts:
        P = np.array([[fus.point(t + dd, a, 0.004) for a in angs] for dd in (-d, d)])
        m.grid("panel_line", P, closed=True, ref=np.array([[0, fus.cy(t), -L / 2 + t * L]] * 2))
    ws = S.get("win_y", 0.3)
    wang = math.acos(ws)
    for deg in (22, 108, 138):
        a_ = math.radians(deg)
        for sg in (1, -1):
            tt = np.linspace(ne * 0.8, te + 0.02, 26)
            aa = a_ if sg > 0 else 2 * math.pi - a_
            da = 0.003 / (fus.W / 2) * 1.6
            P = np.array([[fus.point(t, aa + k * da, 0.004) for k in (-1, 1)] for t in tt])
            m.grid("panel_line", P, closed=False, ref=np.array([[0, fus.cy(t), -L / 2 + t * L] for t in tt]))
    # crown + belly seams
    for aa in (0.0, math.pi):
        tt = np.linspace(ne * 0.8, te, 26)
        P = np.array([[fus.point(t, aa + k * 0.003, 0.004) for k in (-1, 1)] for t in tt])
        m.grid("panel_line", P, closed=False, ref=np.array([[0, fus.cy(t), -L / 2 + t * L] for t in tt]))


def add_cockpit_frames(m, fus, S):
    ne = S["nose"] / fus.L
    if S.get("mask"):   # A350 / 787 style dark wrap-around mask
        add_panel(m, fus, ne * 0.60, ne * 0.99, math.radians(6), math.radians(74), mat="panel_line", off=0.012, nx=4, ny=8)
    t0, t1 = ne * 0.70, ne * 0.97
    for a in (14, 31, 45.5, 66):
        add_panel(m, fus, t0, t1, math.radians(a - 0.7), math.radians(a + 0.7), mat="engine_dark", off=0.026, nx=3, ny=1)
    for t, w in ((t0, 0.004), (t1, 0.004), ((t0 + t1) / 2, 0.0025)):
        add_panel(m, fus, t - w, t + w, math.radians(14), math.radians(66), mat="engine_dark", off=0.026, nx=1, ny=6)
    # radome at the nose tip
    P = np.array([[fus.point(t, a, 0.012) for a in np.linspace(0, 2 * math.pi, 25)] for t in np.linspace(0.0005, ne * 0.34, 7)])
    m.grid("panel_line", P, closed=True, ref=np.array([[0, fus.cy(t), -fus.L / 2 + t * fus.L] for t in np.linspace(0.0005, ne * 0.34, 7)]))


def add_nacelle_details(m, c, length, diam, chevrons=False, flat=0.0):
    R = diam / 2
    prof_r = lambda f: float(np.interp(f, [0, 0.012, 0.06, 0.28, 0.62, 0.88, 1.0], [0.89, 0.97, 1.0, 0.995, 0.93, 0.80, 0.68])) * R
    # inlet lip highlight ring
    m.revolve("engine_metal", [(0.0, 0.885 * R), (0.006 * length, 0.925 * R), (0.016 * length, 0.975 * R)], "z", c, seg=32)
    # cowl / reverser seams
    for f in (0.30, 0.58, 0.64, 0.84):
        m.revolve("panel_line", [((f - 0.004) * length, prof_r(f) + 0.004), ((f + 0.004) * length, prof_r(f) + 0.004)], "z", c, seg=32)
    # access-panel latches along the lower cowl
    for k in range(3):
        a = math.radians(150 + k * 30)
        m.box("panel_line", (c[0] + math.sin(a) * prof_r(0.4), c[1] + math.cos(a) * prof_r(0.4), c[2] + 0.4 * length), (0.18, 0.18, 0.5))
    # exhaust nozzle ring + centre-body
    m.revolve("engine_metal", [(0.96 * length, 0.585 * R), (1.0 * length, 0.575 * R), (1.012 * length, 0.55 * R)], "z", c, seg=24)
    m.revolve("engine_dark", [(1.0 * length, 0.555 * R), (1.0 * length - 0.02, 0.45 * R)], "z", c, seg=24)
    if chevrons:
        n = 16
        r0 = 0.68 * R
        for k in range(n):
            a0, a1 = 2 * math.pi * k / n, 2 * math.pi * (k + 1) / n
            am = (a0 + a1) / 2
            p0 = (c[0] + r0 * math.sin(a0), c[1] + r0 * math.cos(a0), c[2] + length - 0.01)
            p1 = (c[0] + r0 * math.sin(a1), c[1] + r0 * math.cos(a1), c[2] + length - 0.01)
            p2 = (c[0] + (r0 * 0.95) * math.sin(am), c[1] + (r0 * 0.95) * math.cos(am), c[2] + length + 0.32 * R * 0.35)
            nrm = (math.sin(am), math.cos(am), 0.15)
            m.poly_flat("nacelle", [p0, p1, p2], nrm)
            m.poly_flat("nacelle", [p0, p2, p1], (-nrm[0], -nrm[1], -nrm[2]))
    else:
        pass


def build_airliner(name, S):
    m = Model(name)
    L, W = S["L"], S["W"]
    H = S.get("H", W)
    ah = S["axis_h"]
    fus = Fus(L, W, H, S["nose"], S["tail"], S.get("droop", 0.28 * W / 2 * 0.0 + 0.35), S.get("upsweep", 0.55 * W / 2),
              ah, hump=S.get("hump", 0.0), hump_t=S.get("hump_t", (0.07, 0.33)))
    fus.build(m)
    R = W / 2
    # ---- cockpit + windows + doors
    ne = S["nose"] / L
    add_panel(m, fus, ne * 0.70, ne * 0.97, math.radians(14), math.radians(44), nx=3, ny=5)
    add_panel(m, fus, ne * 0.70, ne * 0.97, math.radians(47), math.radians(66), nx=3, ny=3)
    if not S.get("cargo"):
        z0 = -L / 2 + S["nose"] * 1.05
        z1 = L / 2 - S["tail"] * 0.95
        add_windows(m, fus, z0, z1, S.get("win_y", 0.26))
        if S.get("win2"):
            add_windows(m, fus, -L / 2 + L * 0.13, -L / 2 + L * 0.62, S["win2"], pitch=0.62, size=(0.22, 0.30))
    add_doors(m, fus, S["doors"], y_frac=S.get("door_y", 0.10), size=S.get("door_size", (1.0, 1.9)))
    add_panel_lines(m, fus, S)
    add_cockpit_frames(m, fus, S)
    # door windows + handles on the passenger doors, static ports, blade antennas, SATCOM blister
    if not S.get("cargo"):
        for fr in S["doors"]:
            for side in (1, -1):
                ang = math.acos(max(-1, min(1, S.get("door_y", 0.10))))
                c = fus.point(fr, ang if side > 0 else 2 * math.pi - ang, 0.017)
                nrm = np.array([side * math.sin(ang), math.cos(ang), 0])
                m.box("glass", c + nrm * 0.004 + np.array([0, 0.45, -0.18]), (0.015 if True else 0, 0.3, 0.2)) if False else None
                m.box("engine_metal", c + np.array([side * 0.012, -0.05, 0.33]), (0.02, 0.05, 0.16))
    for side in (1, -1):
        pp = fus.point(0.10, math.radians(78) if side > 0 else 2 * math.pi - math.radians(78), 0.01)
        m.box("panel_line", pp, (0.02, 0.08, 0.08))
        pp = fus.point(0.065, math.radians(98) if side > 0 else 2 * math.pi - math.radians(98), 0.01)
        m.box("engine_dark", pp, (0.02, 0.07, 0.07))
    m.rbox("door", (0, ah + fus.H / 2 + fus.hump + 0.1, -L / 2 + L * 0.30), (0.5, 0.16, 1.2), 0.07)
    # belly fairing (wing-body)
    wz = -L / 2 + S["wing_x"] * L  # LE root z
    fair_len = S["root_chord"] * 0.95
    fair = [(wz + fair_len * 0.15, ah - R * 0.60), (wz + fair_len * 0.55, ah - R * 0.97), (wz + fair_len * 1.35, ah - R * 1.0),
            (wz + fair_len * 1.85, ah - R * 0.78), (wz + fair_len * 1.6, ah - R * 0.55), (wz + fair_len * 0.3, ah - R * 0.50)]
    m.prism("belly", fair, -R * 0.78, R * 0.78, crease=60)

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
        WP = lambda mat, u0, u1, c0, c1, **kw: wing_piece(m, mat, wing_st, u0, u1, c0, c1, mir, **kw)
        WP("wing", 0, 1, 0.13, 0.62)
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
            loft_wing(m, "wing", tip_st, mirror=mir, close_root=True)
            if wing_tip in ("sharklet", "blended"):
                loft_wing(m, "livery_trim", tip_st[-6:], mirror=mir, close_tip=True)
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
            add_engine(m, (sgn * xe, cy, cz), le, de)
            add_nacelle_details(m, (sgn * xe, cy, cz), le, de, chevrons=S.get("chevrons", False))
            if S.get("nac_flat"):   # 737-style flattened nacelle belly: scoop + anti-ice lip bump
                m.box("nacelle", (sgn * xe, cy - de * 0.43, cz + le * 0.28), (de * 0.46, 0.06, le * 0.52))
            with m.group("fan%d_%s" % (ei, "l" if sgn < 0 else "r"), "spin", (sgn * xe, cy, cz), (0, 0, 1), 1.0):
                fan_blades(m, (sgn * xe, cy, cz + 0.10 * le), de / 2, nb=18)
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
    wing_piece(m, "livery_tail", fs, 0, 1, 0.0, 0.70, False)
    wing_piece(m, "livery_tail", fs, 0, 1, 0.70, 1.0, False, grp=1, ch="yaw", k=0.45, name="rudder", hinge_c=0.70)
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
        wing_piece(m, "wing", hs, 0, 1, 0.0, 0.68, mir)
        wing_piece(m, "wing", hs, 0, 1, 0.68, 1.0, mir, grp=1, ch="pitch", k=-0.5, name="elevator_" + ("l" if mir else "r"), hinge_c=0.68)
    # ---- extra tail engine (MD-11 style)
    if S.get("tail_engine"):
        te = S["tail_engine"]
        tc = (0, base_y + fh * 0.12 + 0.2, L / 2 - te["len"] - S["tail"] * 0.35)
        add_engine(m, tc, te["len"], te["d"])
        with m.group("fan_tail", "spin", tc, (0, 0, 1), 1.0):
            fan_blades(m, (tc[0], tc[1], tc[2] + 0.10 * te["len"]), te["d"] / 2, nb=16)
        anchors.append([0, tc[1], L / 2 - 6])
    # ---- landing gear: animated groups (retract on the `gear` channel, doors on `gdoor`)
    ng = S["nose_gear_t"]
    nz = -L / 2 + ng * L
    tyre_r = S["nose_tyre"]
    belly = float(fus.point(ng, math.pi)[1])
    ru = 0.075 * R
    def leg(gx, gz, top, tr, axles, wx, ru_, steer=False):
        """oleo strut, piston, torque links, brace, bogie + wheels. Everything relative to world coords."""
        mid = top - (top - tr) * 0.46
        m.cyl("gear_metal", (gx, top, gz), (gx, mid, gz), ru_, seg=14)
        m.cyl("gear_metal", (gx, mid, gz), (gx, tr + 0.12, gz), ru_ * 0.68, seg=12)
        m.revolve("steel", [(mid - 0.02, ru_ * 1.18), (mid + 0.08, ru_ * 1.18)], "y", (gx, 0, gz), seg=14) if False else None
        m.cyl("steel", (gx, mid + 0.02, gz), (gx, mid + 0.1, gz), ru_ * 1.25, seg=14)
        # torque links (scissor) + drag brace / side brace
        m.cyl("steel", (gx, mid + 0.05, gz), (gx, mid - 0.3, gz - 0.28), ru_ * 0.32, seg=8)
        m.cyl("steel", (gx, mid - 0.3, gz - 0.28), (gx, mid - 0.6, gz - 0.02), ru_ * 0.30, seg=8)
        bx = (1 if gx >= 0 else -1) if abs(gx) > 0.01 else 0
        m.cyl("steel", (gx, top - 0.1, gz + (0.0 if steer else 0.0)), (gx, mid, gz - (0.9 if not steer else 0.5)), ru_ * 0.42, seg=8)
        if bx:
            m.cyl("steel", (gx - bx * 0.9, top + 0.1, gz), (gx, mid, gz), ru_ * 0.36, seg=8)
        if axles > 1:
            span_ = (axles - 1) * tr * 2.35
            m.box("gear_metal", (gx, tr + 0.18, gz), (tr * 0.22, 0.2, span_ + tr * 0.6))
            m.cyl("gear_metal", (gx, tr + 0.18, gz), (gx, tr + 0.3, gz), ru_ * 0.9, seg=10)
        for a in range(axles):
            az = gz + (a - (axles - 1) / 2) * tr * 2.35
            m.cyl("gear_metal", (gx - wx, tr, az), (gx + wx, tr, az), ru_ * 0.30, seg=8)
            if axles > 1:
                m.cyl("gear_metal", (gx, tr + 0.18, gz), (gx, tr, az), ru_ * 0.28, seg=8)
            for sw_ in ((-1, 1)):
                m.wheel("tyre", "hub", (gx + sw_ * wx * 0.98, tr, az), tr, tr * 0.58)
                m.cyl("engine_dark", (gx + sw_ * wx * 0.98 - sw_ * tr * 0.2, tr, az), (gx + sw_ * wx * 0.98 + sw_ * tr * 0.35, tr, az), tr * 0.42, seg=14)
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
    pz = -L / 2 + S["nose"] * 0.75
    for sgn in (-1, 1):
        pp = fus.point(pz / L + 0.5, math.radians(62) if sgn > 0 else 2 * math.pi - math.radians(62), 0.01)
        m.cyl("steel", pp, pp + np.array([sgn * 0.0, 0.0, -0.32]), 0.012, seg=6)
    if S.get("cargo"):
        add_doors(m, fus, [0.30], y_frac=0.05, size=(3.4, 2.5))
    m.meta = dict(
        tip=[tip_x, tip_y, tip_z + 0.6],
        engines=anchors,
        nose=[0, ah - 0.3, -L / 2 + 0.5],
        tail=[0, base_y + fh, tz + math.tan(math.radians(S["fin_sweep"])) * fh + S["fin_tip"]],
        height=base_y + fh,
        axis=ah,
        len=L,
        span=S["span"],
        beacon_top=[0, ah + fus.H / 2 + fus.hump + 0.15, -L / 2 + L * 0.42],
        beacon_bottom=[0, ah - fus.H / 2 - 0.1, -L / 2 + L * 0.40],
    )
    return m


SPECS = {
    "A320": dict(L=37.6, W=3.95, H=4.14, axis_h=3.55, nose=4.6, tail=9.6, droop=0.45, upsweep=1.0, wing_x=0.385, root_chord=6.2, mid_chord=3.9,
                 tip_chord=1.55, span=35.8, sweep=25, dihedral=5.0, tip="sharklet", tip_h=1.9, wing_low=0.52,
                 engines=[dict(x=5.75, d=2.35, len=4.5, fwd=2.2, drop=1.5)], fin_h=6.2, fin_root=6.2, fin_tip=2.3, fin_sweep=34,
                 hs_span=12.45, hs_root=3.6, hs_tip=1.2, hs_sweep=29, nose_gear_t=0.115, nose_tyre=0.38,
                 main_gear=dict(x=3.8, z=3.1, tyre=0.58, axles=1), doors=[0.115, 0.46, 0.60, 0.885], win_y=0.30),
    "B737": dict(L=38.5, W=3.76, H=4.0, axis_h=3.4, nose=4.9, tail=9.2, droop=0.35, upsweep=0.95, wing_x=0.385, root_chord=7.0, mid_chord=4.2,
                 tip_chord=1.7, span=35.8, sweep=25.5, dihedral=6.0, tip="blended", tip_h=2.4, wing_low=0.55, nac_flat=1,
                 engines=[dict(x=5.15, d=2.3, len=4.2, fwd=2.5, drop=1.15)], fin_h=6.3, fin_root=6.0, fin_tip=2.1, fin_sweep=36,
                 hs_span=14.3, hs_root=3.5, hs_tip=1.3, hs_sweep=32, nose_gear_t=0.12, nose_tyre=0.36,
                 main_gear=dict(x=3.5, z=3.0, tyre=0.55, axles=1), doors=[0.11, 0.42, 0.58, 0.86], win_y=0.30),
    "B777": dict(L=73.9, W=6.2, H=6.3, axis_h=5.3, nose=8.5, tail=17.5, droop=0.55, upsweep=1.6, wing_x=0.395, root_chord=14.0, mid_chord=8.0,
                 tip_chord=3.0, span=64.8, sweep=31.6, dihedral=5.5, tip="raked", tip_h=2.6, wing_low=0.50, flex=1.0,
                 engines=[dict(x=9.6, d=4.1, len=7.4, fwd=4.2, drop=2.9)], fin_h=9.8, fin_root=10.5, fin_tip=3.9, fin_sweep=40,
                 hs_span=21.8, hs_root=7.0, hs_tip=2.3, hs_sweep=36, nose_gear_t=0.105, nose_tyre=0.55,
                 main_gear=dict(x=5.5, z=9.5, tyre=0.65, axles=3), doors=[0.10, 0.27, 0.46, 0.64, 0.86], win_y=0.30),
    "B787": dict(L=62.8, W=5.77, H=5.97, axis_h=4.9, nose=7.6, tail=14.0, droop=0.5, upsweep=1.4, wing_x=0.40, root_chord=11.0, mid_chord=6.2,
                 tip_chord=2.0, span=60.1, sweep=32.2, dihedral=5.0, tip="raked", tip_h=2.4, wing_low=0.50, flex=2.2, chevrons=True, mask=True,
                 engines=[dict(x=9.0, d=3.55, len=6.2, fwd=3.6, drop=2.5)], fin_h=8.2, fin_root=8.8, fin_tip=3.2, fin_sweep=38,
                 hs_span=19.0, hs_root=5.6, hs_tip=1.9, hs_sweep=34, nose_gear_t=0.105, nose_tyre=0.5,
                 main_gear=dict(x=5.1, z=8.0, tyre=0.6, axles=2), doors=[0.10, 0.28, 0.50, 0.70, 0.88], win_y=0.30),
    "A350": dict(L=66.8, W=5.96, H=6.09, axis_h=5.0, nose=8.4, tail=15.0, droop=0.5, upsweep=1.5, wing_x=0.40, root_chord=11.5, mid_chord=6.4,
                 tip_chord=2.1, span=64.8, sweep=31.9, dihedral=5.0, tip="blended", tip_h=3.2, cant=72, wing_low=0.50, flex=1.6, chevrons=True, mask=True,
                 engines=[dict(x=9.6, d=3.75, len=6.5, fwd=3.8, drop=2.7)], fin_h=8.6, fin_root=9.0, fin_tip=3.4, fin_sweep=38,
                 hs_span=20.0, hs_root=5.8, hs_tip=2.0, hs_sweep=35, nose_gear_t=0.105, nose_tyre=0.52,
                 main_gear=dict(x=5.2, z=8.4, tyre=0.62, axles=3), doors=[0.10, 0.28, 0.50, 0.70, 0.88], win_y=0.30),
    "A380": dict(L=72.7, W=7.14, H=8.4, axis_h=6.2, nose=9.0, tail=19.0, droop=0.6, upsweep=1.9, wing_x=0.385, root_chord=17.0, mid_chord=9.0,
                 tip_chord=2.8, span=79.8, sweep=33.5, dihedral=5.5, tip="blended", tip_h=3.3, cant=82, wing_low=0.52, flex=1.4, hump=1.1, hump_t=(0.075, 0.80), fence=[0.45],
                 engines=[dict(x=12.0, d=3.7, len=6.8, fwd=4.0, drop=2.6), dict(x=25.0, d=3.7, len=6.8, fwd=3.6, drop=2.9)],
                 fin_h=10.8, fin_root=11.0, fin_tip=4.8, fin_sweep=42, hs_span=30.4, hs_root=9.0, hs_tip=3.0, hs_sweep=38,
                 nose_gear_t=0.10, nose_tyre=0.58, main_gear=dict(x=6.0, z=11.5, tyre=0.65, axles=2),
                 body_gear=[dict(x=2.2, z=14.0, axles=3)], doors=[0.095, 0.25, 0.46, 0.62, 0.85], win_y=0.22, win2=0.74,
                 door_y=0.0, door_size=(1.1, 2.0)),
    "B747F": dict(L=76.3, W=6.5, H=7.0, axis_h=5.6, nose=9.0, tail=17.0, droop=0.5, upsweep=1.7, wing_x=0.385, root_chord=15.5, mid_chord=8.4,
                  tip_chord=2.8, span=68.4, sweep=37.5, dihedral=6.5, tip="blended", tip_h=3.6, cant=80, wing_low=0.50, flex=1.2, fence=[0.5],
                  engines=[dict(x=11.4, d=3.0, len=6.0, fwd=3.6, drop=2.4), dict(x=23.5, d=3.0, len=6.0, fwd=3.2, drop=2.6)],
                  fin_h=11.0, fin_root=10.2, fin_tip=4.3, fin_sweep=40, hs_span=22.0, hs_root=8.0, hs_tip=2.6, hs_sweep=37,
                  nose_gear_t=0.115, nose_tyre=0.58, main_gear=dict(x=5.3, z=9.0, tyre=0.62, axles=2),
                  body_gear=[dict(x=2.3, z=12.0, axles=2)], doors=[0.12, 0.7], hump=1.9, cargo=True),
    "MD11F": dict(L=61.2, W=6.0, H=6.1, axis_h=5.0, nose=7.5, tail=14.0, droop=0.45, upsweep=1.6, wing_x=0.40, root_chord=12.0, mid_chord=6.6,
                  tip_chord=2.3, span=51.7, sweep=35, dihedral=6.0, tip="blended", tip_h=2.8, cant=80, wing_low=0.52, fence=[0.55],
                  engines=[dict(x=10.0, d=2.95, len=5.8, fwd=3.4, drop=2.1)], fin_h=7.2, fin_root=8.5, fin_tip=3.4, fin_sweep=44,
                  hs_span=17.0, hs_root=6.5, hs_tip=2.2, hs_sweep=36, nose_gear_t=0.10, nose_tyre=0.5,
                  main_gear=dict(x=5.0, z=8.0, tyre=0.58, axles=2), body_gear=[dict(x=0.0, z=9.5, axles=2)],
                  tail_engine=dict(d=2.9, len=5.4), doors=[0.12, 0.7], cargo=True),
    "E190": dict(L=36.2, W=3.01, H=3.4, axis_h=2.9, nose=4.2, tail=8.6, droop=0.3, upsweep=0.9, wing_x=0.40, root_chord=5.2, mid_chord=3.1,
                 tip_chord=1.3, span=28.7, sweep=23, dihedral=4.5, tip="sharklet", tip_h=1.3, wing_low=0.42,
                 engines=[dict(x=4.4, d=1.95, len=3.7, fwd=1.9, drop=1.35)], fin_h=5.0, fin_root=5.0, fin_tip=1.9, fin_sweep=36,
                 hs_span=10.0, hs_root=3.2, hs_tip=1.1, hs_sweep=28, nose_gear_t=0.12, nose_tyre=0.32,
                 main_gear=dict(x=2.95, z=2.4, tyre=0.5, axles=1), doors=[0.115, 0.58, 0.86], win_y=0.30, door_size=(0.9, 1.7)),
}


def build_c172():
    m = Model("C172")
    L = 8.3
    fus = Fus(L, 1.2, 1.5, 1.6, 3.4, 0.0, 0.25, 1.35, squash=2.6, tail_r=0.06)
    fus.build(m, nt=36, nseg=28)
    # windows (cabin glass) and nose cowl
    add_panel(m, fus, 0.26, 0.42, math.radians(25), math.radians(95), nx=4, ny=4, off=0.012)
    # high wing with struts
    wing = []
    for k in range(7):
        s = k / 6
        wing.append(dict(p=(0.4 + 5.1 * s, 2.55, -0.4 + 0.0 * s + 0.2 * s), c=1.6 - 0.45 * s, t=0.13 - 0.02 * s, up=(0, 1, 0)))
    for sg in (1, -1):
        mir = sg < 0
        sd = "l" if mir else "r"
        wing_piece(m, "wing", wing, 0, 1, 0, 0.70, mir, n=28)
        wing_piece(m, "wing", wing, 0, 0.45, 0.70, 1.0, mir, grp=1, ch="flap", k=0.6, name="flap_" + sd, n=24)
        wing_piece(m, "wing", wing, 0.45, 1, 0.70, 1.0, mir, grp=1, ch="roll", k=(0.45 if mir else -0.45), name="aileron_" + sd, n=24)
        m.cyl("steel", (sg * 0.55, 0.9, -0.3), (sg * 2.8, 2.5, -0.15), 0.035, seg=8)
        m.box("light_red" if mir else "light_green", (sg * 5.55, 2.52, 0.2), (0.12, 0.1, 0.2))
    # tail
    fin = []
    for k in range(6):
        s_ = k / 5
        fin.append(dict(p=(0, 1.5 + 1.15 * s_, 2.55 + 1.0 * s_), c=1.6 - 0.8 * s_, t=0.1, up=(1, 0, 0)))
    wing_piece(m, "livery_tail", fin, 0, 1, 0, 0.62, False, n=24)
    wing_piece(m, "livery_tail", fin, 0, 1, 0.62, 1.0, False, grp=1, ch="yaw", k=0.45, name="rudder", hinge_c=0.62, n=20)
    hs = []
    for k in range(5):
        s_ = k / 4
        hs.append(dict(p=(0.15 + 1.6 * s_, 1.55, 3.2 + 0.3 * s_), c=1.0 - 0.35 * s_, t=0.1, up=(0, 1, 0)))
    for sg in (1, -1):
        mir = sg < 0
        wing_piece(m, "wing", hs, 0, 1, 0, 0.60, mir, n=24)
        wing_piece(m, "wing", hs, 0, 1, 0.60, 1.0, mir, grp=1, ch="pitch", k=-0.5, name="elev_" + ("l" if mir else "r"), hinge_c=0.60, n=20)
    # propeller + spinner (spins on the engine)
    with m.group("prop", "spin", (0, 1.35, -L / 2 - 0.1), (0, 0, 1), 1.0):
        m.revolve("engine_metal", [(-L / 2 - 0.30, 0.0), (-L / 2 - 0.2, 0.12), (-L / 2 - 0.02, 0.2)], "z", (0, 1.35, 0), seg=18)
        for a_ in (0.35,):
            c_, s_2 = math.cos(a_), math.sin(a_)
            for sgn in (1, -1):
                r0, r1 = 0.18, 0.95
                for (wd, rr) in ((0.13, r0), (0.17, 0.55), (0.09, r1)):
                    pass
                m.quad("prop", (-L * 0 + sgn * c_ * r0 - s_2 * 0.07, 1.35 + sgn * s_2 * r0 + c_ * 0.07, -L / 2 - 0.1),
                       (sgn * c_ * r1 - s_2 * 0.05, 1.35 + sgn * s_2 * r1 + c_ * 0.05, -L / 2 - 0.12),
                       (sgn * c_ * r1 + s_2 * 0.05, 1.35 + sgn * s_2 * r1 - c_ * 0.05, -L / 2 - 0.12),
                       (sgn * c_ * r0 + s_2 * 0.07, 1.35 + sgn * s_2 * r0 - c_ * 0.07, -L / 2 - 0.1), n=(0, 0, -1))
                m.quad("prop", (sgn * c_ * r0 + s_2 * 0.07, 1.35 + sgn * s_2 * r0 - c_ * 0.07, -L / 2 - 0.1),
                       (sgn * c_ * r1 + s_2 * 0.05, 1.35 + sgn * s_2 * r1 - c_ * 0.05, -L / 2 - 0.12),
                       (sgn * c_ * r1 - s_2 * 0.05, 1.35 + sgn * s_2 * r1 + c_ * 0.05, -L / 2 - 0.12),
                       (sgn * c_ * r0 - s_2 * 0.07, 1.35 + sgn * s_2 * r0 + c_ * 0.07, -L / 2 - 0.1), n=(0, 0, 1))
    # fixed tricycle gear
    for sgn in (1, -1):
        m.cyl("steel|gear", (sgn * 0.3, 0.95, 0.4), (sgn * 1.2, 0.33, 0.35), 0.035, seg=8)
        m.wheel("tyre|gear", "hub|gear", (sgn * 1.25, 0.33, 0.35), 0.33, 0.17)
    m.cyl("steel|gear", (0, 0.95, -1.5), (0, 0.27, -1.55), 0.04, seg=8)
    m.wheel("tyre|gear", "hub|gear", (0, 0.27, -1.55), 0.27, 0.13)
    m.meta = dict(tip=[5.5, 2.5, 0.0], engines=[[0, 1.35, -L / 2]], nose=[0, 1.3, -L / 2 + 0.3], tail=[0, 3.0, 3.8], height=3.0, axis=1.35, len=L,
                  span=11.0, beacon_top=[0, 2.3, 1.2], beacon_bottom=[0, 0.9, 0.0])
    return m


# ====================================================================================================
#                                        GROUND VEHICLES
# ====================================================================================================
def wheels4(m, xs, zs, r, w, y=None, extra_mat=None):
    for x in xs:
        for z in zs:
            m.wheel("tyre", "hub", (x, r if y is None else y, z), r, w)



def arches(m, xs, zs, r, w):
    """Wheel-arch lips + mud flaps over/behind each wheel."""
    for x in xs:
        for z in zs:
            m.revolve("dark_plastic", [(-w * 0.5, r * 1.12), (w * 0.5, r * 1.12)], "x", (x, r, z), seg=24)
            m.box("dark_plastic", (x + (0.0), r * 0.35, z + r * 1.18), (w * 0.9, r * 0.7, 0.03))  # mud flap


def lamps(m, z, xh, y, front=True, wide=0.3):
    s = -1 if front else 1
    for sx in (-1, 1):
        m.box("light_white" if front else "light_red", (sx * (xh - 0.35), y, z + s * 0.0), (wide, 0.16, 0.05))
        m.box("beacon_amber" if front else "light_red", (sx * (xh - 0.35), y - 0.22, z), (wide * 0.7, 0.1, 0.05))
    m.box("dark_plastic", (0, y - 0.05, z + s * 0.02), (xh * 0.9, 0.34, 0.05))  # grille / panel
    for k in range(4):
        m.box("steel", (0, y - 0.15 + k * 0.08, z + s * 0.045), (xh * 0.85, 0.018, 0.02))
    m.box("paint_white", (0, y - 0.38, z + s * 0.02), (0.42, 0.11, 0.03))  # number plate


def cab_details(m, xh, z0, z1, y0, y1, windscreen_z=None, front=True):
    """Door outlines, handles, mirrors, wipers, steps for a cab spanning z0..z1 (z0 front)."""
    for sx in (-1, 1):
        x = sx * (xh + 0.012)
        zc = (z0 + z1) / 2
        dz = (z1 - z0) * 0.55
        for (c, sz) in (((x, (y0 + y1) / 2, zc - dz / 2), (0.02, y1 - y0 - 0.55, 0.03)), ((x, (y0 + y1) / 2, zc + dz / 2), (0.02, y1 - y0 - 0.55, 0.03)),
                        ((x, y0 + 0.15, zc), (0.02, 0.03, dz)), ((x, y1 - 0.45, zc), (0.02, 0.03, dz))):
            m.box("dark_plastic", c, sz)
        m.box("steel", (x + sx * 0.02, (y0 + y1) / 2 - 0.1, zc + dz * 0.35), (0.04, 0.04, 0.2))  # handle
        m.box("steel", (sx * (xh + 0.18), y0 - 0.45, zc), (0.35, 0.05, 0.4))  # step
        # mirror on a stalk
        m.cyl("steel", (sx * xh, y1 - 0.3, z0 + 0.15), (sx * (xh + 0.28), y1 - 0.25, z0 + 0.1), 0.012, seg=6)
        m.box("dark_plastic", (sx * (xh + 0.3), y1 - 0.3, z0 + 0.08), (0.05, 0.26, 0.14))
    if windscreen_z is not None:
        for sx in (-0.4, 0.4):
            m.box("dark_plastic", (sx * xh, y1 - 0.55, windscreen_z - 0.03), (xh * 0.7, 0.025, 0.02))  # wipers


def hazard_bumper(m, z, xh, y, h=0.22):
    n = 8
    for k in range(n):
        w = 2 * xh / n
        m.box("paint_yellow" if k % 2 == 0 else "dark_plastic", (-xh + w * (k + 0.5), y, z), (w, h, 0.04))


def vehicle_tug():
    m = Model("tug")
    m.rbox("paint_yellow", (0, 0.75, 0.2), (2.5, 0.9, 4.6), 0.18)
    m.rbox("paint_yellow", (0, 1.45, -1.0), (2.2, 0.9, 1.8), 0.16)  # cab
    m.box("glass", (0, 1.5, -1.92), (2.0, 0.65, 0.04)) if False else None
    m.rbox("glass", (0, 1.52, -1.06), (2.22, 0.55, 1.62), 0.1)
    m.rbox("paint_yellow", (0, 2.0, -1.0), (2.3, 0.1, 1.9), 0.04)
    m.box("dark_plastic", (0, 0.45, -2.35), (2.4, 0.3, 0.25))  # bumper
    m.box("dark_plastic", (0, 0.45, 2.55), (2.4, 0.3, 0.25))
    m.box("steel", (0, 0.5, 2.7), (0.5, 0.3, 0.3))  # tow hitch
    m.cyl("beacon_amber", (0, 2.05, -0.5), (0, 2.28, -0.5), 0.12, seg=10)
    wheels4(m, (-1.1, 1.1), (-1.45, 1.55), 0.5, 0.45)
    m.box("light_white", (-0.8, 0.8, -2.43), (0.35, 0.18, 0.04))
    m.box("light_white", (0.8, 0.8, -2.43), (0.35, 0.18, 0.04))
    m.box("light_red", (-0.8, 0.8, 2.69), (0.35, 0.18, 0.04))
    m.box("light_red", (0.8, 0.8, 2.69), (0.35, 0.18, 0.04))
    arches(m, (-1.1, 1.1), (-1.45, 1.55), 0.5, 0.45)
    lamps(m, -2.5, 1.2, 0.85)
    cab_details(m, 1.12, -1.85, -0.2, 1.0, 1.95, windscreen_z=-1.9)
    hazard_bumper(m, 2.7, 1.2, 0.62)
    m.box("steel", (0.0, 1.2, 2.5), (0.7, 0.5, 0.5))
    m.cyl("steel", (0.8, 1.9, 0.5), (0.8, 2.6, 0.5), 0.06, seg=8)  # exhaust stack
    return m


def vehicle_stair():
    m = Model("stair_truck")
    m.rbox("paint_white", (0, 0.95, -1.1), (2.5, 1.0, 4.4), 0.15)  # chassis
    m.rbox("paint_white", (0, 1.9, -2.2), (2.3, 1.2, 1.7), 0.18)  # cab
    m.rbox("glass", (0, 2.1, -2.23), (2.34, 0.6, 1.5), 0.1)
    # staircase (rises toward +z) with platform
    for k in range(11):
        m.box("steel", (0, 1.25 + k * 0.2, 0.45 + k * 0.28), (1.2, 0.07, 0.3))
    m.box("steel", (0, 3.55, 3.6), (1.4, 0.1, 1.2))
    for sgn in (-1, 1):
        m.cyl("paint_white", (sgn * 0.62, 1.4, 0.4), (sgn * 0.62, 3.1, 3.2), 0.035)
        m.cyl("paint_white", (sgn * 0.62, 2.4, 0.4), (sgn * 0.62, 4.1, 3.2), 0.035)
        m.cyl("paint_white", (sgn * 0.62, 3.55, 3.0), (sgn * 0.62, 4.15, 3.0), 0.035)
    m.box("paint_white", (0, 3.9, 4.18), (1.4, 0.8, 0.05))
    m.box("dark_plastic", (0, 3.62, 4.28), (1.4, 0.22, 0.22))  # rubber bumper at fuselage
    m.box("paint_white", (0, 2.4, 1.2), (0.06, 0.06, 0.06))
    wheels4(m, (-1.05, 1.05), (-2.1, 1.0), 0.5, 0.42)
    m.cyl("beacon_amber", (0, 3.1, -2.2), (0, 3.3, -2.2), 0.12)
    arches(m, (-1.05, 1.05), (-2.1, 1.0), 0.5, 0.42)
    lamps(m, -3.07, 1.15, 1.2)
    cab_details(m, 1.15, -2.9, -1.5, 1.35, 2.5, windscreen_z=-3.06)
    hazard_bumper(m, 1.1, 1.25, 0.8)
    for sgn in (-1, 1):
        m.box("steel", (sgn * 1.27, 0.7, -0.3), (0.05, 0.7, 2.2))  # outrigger / skirt
    return m


def vehicle_pax_bus():
    m = Model("pax_bus")
    m.rbox("paint_blue", (0, 1.65, 0), (2.8, 2.5, 11.4), 0.35)
    m.box("paint_white", (0, 2.9, 0), (2.7, 0.08, 11.2)) if False else None
    for k in range(5):
        m.rbox("glass", (1.39, 2.05, -4.3 + k * 2.0), (0.04, 1.05, 1.6), 0.15)
        m.rbox("glass", (-1.39, 2.05, -4.3 + k * 2.0), (0.04, 1.05, 1.6), 0.15)
    m.rbox("glass", (0, 2.05, -5.72), (2.4, 1.1, 0.06), 0.12)
    m.rbox("glass", (0, 2.05, 5.72), (2.4, 1.0, 0.06), 0.12)
    m.box("paint_white", (0, 0.85, 0), (2.82, 0.16, 11.42))
    for z in (-2.0, 3.2):
        m.box("dark_plastic", (1.41, 1.3, z), (0.02, 1.9, 1.4))
    m.box("dark_plastic", (0, 0.55, -5.7), (2.7, 0.35, 0.3))
    m.box("dark_plastic", (0, 0.55, 5.7), (2.7, 0.35, 0.3))
    wheels4(m, (-1.18, 1.18), (-3.7, 3.9), 0.52, 0.42)
    m.box("paint_grey", (0, 3.0, 0), (2.4, 0.2, 5.0))  # roof ac unit
    lamps(m, -5.86, 1.35, 0.9)
    lamps(m, 5.86, 1.35, 0.9, front=False)
    for z in (-2.0, 3.2):
        m.box("steel", (1.43, 1.3, z), (0.03, 1.9, 0.04)); m.box("steel", (-1.43, 1.3, z), (0.03, 1.9, 0.04))
    for sx in (-1, 1):
        m.cyl("steel", (sx * 1.35, 2.7, -5.7), (sx * 1.58, 2.45, -5.8), 0.012, seg=6)
        m.box("dark_plastic", (sx * 1.6, 2.45, -5.8), (0.05, 0.3, 0.16))
    m.box("beacon_amber", (0, 2.95, 5.4), (0.4, 0.1, 0.2))
    return m


def vehicle_bag_tractor():
    m = Model("bag_tractor")
    m.rbox("paint_yellow", (0, 0.8, 0.3), (1.6, 0.75, 2.4), 0.15)
    m.rbox("paint_yellow", (0, 1.5, -0.55), (1.5, 0.9, 1.2), 0.12)
    m.rbox("glass", (0, 1.6, -0.55), (1.52, 0.55, 1.05), 0.08)
    for x in (-0.7, 0.7):
        m.cyl("steel", (x, 1.95, -1.05), (x, 2.45, -1.05), 0.03) if False else m.cyl("steel", (x, 1.95, -1.1), (x, 2.2, -1.1), 0.03)
    m.box("paint_yellow", (0, 2.22, -0.5), (1.6, 0.08, 1.6))  # roof
    m.box("dark_plastic", (0, 0.5, -1.55), (1.6, 0.25, 0.2))
    m.box("steel", (0, 0.5, 1.6), (0.3, 0.2, 0.3))
    m.cyl("beacon_amber", (0, 2.26, -0.5), (0, 2.42, -0.5), 0.08)
    wheels4(m, (-0.72, 0.72), (-0.85, 1.05), 0.36, 0.32)
    arches(m, (-0.72, 0.72), (-0.85, 1.05), 0.36, 0.32)
    lamps(m, -1.66, 0.8, 0.8, wide=0.2)
    cab_details(m, 0.76, -1.05, -0.1, 1.0, 1.95, windscreen_z=-1.12)
    m.box("steel", (0, 0.45, 1.75), (0.2, 0.3, 0.4))
    return m


def vehicle_bag_cart():
    m = Model("bag_cart")
    m.rbox("steel", (0, 0.55, 0), (1.95, 0.12, 3.0), 0.03)
    m.box("paint_grey", (0, 0.9, 0), (1.9, 0.5, 0.06)) if False else None
    for sx in (-1, 1):
        m.box("paint_grey", (sx * 0.96, 0.85, 0), (0.05, 0.55, 3.0))
    m.box("paint_grey", (0, 0.85, 1.48), (1.9, 0.55, 0.05))
    m.box("steel", (0, 0.5, -1.9), (0.1, 0.1, 0.9))  # drawbar
    wheels4(m, (-0.88, 0.88), (-1.1, 1.1), 0.27, 0.2)
    return m


def vehicle_fuel():
    m = Model("fuel_truck")
    m.rbox("paint_white", (0, 1.0, -0.2), (2.55, 0.9, 7.6), 0.1)
    m.rbox("paint_white", (0, 2.0, -3.3), (2.4, 1.5, 1.9), 0.2)
    m.rbox("glass", (0, 2.2, -3.33), (2.44, 0.8, 1.7), 0.12)
    m.revolve("paint_white", [(-2.9, 0.78), (-2.7, 1.05), (-2.5, 1.12), (2.5, 1.12), (2.9, 1.05), (3.0, 0.78)], "z", (0, 2.45, 1.0), seg=28, scale=(1.05, 1.0))
    m.box("paint_red", (0, 1.7, 1.0), (2.58, 0.18, 5.9)) if False else None
    for z in (-1.0, 0.6, 2.2, 3.4):
        m.box("steel", (0, 3.58, z), (0.5, 0.1, 0.5)) if z == 0.6 else None
    m.box("paint_red", (0, 1.45, 4.0), (2.6, 0.5, 0.06))
    m.cyl("steel", (-1.1, 3.4, 0.6), (-1.1, 3.62, 0.6), 0.28)
    m.box("steel", (0, 1.35, 3.95), (1.8, 0.8, 0.5))  # rear panel
    m.box("paint_red", (1.3, 2.4, 1.0), (0.02, 0.28, 5.2))
    m.box("paint_red", (-1.3, 2.4, 1.0), (0.02, 0.28, 5.2))
    wheels4(m, (-1.12, 1.12), (-3.2, 1.3, 3.0), 0.52, 0.42)
    m.cyl("beacon_amber", (0, 3.15, -3.3), (0, 3.35, -3.3), 0.12)
    arches(m, (-1.12, 1.12), (-3.2, 1.3, 3.0), 0.52, 0.42)
    lamps(m, -4.27, 1.2, 1.0)
    cab_details(m, 1.2, -4.1, -2.5, 1.35, 2.85, windscreen_z=-4.2)
    hazard_bumper(m, 4.0, 1.25, 0.7)
    for z in (-0.6, 0.6, 1.8, 3.0):
        m.box("steel", (-1.1, 1.3, z), (0.05, 0.3, 0.5)); m.box("steel", (1.1, 1.3, z), (0.05, 0.3, 0.5))
    m.cyl("steel", (1.1, 2.45, -3.0), (1.1, 3.4, -3.2), 0.06, seg=8)
    for k in range(3):
        m.cyl("steel", (-1.1, 1.0 + k * 0.1, 4.0), (-1.1, 1.0 + k * 0.1, 4.3), 0.05, seg=8)  # hose couplings
    return m


def vehicle_loader():
    m = Model("cargo_loader")
    m.rbox("paint_blue", (0, 1.0, 0), (2.8, 0.9, 5.2), 0.15)
    m.rbox("paint_blue", (0, 1.85, 1.65), (2.4, 1.25, 1.7), 0.15)  # cab at rear
    m.rbox("glass", (0, 2.0, 1.7), (2.44, 0.65, 1.5), 0.1)
    m.box("steel", (0, 1.55, -1.7), (1.6, 0.8, 0.4))
    m.box("dark_plastic", (0, 0.5, -2.5), (2.6, 0.35, 0.25))
    wheels4(m, (-1.2, 1.2), (-1.8, 1.8), 0.55, 0.45)
    m.cyl("beacon_amber", (0, 2.5, 1.7), (0, 2.7, 1.7), 0.1)
    arches(m, (-1.2, 1.2), (-1.8, 1.8), 0.55, 0.45)
    lamps(m, -2.62, 1.3, 0.9)
    cab_details(m, 1.2, 2.5, 0.9, 1.3, 2.45, windscreen_z=2.58, front=False)
    hazard_bumper(m, -2.62, 1.3, 0.6)
    return m


def vehicle_loader_belt():
    """Conveyor belt; origin at the hinge end, extends toward -Z for 6 m."""
    m = Model("loader_belt")
    m.box("belt_rubber", (0, 0.0, -3.0), (1.05, 0.12, 6.0))
    for sx in (-1, 1):
        m.box("steel", (sx * 0.58, 0.14, -3.0), (0.07, 0.3, 6.0))
    for k in range(8):
        m.box("steel", (0, 0.07, -0.4 - k * 0.8), (1.0, 0.02, 0.05))
    m.box("steel", (0, -0.22, -3.0), (0.9, 0.3, 5.6))
    m.box("dark_plastic", (0, 0.1, -6.05), (1.3, 0.3, 0.2))
    return m


def vehicle_toilet():
    m = Model("toilet_truck")
    m.rbox("paint_green", (0, 1.0, 0), (2.4, 0.9, 5.6), 0.12)
    m.rbox("paint_green", (0, 2.0, -2.0), (2.3, 1.4, 1.7), 0.18)
    m.rbox("glass", (0, 2.2, -2.03), (2.34, 0.75, 1.5), 0.12)
    m.rbox("paint_white", (0, 2.0, 1.0), (2.2, 1.5, 2.8), 0.15)
    m.box("steel", (0, 2.9, 1.0), (1.6, 0.1, 2.0))
    m.cyl("steel", (1.2, 1.4, 2.4), (1.2, 1.4, 3.2), 0.08)
    wheels4(m, (-1.0, 1.0), (-2.0, 1.8), 0.5, 0.4)
    m.cyl("beacon_amber", (0, 2.75, -2.0), (0, 2.95, -2.0), 0.1)
    arches(m, (-1.0, 1.0), (-2.0, 1.8), 0.5, 0.4)
    lamps(m, -2.88, 1.15, 1.0)
    cab_details(m, 1.15, -2.8, -1.4, 1.3, 2.6, windscreen_z=-2.9)
    for k in range(3):
        m.box("steel", (1.12, 1.4 + k * 0.4, 1.0), (0.04, 0.05, 2.0))
    return m


def vehicle_deice():
    m = Model("deice_truck")
    m.rbox("paint_orange", (0, 1.05, 0.2), (2.6, 1.0, 7.4), 0.12)
    m.rbox("paint_orange", (0, 2.2, -3.0), (2.4, 1.5, 1.9), 0.18)
    m.rbox("glass", (0, 2.4, -3.04), (2.44, 0.8, 1.7), 0.12)
    m.box("steel", (0, 1.9, 1.0), (0.5, 1.5, 0.5))
    m.box("steel", (0, 3.3, -0.5), (0.4, 0.4, 5.0))  # boom (stowed)
    m.rbox("paint_white", (0, 3.9, -2.9), (1.6, 0.9, 1.2), 0.1)  # basket
    m.rbox("paint_orange", (0, 2.1, 2.5), (2.3, 1.1, 2.2), 0.1)  # fluid tank
    wheels4(m, (-1.15, 1.15), (-3.0, 1.0, 2.8), 0.55, 0.45)
    m.cyl("beacon_amber", (0, 3.4, -3.0), (0, 3.6, -3.0), 0.12)
    arches(m, (-1.15, 1.15), (-3.0, 1.0, 2.8), 0.55, 0.45)
    lamps(m, -3.97, 1.2, 1.1)
    cab_details(m, 1.2, -3.8, -2.2, 1.45, 2.9, windscreen_z=-3.95)
    hazard_bumper(m, 3.65, 1.3, 0.8)
    m.cyl("steel", (0, 3.55, -0.5), (0, 3.9, -2.8), 0.07, seg=8)
    m.cyl("steel", (0, 1.0, 1.0), (0, 1.9, 1.0), 0.12, seg=10)
    return m


def vehicle_fire():
    m = Model("fire_truck")
    m.rbox("paint_red", (0, 1.25, 0.6), (2.6, 1.3, 7.8), 0.15)
    m.rbox("paint_red", (0, 2.4, -3.3), (2.5, 1.7, 2.1), 0.2)
    m.rbox("glass", (0, 2.65, -3.36), (2.54, 0.85, 1.9), 0.12)
    m.rbox("paint_red", (0, 2.4, 0.6), (2.3, 1.4, 4.2), 0.1)
    m.revolve("steel", [(-0.9, 0.12), (-0.8, 0.2), (0.8, 0.2), (0.9, 0.12)], "y", (0, 3.1, 0.6), seg=12)
    m.cyl("steel", (0, 3.4, 0.6), (0, 3.55, -1.2), 0.12)  # roof monitor
    m.box("paint_white", (0, 1.3, 0.6), (2.62, 0.15, 7.8))
    m.box("steel", (1.3, 1.1, 1.0), (0.02, 0.8, 2.6))
    m.box("steel", (-1.3, 1.1, 1.0), (0.02, 0.8, 2.6))
    wheels4(m, (-1.2, 1.2), (-3.3, 1.4, 3.3), 0.62, 0.5)
    for dx in (-0.6, 0.6):
        m.box("light_red", (dx, 3.3, -3.9), (0.6, 0.1, 0.12))
    arches(m, (-1.2, 1.2), (-3.3, 1.4, 3.3), 0.62, 0.5)
    lamps(m, -4.38, 1.25, 1.3)
    cab_details(m, 1.25, -4.2, -2.4, 1.5, 3.1, windscreen_z=-4.35)
    hazard_bumper(m, 4.5, 1.3, 0.9)
    for k in range(4):
        m.box("paint_white", (1.31, 1.9 + (k % 2) * 0.9, -0.8 + k * 1.2), (0.03, 0.5, 0.9))  # roller shutters
        m.box("paint_white", (-1.31, 1.9 + (k % 2) * 0.9, -0.8 + k * 1.2), (0.03, 0.5, 0.9))
    for dx in (-0.4, 0.4):
        m.box("light_red", (dx, 2.2, 4.52), (0.5, 0.12, 0.03))
    return m


def vehicle_ambulance():
    m = Model("ambulance")
    m.rbox("paint_white", (0, 1.25, 0.9), (2.2, 1.7, 3.6), 0.18)
    m.rbox("paint_white", (0, 1.05, -1.5), (2.1, 1.0, 2.0), 0.18)
    m.rbox("glass", (0, 1.65, -1.9), (2.14, 0.65, 1.2), 0.1)
    m.box("paint_red", (1.12, 1.2, 0.9), (0.02, 0.28, 3.4))
    m.box("paint_red", (-1.12, 1.2, 0.9), (0.02, 0.28, 3.4))
    m.box("paint_red", (0, 2.15, 1.2), (0.2, 0.7, 0.2)) if False else None
    m.box("light_red", (0, 2.18, -0.9), (1.5, 0.12, 0.2))
    m.box("light_white", (0, 2.18, -0.7), (1.5, 0.08, 0.1))
    wheels4(m, (-0.98, 0.98), (-1.6, 1.8), 0.42, 0.3)
    lamps(m, -2.52, 1.05, 0.7)
    cab_details(m, 1.05, -2.3, -0.9, 0.8, 1.9, windscreen_z=-2.45)
    for sx in (-1, 1):
        m.box("steel", (sx * 1.12, 1.35, 1.4), (0.03, 1.0, 0.04))
    m.box("dark_plastic", (0, 1.4, 2.72), (1.8, 1.3, 0.04))  # rear doors
    for k in range(3):
        m.box("paint_red", (0, 0.9 + k * 0.28, 2.74), (1.2, 0.1, 0.02))
    return m


def vehicle_shuttle():
    m = Model("shuttle_van")
    m.rbox("paint_blue", (0, 1.45, 0), (2.4, 1.9, 6.4), 0.35)
    for k in range(4):
        m.rbox("glass", (1.21, 1.85, -2.2 + k * 1.5), (0.04, 0.8, 1.2), 0.1)
        m.rbox("glass", (-1.21, 1.85, -2.2 + k * 1.5), (0.04, 0.8, 1.2), 0.1)
    m.rbox("glass", (0, 1.9, -3.18), (2.1, 0.9, 0.06), 0.15)
    m.box("paint_white", (0, 0.8, 0), (2.42, 0.1, 6.4))
    m.box("dark_plastic", (0, 0.55, -3.15), (2.3, 0.3, 0.2))
    wheels4(m, (-1.0, 1.0), (-2.2, 2.0), 0.42, 0.3)
    lamps(m, -3.25, 1.1, 0.85)
    lamps(m, 3.25, 1.1, 0.85, front=False)
    cab_details(m, 1.2, -3.0, -1.6, 0.9, 2.4)
    return m


def vehicle_buggy():
    m = Model("crew_buggy")
    m.rbox("paint_white", (0, 0.65, 0.1), (1.25, 0.45, 2.3), 0.1)
    m.rbox("paint_white", (0, 0.95, 1.0), (1.2, 0.5, 0.8), 0.08)  # rear cargo bed
    m.box("seat_fabric", (0, 0.98, -0.1), (1.0, 0.1, 0.55))
    m.box("seat_fabric", (0, 1.3, 0.2), (1.0, 0.5, 0.08))
    for sx in (-1, 1):
        m.cyl("steel", (sx * 0.55, 0.9, -0.7), (sx * 0.55, 2.0, -0.7), 0.025)
        m.cyl("steel", (sx * 0.55, 0.9, 0.7), (sx * 0.55, 2.0, 0.7), 0.025)
    m.box("paint_white", (0, 2.03, 0.0), (1.3, 0.05, 1.7))
    m.box("steel", (0, 1.35, -0.95), (1.0, 0.04, 0.04))
    m.rbox("glass", (0, 1.45, -0.98), (1.0, 0.55, 0.04), 0.05)
    m.box("dark_plastic", (0, 0.4, -1.2), (1.2, 0.2, 0.15))
    m.cyl("beacon_amber", (0, 2.06, 0.5), (0, 2.18, 0.5), 0.06)
    wheels4(m, (-0.58, 0.58), (-0.75, 0.85), 0.3, 0.2)
    arches(m, (-0.58, 0.58), (-0.75, 0.85), 0.3, 0.2)
    lamps(m, -1.28, 0.6, 0.5, wide=0.18)
    m.box("steel", (0, 0.35, 1.3), (0.8, 0.06, 0.1))
    m.box("dark_plastic", (0, 0.92, -0.65), (0.5, 0.03, 0.4))  # dash / steering
    m.cyl("steel", (0.0, 1.0, -0.62), (0.0, 1.18, -0.5), 0.015, seg=6)
    return m


def person():
    m = Model("person")
    m.box("trousers", (-0.1, 0.45, 0), (0.15, 0.9, 0.2))
    m.box("trousers", (0.1, 0.45, 0), (0.15, 0.9, 0.2))
    m.rbox("hivis", (0, 1.25, 0), (0.44, 0.62, 0.26), 0.07)
    m.box("hivis", (-0.29, 1.25, 0), (0.1, 0.55, 0.12))
    m.box("hivis", (0.29, 1.25, 0), (0.1, 0.55, 0.12))
    m.revolve("skin", [(1.58, 0.001), (1.6, 0.1), (1.72, 0.12), (1.84, 0.1), (1.9, 0.001)], "y", (0, 0, 0), seg=14)
    m.box("hivis", (0, 1.9, 0.0), (0.26, 0.05, 0.28))  # helmet cap
    return m


def suitcases():
    m = Model("suitcase")
    m.rbox("suitcase_a", (0, 0.25, 0), (0.55, 0.5, 0.78), 0.06)
    m.box("steel", (0, 0.52, 0), (0.18, 0.04, 0.05))
    return m


def main():
    os.makedirs(OUT, exist_ok=True)
    meta = {}
    builders = []
    for name, S in SPECS.items():
        builders.append(build_airliner(name, S))
    builders.append(build_c172())
    import vehicles
    builders += vehicles.build_all()
    import tower_models
    builders += tower_models.build_all()
    import sfo_landmarks
    builders += sfo_landmarks.build_all()
    for m in builders:
        tris = m.write_glb(os.path.join(OUT, m.name + ".glb"))
        meta[m.name] = m.meta
        print(f"{m.name:14s} {tris:7d} tris")
    with open(os.path.join(OUT, "models.json"), "w") as f:
        json.dump(meta, f, indent=1)


if __name__ == "__main__":
    main()
