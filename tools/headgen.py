"""Sculpted heads + strand-lock hair for tools/people.py.

The head is ONE continuous surface: a (latitude, longitude) grid, densest over the face, whose points are a tapered
ellipsoid pushed in / out along its normal by a sum of Gaussian "sculpting" features (brow ridge, eye sockets + lid
rims, nose bridge / tip / alae, cheek bones + hollows, nasolabial folds, lips, mentolabial groove, chin, jaw angle,
temples).  Eyes are real spheres (sclera + limbus + iris + pupil), ears are rim-and-concha shells, lips / brows are
thin decal patches that follow the same surface.

Hair is a dark under-layer that follows the scalp inside a style-specific hairline, covered by a few hundred tapered
flat locks that are integrated across the head surface by a flow field (crown whorl / side parting / pulled back to a
tie), so the silhouette is clumpy and layered instead of a smooth cap.

Everything is in model space (figure faces -Z, head centre CEN)."""
import math
import numpy as np

CEN = np.array([0.0, 1.69, 0.0])
KY = 0.80                                # vertical squash applied to the feature table (head height 0.234 m)
A, B, CZ = 0.079, 0.146 * KY, 0.098          # half width / half height / half depth of the cranium


def sm(a, b, x):
    t = np.clip((np.asarray(x, np.float64) - a) / (b - a), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def unit(v):
    v = np.asarray(v, np.float64)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


class HeadShape:
    def __init__(self, female=False, wx=1.0):
        self.fem = female
        self.wx = wx * (0.94 if female else 1.0)
        self.feats = []
        f = self._feat
        k = 0.92 if female else 1.0          # female: softer relief, smaller jaw / chin
        # --- brow / forehead
        f((0.032, 0.026, -0.090), (0.030, 0.008, 0.020), 0.0050 * k)       # brow ridge
        f((0.0, 0.024, -0.092), (0.012, 0.008, 0.020), 0.0030 * k)         # glabella
        f((0.0, 0.050, -0.088), (0.055, 0.030, 0.030), 0.0022)             # forehead fullness
        f((0.071, 0.030, -0.040), (0.012, 0.020, 0.030), -0.0030)          # temple hollow
        # --- eyes: socket, lid rims, under-eye
        f((0.033, 0.000, -0.088), (0.017, 0.012, 0.020), -0.0045, raw=True)
        f((0.033, 0.0100, -0.087), (0.0145, 0.0050, 0.015), 0.0038, raw=True)          # upper lid
        f((0.033, -0.0105, -0.087), (0.0135, 0.0036, 0.015), 0.0020, raw=True)         # lower lid
        f((0.033, -0.017, -0.086), (0.015, 0.005, 0.016), 0.0014, raw=True)            # under-eye fullness
        # --- nose
        f((0.0, -0.004, -0.096), (0.0085, 0.026, 0.022), 0.0098)            # bridge
        f((0.0, -0.030, -0.101), (0.0115, 0.0115, 0.015), 0.0155 * k)       # tip
        f((0.0135, -0.034, -0.095), (0.0075, 0.0075, 0.012), 0.0068 * k)    # alae
        f((0.0, -0.0445, -0.097), (0.016, 0.0045, 0.012), -0.0048)          # underside groove
        f((0.0066, -0.0425, -0.097), (0.0035, 0.0030, 0.008), -0.0042)      # nostril hollows
        # --- cheeks / folds
        f((0.050, -0.020, -0.070), (0.020, 0.018, 0.030), 0.0044)           # cheek bone
        f((0.046, -0.058, -0.058), (0.018, 0.016, 0.026), -0.0022)          # cheek hollow
        f((0.029, -0.052, -0.085), (0.0065, 0.022, 0.012), -0.0013)         # nasolabial fold
        # --- mouth
        f((0.0, -0.058, -0.092), (0.004, 0.007, 0.010), -0.0020)            # philtrum
        f((0.0, -0.0705, -0.088), (0.018, 0.0046, 0.012), 0.0058 * (1.15 if female else 1.0))   # upper lip
        f((0.0, -0.0865, -0.088), (0.017, 0.0056, 0.013), 0.0066 * (1.2 if female else 1.0))    # lower lip
        f((0.0, -0.0778, -0.090), (0.023, 0.0017, 0.010), -0.0034)          # mouth line
        f((0.027, -0.080, -0.082), (0.005, 0.005, 0.010), -0.0022)          # mouth corners
        f((0.0, -0.099, -0.086), (0.014, 0.0040, 0.010), -0.0032)           # mentolabial groove
        # --- chin / jaw
        f((0.0, -0.119, -0.080), (0.018, 0.014, 0.020), 0.0075 * k)
        f((0.063, -0.093, 0.015), (0.014, 0.020, 0.025), (0.0030 if female else 0.0045))   # jaw angle

    def _feat(self, c, s, a, raw=False):
        if not raw:
            c = (c[0], c[1] * KY, c[2])
            s = (s[0], s[1] * KY, s[2])
        self.feats.append((c, s, a))
        if abs(c[0]) > 1e-6:
            self.feats.append(((-c[0], c[1], c[2]), s, a))

    # ---- base tapered ellipsoid ------------------------------------------------------------------------------
    def base(self, th, ph):
        ct, st = np.cos(th), np.sin(th)
        dx, dy, dz = ct * np.sin(ph), st, -ct * np.cos(ph)
        t = sm(0.0, 1.0, np.clip((-0.10 - dy) / 0.9, 0.0, 1.0))
        kx = 1.0 - (0.20 if self.fem else 0.15) * t
        front = dz < 0
        az = np.abs(dz)
        zf = np.where(front, az ** 0.86, az)
        kz = np.where(front, 1.0 - 0.14 * t, 1.0 + 0.06 * sm(-0.2, 0.4, dy) * (1.0 - t))
        return np.stack([A * self.wx * kx * dx, B * dy, CZ * kz * zf * np.sign(dz)], -1)

    def disp(self, p):
        d = np.zeros(p.shape[:-1])
        for c, s, a in self.feats:
            q = (p - np.array(c)) / np.array(s)
            d += a * np.exp(-np.sum(q * q, axis=-1))
        return d

    def normal(self, th, ph):
        e = 1e-3
        pt = self.base(np.clip(th + e, -1.5707, 1.5707), ph) - self.base(np.clip(th - e, -1.5707, 1.5707), ph)
        pp = self.base(th, ph + e) - self.base(th, ph - e)
        n = unit(np.cross(pp, pt))
        p = self.base(th, ph)
        out = np.sum(n * p, axis=-1, keepdims=True) < 0
        return np.where(out, -n, n)

    def surf(self, th, ph, off=0.0):
        """Displaced surface point (model space) + base normal."""
        th = np.asarray(th, np.float64)
        ph = np.asarray(ph, np.float64)
        th, ph = np.broadcast_arrays(th, ph)
        p = self.base(th, ph)
        n = self.normal(th, ph)
        d = self.disp(p) + off
        return CEN + p + n * d[..., None], n

    def params_xy(self, x, y):
        """Approximate (theta, phi) of the frontal surface point above local (x, y)."""
        th = np.arcsin(np.clip(np.asarray(y, np.float64) / B, -0.98, 0.98))
        ct = np.cos(th)
        t = sm(0.0, 1.0, np.clip((-0.10 - np.sin(th)) / 0.9, 0.0, 1.0))
        kx = 1.0 - (0.20 if self.fem else 0.15) * t
        ph = np.arcsin(np.clip(np.asarray(x, np.float64) / (A * self.wx * kx * ct + 1e-9), -0.98, 0.98))
        return th, ph


def hairline_theta(ph, style, fem):
    """Latitude (rad) of the hairline at longitude ph (0 = forehead centre, +-pi = nape)."""
    a = np.abs(np.degrees(((np.asarray(ph) + np.pi) % (2 * np.pi)) - np.pi))
    xs = [0, 20, 45, 62, 78, 100, 112, 130, 150, 180]
    ys = [24, 22, 16, 11, 9, 9, -4, -28, -36, -38]
    if style == "bald":
        ys = [60, 60, 60, 12, 6, 6, 0, -10, -16, -18]
    elif style in ("ponytail", "bun"):
        ys = [26, 24, 18, 13, 10, 9, -2, -22, -30, -32]
    return np.radians(np.interp(a, xs, ys))


# ---------------------------------------------------------------------------------------------------------------
def _axis(lo, hi, step):
    n = max(2, int(round((hi - lo) / step)) + 1)
    return np.linspace(lo, hi, n)


def build_head(m, skin, hair, style, iris, female, seed=1, scale_x=1.0, hair_u=None, vol=1.0):
    rng = np.random.default_rng(seed)
    hs = HeadShape(female, scale_x)
    ref_row = lambda n: np.tile(CEN, (n, 1))
    # ---- skull + face surface: dense over the face, coarse over the back of the head -------------------------
    d = np.pi / 180.0
    TH = np.unique(np.concatenate([_axis(-90, -46, 9.0), _axis(-46, 30, 2.4), _axis(30, 90, 10.0)])) * d
    PH_f = _axis(-66, 66, 2.4)
    PH = np.unique(np.concatenate([_axis(-180, -66, 10.0), PH_f, _axis(66, 180, 10.0)])) * d
    P, _ = hs.surf(TH[:, None], PH[None, :])
    m.grid(skin, P, closed=True, ref=ref_row(len(TH)))

    # ---- eyes ---------------------------------------------------------------------------------------------
    for sx in (-1, 1):
        c = CEN + np.array([sx * 0.0325, 0.0, -0.0760])
        sphere(m, "eye_white", c, 0.0114, 10)
        for mat, rad, ang, lift in (("iris_dark", 0.0117, 29.0, 0.0), (iris, 0.0118, 25.0, 0.0001), ("pupil", 0.0119, 10.5, 0.0002)):
            cap(m, mat, c, rad + lift, ang)
    # ---- ears -----------------------------------------------------------------------------------------------
    for sx in (-1, 1):
        ear(m, skin, sx, female)
    # ---- lips + mouth line decals ----------------------------------------------------------------------------
    decal(m, hs, "lips", 0.0, -0.0705 * KY, 0.0178, 0.0046 * KY, 0.0005)
    decal(m, hs, "lips", 0.0, -0.0868 * KY, 0.0168, 0.0057 * KY, 0.0005)
    decal(m, hs, "mouth_dark", 0.0, -0.0782 * KY, 0.0215, 0.00095 * KY, 0.0009)
    # ---- eyebrows --------------------------------------------------------------------------------------------
    brow_mat = hair if hair != "hair_grey" else "hair_grey"
    for sx in (-1, 1):
        xs = np.linspace(0.011, 0.058, 16)
        arch = KY * (0.0225 + 0.0075 * np.sin(np.pi * np.clip((xs - 0.011) / 0.050, 0, 1) * 0.92) - 0.0016 * (xs > 0.05))
        wid = KY * np.interp(xs, [0.011, 0.03, 0.058], [0.0072, 0.0060, 0.0028]) * (0.85 if female else 1.0)
        rows = []
        for r in (-1.0, -0.33, 0.33, 1.0):
            th, ph = hs.params_xy(sx * xs, arch + r * wid * 0.5)
            lift = 0.0009 + 0.0006 * (1.0 - abs(r))
            pts, _ = hs.surf(th, ph, lift)
            rows.append(pts)
        m.grid(brow_mat, np.stack(rows, 0), ref=ref_row(4))

    # ---- hair ---------------------------------------------------------------------------------------------------
    build_hair(m, hs, hair, hair_u or (hair + "_u"), style, female, rng, vol)


# ---------------------------------------------------------------------------------------------------------------
def sphere(m, mat, c, r, seg=12):
    th = np.linspace(-np.pi / 2, np.pi / 2, seg + 1)
    ph = np.linspace(0, 2 * np.pi, 2 * seg + 1)
    P = np.stack([r * np.cos(th)[:, None] * np.sin(ph)[None, :], r * np.sin(th)[:, None] * np.ones_like(ph)[None, :],
                  -r * np.cos(th)[:, None] * np.cos(ph)[None, :]], -1) + c
    m.grid(mat, P, closed=True, ref=np.tile(c, (len(th), 1)))


def cap(m, mat, c, r, ang_deg, seg=14):
    """Spherical cap centred on the -Z pole of a sphere (iris / limbus / pupil)."""
    a = np.radians(np.linspace(0.0, ang_deg, 4))
    ph = np.linspace(0, 2 * np.pi, seg + 1)
    P = np.stack([r * np.sin(a)[:, None] * np.cos(ph)[None, :], r * np.sin(a)[:, None] * np.sin(ph)[None, :],
                  -r * np.cos(a)[:, None] * np.ones_like(ph)[None, :]], -1) + c
    m.grid(mat, P, closed=True, ref=np.tile(c, (len(a), 1)))


def ear(m, skin, sx, female):
    """Rim + concha shell standing off the side of the head, tilted back a little."""
    s = 0.92 if female else 1.0
    cy, cz = -0.004, 0.014
    nu, nv = 8, 20
    u = np.linspace(0.0, 1.0, nu)[:, None]
    v = np.linspace(0.0, 2 * np.pi, nv + 1)[None, :]
    ry, rz = 0.031 * s, 0.0185 * s
    shape = 1.0 + 0.10 * np.cos(v) * (1 - u)                      # pear shape: wider at the top lobe
    y = cy + ry * u * np.cos(v) * shape
    z = cz + rz * u * np.sin(v) + 0.011 * (y - cy) / ry * 0.55     # tilted back at the top
    z = z + 0.0 * u
    rim = np.exp(-((u - 0.92) / 0.10) ** 2)
    bowl = -0.0042 * np.clip(1 - u / 0.52, 0, 1) ** 1.2            # concha dip
    ridge = 0.0045 * np.exp(-((u - 0.55) / 0.10) ** 2) * (np.cos(v) > -0.3)   # anti-helix ridge
    lobe = -0.0035 * np.clip(-np.cos(v), 0, 1) * u ** 2            # lobe thins out at the bottom
    x = 0.0775 * (1 - 0.1 * (u ** 4)) + 0.0042 + 0.0085 * rim + bowl + ridge + lobe
    P = np.stack([sx * x + 0 * v, y + 0 * v, z], -1) + CEN
    P[..., 0] = np.where(np.isfinite(P[..., 0]), P[..., 0], 0)
    m.grid(skin, P, closed=True, flip=(sx < 0))
    # back face so the shell is closed (thin) from behind
    P2 = P.copy()
    P2[..., 0] = sx * (np.abs(P[..., 0] - CEN[0]) - 0.0028 - 0.0016 * (1 - u)) + CEN[0] * 0
    m.grid(skin, P2, closed=True, flip=(sx > 0))


def decal(m, hs, mat, x0, y0, hx, hy, lift, nr=4, nv=16):
    """Elliptical patch lying on the face surface (local x/y of the centre, half extents hx / hy)."""
    r = np.linspace(0.0, 1.0, nr)[:, None]
    v = np.linspace(0.0, 2 * np.pi, nv + 1)[None, :]
    # squarer-than-ellipse outline for lips: r^0.9 stretch along x
    x = x0 + hx * r * np.cos(v)
    y = y0 + hy * r * np.sin(v)
    th, ph = hs.params_xy(x, y)
    P, _ = hs.surf(th, ph, lift)
    m.grid(mat, P, closed=True, ref=np.tile(CEN, (nr, 1)))


# ---------------------------------------------------------------------------------------------------------------
def _frame_deriv(hs, th, ph):
    e = 1e-3
    pt = hs.base(np.clip(th + e, -1.5707, 1.5707), ph) - hs.base(np.clip(th - e, -1.5707, 1.5707), ph)
    pp = hs.base(th, ph + e) - hs.base(th, ph - e)
    return pt / (2 * e), pp / (2 * e)


def step_surface(hs, th, ph, flow3, ds):
    """Move (th, ph) a distance ds along the surface in the (tangent-projected) direction flow3."""
    p = hs.base(th, ph)
    n = hs.normal(th, ph)
    f = flow3 - n * np.sum(flow3 * n, axis=-1, keepdims=True)
    f = unit(f)
    pt, pp = _frame_deriv(hs, th, ph)
    a11 = np.sum(pt * pt, -1)
    a12 = np.sum(pt * pp, -1)
    a22 = np.sum(pp * pp, -1) + 1e-9
    b1 = np.sum(pt * f, -1)
    b2 = np.sum(pp * f, -1)
    det = a11 * a22 - a12 * a12 + 1e-18
    dth = (b1 * a22 - b2 * a12) / det
    dph = (a11 * b2 - a12 * b1) / det
    th2 = np.clip(th + ds * dth, -1.5, 1.5)
    ph2 = ph + ds * dph
    return th2, ph2


def lock_tube(m, mat, pts, nrm, w, t, sides=4):
    """Sweep a flat elliptical section (width w, thickness t per station) along a polyline."""
    k = len(pts)
    T = np.zeros_like(pts)
    T[1:-1] = pts[2:] - pts[:-2]
    T[0] = pts[1] - pts[0]
    T[-1] = pts[-1] - pts[-2]
    T = unit(T)
    S = unit(np.cross(T, nrm))
    N = unit(np.cross(S, T))
    ang = np.linspace(0.0, 2 * np.pi, sides + 1)
    ring = (pts[:, None, :] + S[:, None, :] * (w[:, None, None] * np.cos(ang)[None, :, None]) +
            N[:, None, :] * (t[:, None, None] * np.sin(ang)[None, :, None]))
    m.grid(mat, ring, closed=True, ref=pts)


def build_hair(m, hs, hair, hair_u, style, female, rng, vol):
    d = np.pi / 180.0
    # ---- under-layer: follows the scalp inside the hairline -----------------------------------------------
    nu = 8
    PHs = np.linspace(-np.pi, np.pi, 81)
    th_h = hairline_theta(PHs, style, female)
    top = np.radians(90.0)
    if style == "bald":
        top = np.radians(14.0)
        th_h = np.where(np.abs(PHs) < np.radians(70), top, th_h)
    u = np.linspace(0.0, 1.0, nu)[:, None]
    TH = th_h[None, :] + u * (top - th_h[None, :])
    cap_off = {"short": 0.0030, "side": 0.0040, "ponytail": 0.0032, "bun": 0.0032, "bald": 0.0008}[style] * vol
    P, _ = hs.surf(TH, PHs[None, :], cap_off)
    m.grid(hair_u, P, closed=True, ref=np.tile(CEN, (nu, 1)))

    # ---- flow fields (local-space vectors; P local = world - CEN) --------------------------------------------
    W = np.array([0.0, 0.108, 0.050])                               # crown whorl
    tie = np.array([0.0, 0.030, 0.104]) if style == "ponytail" else np.array([0.0, 0.075, 0.082])
    xpart = -0.022

    def flow(pl):
        if style in ("short", "bald"):
            fw = sm(0.0, 0.05, -pl[..., 2:3]) * sm(-0.2, 0.3, pl[..., 1:2] / B)      # forehead fringe: swept up / aside, short
            f = unit(pl - W) * (1.0 - 0.6 * fw) + np.array([0.0, -0.45, 0.0]) * (1.0 - fw) + np.array([0.0, 0.25, 0.0]) * fw \
                + np.array([1.0, 0.0, 0.0]) * fw * np.sign(pl[..., 0:1] - 0.01 + 1e-6) * 0.7
            return f
        if style == "side":
            topw = sm(0.15, 0.75, pl[..., 1:2] / B)
            side = np.sign(pl[..., 0:1] - xpart + 1e-6) * np.array([1.0, 0.0, 0.0]) * topw
            return side + np.array([0.0, -0.35, 0.0]) - np.array([0.0, 0.0, 0.30]) * (pl[..., 2:3] < 0) * topw + \
                unit(pl - W) * 0.25
        return unit(tie - pl)                                          # ponytail / bun: pulled back to the tie

    # ---- roots ---------------------------------------------------------------------------------------------------
    nl = {"short": 230, "side": 210, "ponytail": 170, "bun": 130, "bald": 45}[style]
    th0, ph0 = [], []
    tries = 0
    while len(th0) < nl and tries < 20000:
        tries += 1
        ph = rng.uniform(-np.pi, np.pi)
        thh = float(hairline_theta(np.array([ph]), style, female)[0])
        top_lim = np.radians(14.0) if style == "bald" else np.pi / 2
        if style == "bald" and abs(ph) < np.radians(70):
            continue
        if thh + 0.03 >= top_lim - 0.02:
            continue
        th = rng.uniform(thh + 0.01, top_lim - 0.02)
        if rng.random() > max(np.cos(th), 0.05) ** 0.35:
            continue
        th0.append(th)
        ph0.append(ph)
    th = np.array(th0)
    ph = np.array(ph0)
    n = len(th)
    base_len = {"short": 0.040, "side": 0.058, "ponytail": 0.050, "bun": 0.050, "bald": 0.010}[style]
    fade = 0.55 + 0.45 * sm(-0.2, 0.55, np.sin(th))
    front = (np.abs(np.sin(ph)) < 0.80) & (np.cos(ph) > 0.0) & (np.sin(th) < 0.80)
    fade = np.where(front & (style in ('short', 'bald')), fade * 0.55, fade)
    L = base_len * fade * rng.uniform(0.75, 1.25, n)
    if style in ("ponytail", "bun"):
        L = rng.uniform(0.06, 0.12, n)
    lift_amp = {"short": 0.0065, "side": 0.0095, "ponytail": 0.0048, "bun": 0.0048, "bald": 0.0012}[style] * vol
    wid0 = {"short": 0.0070, "side": 0.0080, "ponytail": 0.0056, "bun": 0.0052, "bald": 0.0032}[style] * rng.uniform(0.8, 1.25, n)
    nst = 4
    TH = np.zeros((n, nst))
    PHv = np.zeros((n, nst))
    TH[:, 0], PHv[:, 0] = th, ph
    ds = L / (nst - 1)
    for i in range(1, nst):
        pl = hs.base(TH[:, i - 1], PHv[:, i - 1])
        fl = flow(pl)
        jit = rng.normal(0, 0.18, (n, 3))
        t2, p2 = step_surface(hs, TH[:, i - 1], PHv[:, i - 1], fl + jit * np.linalg.norm(fl, axis=-1, keepdims=True), ds)
        TH[:, i], PHv[:, i] = t2, p2
    s01 = np.linspace(0.0, 1.0, nst)[None, :]
    off = 0.0028 * vol + lift_amp * np.sin(np.pi * np.clip(s01 * 0.85 + 0.05, 0, 1)) * rng.uniform(0.6, 1.2, (n, 1))
    pts, nrm = hs.surf(TH, PHv, off)
    taper_w = wid0[:, None] * (1.0 - 0.55 * s01 ** 2.2) * (1.0 - 0.7 * np.clip((s01 - 0.9) / 0.1, 0, 1))
    taper_t = taper_w * 0.5
    if style in ("short", "side", "bald"):
        for i in range(n):
            lock_tube(m, hair, pts[i], nrm[i], taper_w[i], taper_t[i], sides=4)
        return
    # ---- ponytail / bun: surface phase then a free-hanging / wrapped bundle ------------------------------------------
    for i in range(n):
        p_end = pts[i][-1]
        if style == "ponytail":
            sp = rng.uniform(0.15, 0.55)
            ox, oz = rng.normal(0, 0.0075), rng.normal(0, 0.0075)
            Lt = rng.uniform(0.17, 0.24)
            tt = np.linspace(0.0, 1.0, 5)[1:]
            sw = 0.028 * np.sin(np.pi * np.clip(tt * 0.75, 0, 1))
            tail = np.stack([tie[0] + CEN[0] + (ox + rng.normal(0, 0.002)) * (1 + 0.8 * tt),
                             tie[1] + CEN[1] - Lt * tt * 0.97,
                             tie[2] + CEN[2] + sw * (0.5 + 0.5 * sp) + oz * (1 + 0.8 * tt) + 0.012 * tt], -1)
            # blend: last surface point -> first tail point
            full = np.concatenate([pts[i][:-1], np.array([(p_end + tail[0]) * 0.5]), tail], 0)
            nr = np.concatenate([nrm[i][:-1], np.tile(np.array([0.0, 0.0, 1.0]), (len(full) - nst + 1, 1))], 0)
            w = np.concatenate([taper_w[i][:-1] * 0.9, np.linspace(0.0062, 0.0008, len(full) - nst + 1)])
            tk = w * 0.45
            lock_tube(m, hair, full, nr, w, tk, sides=4)
        else:
            # bun: wrap the lock around a disc-shaped bun on the back of the head
            Bc = tie + np.array([0.0, 0.018, 0.026]) + CEN
            a0 = rng.uniform(0, 2 * np.pi)
            R = rng.uniform(0.016, 0.036)
            turns = rng.uniform(0.9, 1.6)
            tt = np.linspace(0.0, 1.0, 7)
            aa = a0 + turns * 2 * np.pi * tt
            wz = rng.normal(0, 0.012)
            path = np.stack([Bc[0] + R * np.cos(aa) * (0.85 + 0.15 * tt), Bc[1] + R * np.sin(aa), Bc[2] + 0.010 + wz * 0.5 + 0.006 * np.sin(aa * 2)], -1)
            nr = unit(np.stack([np.cos(aa), np.sin(aa), np.full_like(aa, 0.4)], -1))
            full = np.concatenate([pts[i][:-1], path], 0)
            nr2 = np.concatenate([nrm[i][:-1], nr], 0)
            w = np.concatenate([taper_w[i][:-1] * 0.9, np.full(len(path), 0.0050) * (1 - 0.6 * tt ** 2)])
            lock_tube(m, hair, full, nr2, w, w * 0.5, sides=4)
    if style == "ponytail":
        # tie / scrunchie
        for k in range(2):
            ring = np.linspace(0, 2 * np.pi, 13)
            c = tie + CEN + np.array([0.0, -0.006 - 0.004 * k, 0.012 + 0.0 * k])
            P = np.stack([c[0] + 0.015 * np.cos(ring), c[1] + 0.0 * ring + (k * 0.0), c[2] + 0.014 * np.sin(ring)], -1)
            P = np.stack([P, P + np.array([0.0, -0.011, 0.0])], 0)
            m.grid("lanyard", P, closed=True, ref=np.tile(c, (2, 1)))
    else:
        sphere(m, hair_u, tie + CEN + np.array([0.0, 0.018, 0.034]), 0.024, 10)
