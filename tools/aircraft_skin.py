"""Watertight, z-fight-free surface builders for aircraft: grids whose *cells* carry a material (windows, panel lines, radome,
frames ...) so that every detail is part of the skin itself instead of an overlay floating a few millimetres above it."""
import math
import numpy as np
import make_models as mm
from make_models import norm


def grid_normals(P, closed, ref):
    ni, nj = P.shape[:2]
    core = P[:, : nj - 1] if closed else P
    di = np.gradient(core, axis=0)
    dj = (np.roll(core, -1, axis=1) - np.roll(core, 1, axis=1)) if closed else np.gradient(core, axis=1)
    n = np.cross(di, dj)
    ln = np.linalg.norm(n, axis=-1)
    good = [i for i in range(ni) if not np.all(ln[i] < 1e-9)]
    for i in range(ni):
        if np.all(ln[i] < 1e-9) and good:
            n[i] = n[min(good, key=lambda g: abs(g - i))]
    n = norm(n)
    if ref is not None:
        ref = np.asarray(ref, float)
        if np.einsum("ijk,ijk->", n, core - ref[:, None, :]) < 0:
            n = -n
    if closed:
        n = np.concatenate([n, n[:, :1]], axis=1)
    return n


def emit_cells(m, P, UV, cellmat, ref, closed=False, normals=None):
    """P (ni,nj,3) vertices, cellmat[(ni-1),(nj-1)] -> material name or None (hole)."""
    P = np.asarray(P, float)
    ni, nj = P.shape[:2]
    N = grid_normals(P, closed, ref) if normals is None else normals
    by = {}
    for i in range(ni - 1):
        for j in range(nj - 1):
            mt = cellmat[i][j]
            if mt is None:
                continue
            by.setdefault(mt, []).append((i, j))
    for mt, cells in by.items():
        remap, verts = {}, []
        tris = []
        def vid(i, j):
            k = i * nj + j
            if k not in remap:
                remap[k] = len(verts)
                verts.append(k)
            return remap[k]
        for (i, j) in cells:
            a, b, c, d = vid(i, j), vid(i + 1, j), vid(i + 1, j + 1), vid(i, j + 1)
            tris += [a, b, c, a, c, d]
        idx = np.array(verts)
        m.add_tris(mt, P.reshape(-1, 3)[idx], N.reshape(-1, 3)[idx], UV.reshape(-1, 2)[idx], tris)


def merge_sorted(vals, tol=1e-5):
    v = sorted(float(x) for x in vals)
    out = []
    for x in v:
        if not out or x - out[-1] > tol:
            out.append(x)
    return np.array(out)


def rrect(hw, hh, r, k=3):
    r = min(r, hw, hh)
    pts = []
    for (cx, cy, a0) in ((hw - r, hh - r, 0), (-hw + r, hh - r, 90), (-hw + r, -hh + r, 180), (hw - r, -hh + r, 270)):
        for i in range(k + 1):
            a = math.radians(a0 + 90 * i / k)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return np.array(pts)


def window_hole(m, fus, tc, thc, hw, hh, fo, depth=0.007, corner=0.085, k=3):
    """Window that replaces a skin cell: outer rect (4 grid corners, shared with the surrounding skin), rubber frame ring,
    recessed glass with reveal walls.  hw/hh = glass half size (m); fo = frame width.  Positions come from fus.point on the
    real skin so nothing floats and nothing cracks.  tc = station, thc = angle of the window centre."""
    R = fus.W / 2 * fus.scale(tc)
    L = fus.L

    def S(du, dv, off=0.0):          # du along the fuselage (m), dv around (m, along the arc)
        p = fus.point(tc + du / L, thc + dv / R, off)
        c = np.array([0.0, fus.cy(tc + du / L), p[2]])
        nn = norm(p - c) if True else None
        return p, nn
    Hw, Hh = hw + fo, hh + fo
    outer = [(Hw, Hh), (-Hw, Hh), (-Hw, -Hh), (Hw, -Hh)]
    OC = [S(u, v) for (u, v) in outer]
    Q = rrect(hw, hh, corner, k)
    QP = [S(u, v) for (u, v) in Q]
    QG = [S(u, v, -depth) for (u, v) in Q]
    n = len(Q)
    per = k + 1
    # ring: outer rect corners <-> inner rounded outline
    tri = []
    for g in range(4):
        c0 = OC[g]
        for i in range(per - 1):
            a, b = QP[g * per + i], QP[g * per + i + 1]
            tri.append((c0, a, b))
        last = QP[g * per + per - 1]
        first_next = QP[((g + 1) % 4) * per]
        tri.append((c0, last, first_next))
        tri.append((c0, first_next, OC[(g + 1) % 4]))
    for (a, b, c) in tri:
        m.add_tris("rubber_seal", [a[0], b[0], c[0]], [a[1], b[1], c[1]], [(0, 0)] * 3, [0, 1, 2])
    # reveal wall between rim and recessed glass
    ctr = np.mean([q[0] for q in QP], 0)
    for i in range(n):
        j = (i + 1) % n
        e = QP[j][0] - QP[i][0]
        wn = norm(np.cross(e, QP[i][1]))
        if np.dot(wn, ctr - QP[i][0]) < 0:
            wn = -wn
        for sg in (1, -1):
            m.add_tris("rubber_seal", [QP[i][0], QP[j][0], QG[j][0], QG[i][0]], [wn * sg] * 4, [(0, 0)] * 4, [0, 1, 2, 0, 2, 3])
    for i in range(1, n - 1):
        m.add_tris("light_cabin", [QG[0][0], QG[i][0], QG[i + 1][0]], [QG[0][1], QG[i][1], QG[i + 1][1]], [(0, 0)] * 3, [0, 1, 2])


def fus_normals(fus, ts, ths, e_t=2e-4, e_a=2e-3):
    N = np.zeros((len(ts), len(ths), 3))
    pm = fus.point(0.5, 0.0)
    cref = np.array([0.0, fus.cy(0.5), pm[2]])
    for i, t in enumerate(ts):
        ta, tb = max(t - e_t, 0.0), min(t + e_t, 1.0)
        for j, th in enumerate(ths):
            p = fus.point(t, th)
            dt = fus.point(tb, th) - fus.point(ta, th)
            da = fus.point(t, th + e_a) - fus.point(t, th - e_a)
            n = np.cross(dt, da)
            c = np.array([0.0, fus.cy(t), p[2]])
            r = p - c
            if np.linalg.norm(n) < 1e-10:
                n = p - cref
            else:
                sgn = np.dot(n, r) / max(np.linalg.norm(n) * np.linalg.norm(r), 1e-12)
                if abs(sgn) < 0.05:          # near the nose / tail tip the radial test is meaningless: use the body centroid instead
                    sgn = np.dot(n, p - cref)
                if sgn < 0:
                    n = -n
            N[i, j] = n / max(np.linalg.norm(n), 1e-12)
    return N


def fus_grid(m, fus, ts, ths, cls, closed_ring=False, refine=0):
    """Emit a fuselage patch over stations ts and angles ths; cls(tc, thc) -> material or None per cell.  UV = (t, theta/2pi).
    refine = k > 1: every cell whose 8-neighbourhood contains another material is re-emitted as a k x k sub-grid classified
    individually, so pane / frame / paint boundaries are k times finer than the base grid (crisp, not stair-stepped)."""
    ts, ths = np.asarray(ts), np.asarray(ths)
    P = np.array([[fus.point(t, th) for th in ths] for t in ts])
    UV = np.zeros(P.shape[:2] + (2,))
    UV[:, :, 0] = ts[:, None]
    UV[:, :, 1] = (ths / (2 * math.pi))[None, :]
    N = fus_normals(fus, ts, ths)
    cm = [[cls(0.5 * (ts[i] + ts[i + 1]), 0.5 * (ths[j] + ths[j + 1])) for j in range(len(ths) - 1)] for i in range(len(ts) - 1)]
    sub = []
    if refine and refine > 1:
        ni, nj = len(ts) - 1, len(ths) - 1
        for i in range(ni):
            for j in range(nj):
                c0 = cm[i][j]
                nb = [cm[ii][jj] for (ii, jj) in ((i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)) if 0 <= ii < ni and 0 <= jj < nj]
                if any(c != c0 for c in nb) and ({c0} | set(nb)) & {"glass", "rubber_seal"}:
                    sub.append((i, j))
        for (i, j) in sub:
            cm[i][j] = None
    emit_cells(m, P, UV, cm, None, closed=False, normals=N)
    for (i, j) in sub:
        k = refine
        tsub = np.linspace(ts[i], ts[i + 1], k + 1)
        asub = np.linspace(ths[j], ths[j + 1], k + 1)
        Ps = np.array([[fus.point(t, th) for th in asub] for t in tsub])
        UVs = np.zeros(Ps.shape[:2] + (2,))
        UVs[:, :, 0] = tsub[:, None]
        UVs[:, :, 1] = (asub / (2 * math.pi))[None, :]
        Ns = fus_normals(fus, tsub, asub)
        cms = [[cls(0.5 * (tsub[a_] + tsub[a_ + 1]), 0.5 * (asub[b_] + asub[b_ + 1])) for b_ in range(k)] for a_ in range(k)]
        emit_cells(m, Ps, UVs, cms, None, closed=False, normals=Ns)


def st_at(st, u):
    n = len(st) - 1
    f = min(max(u, 0.0), 1.0) * n
    i = min(int(f), n - 1)
    w = f - i
    a, b = st[i], st[i + 1]
    L = lambda x, y: np.array(x, float) * (1 - w) + np.array(y, float) * w
    up = norm(L(a.get("up", (0, 1, 0)), b.get("up", (0, 1, 0))))
    return dict(p=tuple(L(a["p"], b["p"])), c=a["c"] * (1 - w) + b["c"] * w, t=a["t"] * (1 - w) + b["t"] * w, up=tuple(up),
                twist=a.get("twist", 0) * (1 - w) + b.get("twist", 0) * w)


def hd_loft(m, mat, st, u0, u1, c0, c1, mirror, n=34, cf_lines=(), rects=(), fills=(), lw_cf=0.0035, lw_u=0.0005,
            close_root=True, close_tip=True, ustep=None):
    """Lofted wing/tail section over wing stations st between span fractions u0..u1 and chord fractions c0..c1.
    Panel lines (cf_lines = [(cf, side)] side 0 both / +1 upper / -1 lower), outline rects (u0,u1,cf0,cf1,side) and filled
    patches (u0,u1,cf0,cf1,side,mat) are cells of the same surface: no overlay, no z-fight."""
    nst = len(st) - 1
    us = [u0, u1] + [k / nst for k in range(nst + 1) if u0 + 1e-6 < k / nst < u1 - 1e-6]
    if ustep:
        us += list(np.arange(u0, u1, ustep))
    for (a0, a1, _, _, _) in rects:
        for x in (a0, a1):
            us += [x - lw_u, x + lw_u]
    for f in fills:
        us += [f[0], f[1]]
    us = merge_sorted([min(max(x, u0), u1) for x in us], 1e-7)
    beta = np.linspace(0, math.pi, n)
    cfs = list(c0 + (c1 - c0) * 0.5 * (1 - np.cos(beta)))
    for (cf, sd) in cf_lines:
        cfs += [cf - lw_cf, cf + lw_cf]
    for (_, _, a, b, _) in rects:
        for x in (a, b):
            cfs += [x - lw_cf, x + lw_cf]
    for f in fills:
        cfs += [f[2], f[3]]
    cfs = merge_sorted([min(max(x, c0), c1) for x in cfs], 1e-6)
    nc = len(cfs)
    zhat = np.array([0, 0, 1.0])
    # ring ordering: upper LE->TE, then lower TE->LE (TE point not duplicated when c1 ~ 1)
    ring = [(cf, 1) for cf in cfs] + [(cf, -1) for cf in cfs[::-1][(1 if c1 >= 0.9999 else 0):]]
    ring.append(ring[0])
    P = np.zeros((len(us), len(ring), 3))
    UV = np.zeros(P.shape[:2] + (2,))
    refs = []
    for i, u in enumerate(us):
        s = st_at(st, u)
        zz, uu = _frame(s)
        for j, (cf, sd) in enumerate(ring):
            yc, yt = _afy(s["t"], cf)
            p = np.array(s["p"], float) + s["c"] * cf * zz + s["c"] * (yc + sd * yt) * uu
            P[i, j] = p * np.array([-1, 1, 1]) if mirror else p
            bt = math.acos(max(-1.0, min(1.0, 1 - 2 * (cf - c0) / max(c1 - c0, 1e-9))))
            UV[i, j] = ((u - u0) / max(u1 - u0, 1e-9), (0.5 * bt / math.pi) if sd > 0 else (1 - 0.5 * bt / math.pi))
        mid = (c0 + c1) / 2
        rp = np.array(s["p"], float) + zhat * s["c"] * mid
        refs.append(rp * np.array([-1, 1, 1]) if mirror else rp)
    UV[:, -1] = UV[:, 0]
    # cell classification
    def classify(uc, cfc, sd):
        for (cf, sdl) in cf_lines:
            if (sdl == 0 or sdl == sd) and abs(cfc - cf) < lw_cf * 1.05:
                return "panel_line"
        for (a0, a1, b0, b1, sdr) in rects:
            if sdr != 0 and sdr != sd:
                continue
            outer = (a0 - lw_u * 1.05 <= uc <= a1 + lw_u * 1.05) and (b0 - lw_cf * 1.05 <= cfc <= b1 + lw_cf * 1.05)
            inner = (a0 + lw_u * 1.05 < uc < a1 - lw_u * 1.05) and (b0 + lw_cf * 1.05 < cfc < b1 - lw_cf * 1.05)
            if outer and not inner:
                return "panel_line"
        for (a0, a1, b0, b1, sdf, fm) in fills:
            if (sdf == 0 or sdf == sd) and a0 <= uc <= a1 and b0 <= cfc <= b1:
                return fm
        return mat
    cm = []
    for i in range(len(us) - 1):
        row = []
        uc = 0.5 * (us[i] + us[i + 1])
        for j in range(len(ring) - 1):
            (ca, sa), (cb, sb) = ring[j], ring[j + 1]
            if sa != sb:
                row.append(mat)      # LE / front-face closing cells
                continue
            row.append(classify(uc, 0.5 * (ca + cb), sa))
        cm.append(row)
    emit_cells(m, P, UV, cm, np.array(refs), closed=True)

    def cap(rg, outward):
        rg = rg[:-1]
        ctr = rg.mean(0)
        for k in range(len(rg)):
            a, b = rg[k], rg[(k + 1) % len(rg)]
            m.add_tris(mat, [ctr, a, b], [norm(outward)] * 3, [(0, 0)] * 3, [0, 1, 2])
    if len(P) >= 2:
        if close_tip:
            cap(P[-1], P[-1][:-1].mean(0) - P[-2][:-1].mean(0))
        if close_root:
            cap(P[0], P[0][:-1].mean(0) - P[1][:-1].mean(0))


def _frame(s):
    up = norm(np.array(s.get("up", (0, 1, 0)), float))
    zhat = np.array([0, 0, 1.0])
    tw = math.radians(s.get("twist", 0.0))
    ax = np.cross(up, zhat)
    return mm._rot(zhat, tw, ax), mm._rot(up, tw, ax)


def _afy(t, x, mc=0.015, p=0.4):
    x = float(np.clip(x, 0.0, 1.0))
    yt = 5 * t * (0.2969 * math.sqrt(x) - 0.1260 * x - 0.3516 * x ** 2 + 0.2843 * x ** 3 - 0.1036 * x ** 4)
    yc = mc / p ** 2 * (2 * p * x - x * x) if x < p else mc / (1 - p) ** 2 * ((1 - 2 * p) + 2 * p * x - x * x)
    return yc, yt


def hd_wing_piece(m, mat, st, u0, u1, c0, c1, mirror, grp=None, ch=None, k=1.0, name=None, hinge_c=None, n=34, **kw):
    if grp is None:
        hd_loft(m, mat, st, u0, u1, c0, c1, mirror, n=n, **kw)
        return
    sub = mm.interp_stations(st, u0, u1)
    piv, ax = mm.hinge(sub, c0 if hinge_c is None else hinge_c, mirror)
    with m.group(name, ch, piv, ax, k):
        hd_loft(m, mat, st, u0, u1, c0, c1, mirror, n=n, **kw)


def revolve_segs(m, prof, mats, c, seg=48, axis="z", rot0=0.0):
    """Surface of revolution whose profile segments each carry their own material (shared vertices => watertight, no overlay)."""
    prof = np.asarray(prof, float)
    ni = len(prof)
    th = rot0 + np.linspace(0, 2 * math.pi, seg + 1)
    P = np.zeros((ni, seg + 1, 3))
    for i, (a, r) in enumerate(prof):
        ct, st_ = np.cos(th) * r, np.sin(th) * r
        P[i] = np.stack([c[0] + ct, c[1] + st_, np.full_like(th, c[2] + a)], -1)
    ref = np.array([(c[0], c[1], c[2] + a) for a, r in prof])
    UV = np.zeros((ni, seg + 1, 2))
    UV[:, :, 0] = np.linspace(0, 1, ni)[:, None]
    UV[:, :, 1] = np.linspace(0, 1, seg + 1)[None, :]
    cm = [[mats[i]] * seg for i in range(ni - 1)]
    emit_cells(m, P, UV, cm, ref, closed=True)


def revolve_mask(m, prof, c, seg, cls, rot0=0.0):
    """Revolve with a per-cell material function cls(i, j, ang) (i = profile segment, j = column)."""
    prof = np.asarray(prof, float)
    ni = len(prof)
    th = rot0 + np.linspace(0, 2 * math.pi, seg + 1)
    P = np.zeros((ni, seg + 1, 3))
    for i, (a, r) in enumerate(prof):
        P[i] = np.stack([c[0] + np.cos(th) * r, c[1] + np.sin(th) * r, np.full_like(th, c[2] + a)], -1)
    ref = np.array([(c[0], c[1], c[2] + a) for a, r in prof])
    UV = np.zeros((ni, seg + 1, 2))
    UV[:, :, 0] = np.linspace(0, 1, ni)[:, None]
    UV[:, :, 1] = np.linspace(0, 1, seg + 1)[None, :]
    cm = [[cls(i, j, 0.5 * (th[j] + th[j + 1])) for j in range(seg)] for i in range(ni - 1)]
    emit_cells(m, P, UV, cm, ref, closed=True)
