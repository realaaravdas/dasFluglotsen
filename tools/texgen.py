"""Procedural PBR texture maps (numpy + PIL) that tools/make_models.py embeds in the .glb files.

Conventions (the engine, src/render/models.rs + shader.wgsl, relies on them):
  * base colour (sRGB) is a *modulation* map, mean ~0.9-1.0: the renderer multiplies it with the material's baseColorFactor
    (airline livery tint, paint colour), so liveries / paint colours stay valid while dirt, seams and wear come from here.
  * metallic-roughness image: G = roughness / 0.8 clamp -> stored as 0.8 * multiplier, B = metallic multiplier (R unused, 1).
  * normal map is a standard tangent-space map, +x = along u, +y = along v (image rows), see `normal_from_height_phys`.
  * tile families are projected in *object space* by the renderer (one repeat every TILE_M[fam] metres, see models.rs
    `tile_metres`), the per-aircraft fuselage map uses the mesh UV: u = t along the fuselage (nose 0), v = angle from the
    crown / 2pi (0 crown, 0.25 starboard side, 0.5 belly, 0.75 port side).  The tyre map uses the mesh UV too
    (x = profile across the tread, y = around the wheel).
Image names embedded in the GLB: "<key>_base" (JPEG), "<key>_mr" (JPEG), "<key>_normal" (JPEG, 4:4:4).
"""
import io, math
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFile
ImageFile.MAXBLOCK = 1 << 27   # big optimised JPEGs need a large encoder block

F = np.float32
TILE_M = {"alu_panel": 2.4, "steel_rust": 0.8, "rubber": 0.5, "paint_veh": 1.2, "paint_air": 3.2, "tyre": 0.0,
          # interior families (tower cab): ~0.5-2 mm per texel
          "carpet": 0.5, "ceiling": 0.6, "laminate": 0.5, "worktop": 1.0, "paint_wall": 1.0, "brushed": 0.4, "plastic": 0.3,
          "fabric": 0.25, "wood": 0.8, "granite": 0.4, "skin": 0.2, "hair": 0.1, "leaf": 0.0}


# ----------------------------------------------------------------------------------------------------------------------
# helpers
# ----------------------------------------------------------------------------------------------------------------------
def tile_noise(n, beta, seed, w=None):
    """Tileable 1/f^beta noise in [0,1] (FFT synthesis), size (h=n, w)."""
    rng = np.random.default_rng(seed)
    h, w = (n, n) if w is None else (n, w)
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    f = np.sqrt(fx * fx + fy * fy)
    f[0, 0] = 1.0
    spec = (rng.standard_normal((h, w)) + 1j * rng.standard_normal((h, w))) / f ** beta
    spec[0, 0] = 0
    a = np.fft.ifft2(spec).real.astype(F)
    a = (a - a.min()) / (a.max() - a.min() + 1e-12)
    return a


def smooth_resize(a, h, w):
    """Bilinear resize of a float array."""
    im = Image.fromarray(np.ascontiguousarray(a, dtype=np.float32), mode="F")
    return np.asarray(im.resize((w, h), Image.BILINEAR), dtype=F)


def blur(a, px):
    """Wrapping box blur of radius `px` along both axes (apply twice for a gaussian-like falloff)."""
    r = max(1, int(px))
    out = a
    for axis in (0, 1):
        n = out.shape[axis]
        ext = np.concatenate([out, out.take(range(r), axis=axis)], axis=axis)
        c = np.cumsum(ext, axis=axis)
        c = np.concatenate([np.zeros_like(c.take([0], axis=axis)), c], axis=axis)
        out = (c.take(range(r, r + n), axis=axis) - c.take(range(0, n), axis=axis)) / r
    return out


def smear(a, length_px, axis=1):
    """One-sided exponential smear along `axis` (flow towards +axis): rain / exhaust streaks run aft from their source."""
    k = math.exp(-1.0 / max(length_px, 1e-3))
    out = np.zeros_like(a)
    if axis == 1:
        acc = np.zeros(a.shape[0], F)
        for i in range(a.shape[1]):
            acc = acc * k + a[:, i]
            out[:, i] = acc
    else:
        acc = np.zeros(a.shape[1], F)
        for i in range(a.shape[0]):
            acc = acc * k + a[i]
            out[i] = acc
    return out * (1.0 - k)


def sstep(a, e0, e1):
    t = np.clip((a - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def normal_from_height_phys(hm, dx, dy, k=1.0, wrap_x=True):
    """Tangent-space normal map from a height field in metres; dx / dy = metres per pixel along u / v.  `k` exaggerates slopes."""
    if wrap_x:
        gx = (np.roll(hm, -1, 1) - np.roll(hm, 1, 1)) * 0.5 / dx
    else:
        p = np.pad(hm, ((0, 0), (1, 1)), mode="edge")
        gx = (p[:, 2:] - p[:, :-2]) * 0.5 / dx
    gy = (np.roll(hm, -1, 0) - np.roll(hm, 1, 0)) * 0.5 / dy
    n = np.stack([-gx * k, -gy * k, np.ones_like(gx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5


def normal_from_height(hmap, strength):
    return normal_from_height_phys(hmap, 1.0, 1.0, strength)


def _pack(color, rough, metal, normal):
    c = np.clip(color, 0, 1)
    if c.ndim == 2:
        c = np.repeat(c[..., None], 3, -1)
    mr = np.stack([np.ones_like(rough), np.clip(rough, 0, 1), np.clip(metal, 0, 1)], -1)
    return c.astype(F), mr.astype(F), normal.astype(F)


def _seam_mask_1d(n, positions_px, width_px):
    """1-D soft line mask (n,) for line centres at `positions_px`."""
    x = np.arange(n, dtype=F) + 0.5
    d = np.full(n, 1e9, F)
    for p in positions_px:
        d = np.minimum(d, np.abs(x - p))
    return np.clip(1 - (d - width_px * 0.5) / 1.0, 0, 1), d


def _speckle(shape, seed, density, rad_px=1.2):
    """Sparse soft dots (insects, grit, chips) in [0,1]."""
    rng = np.random.default_rng(seed)
    h, w = shape
    m = np.zeros(shape, F)
    n = int(h * w * density)
    ys = rng.integers(0, h, n)
    xs = rng.integers(0, w, n)
    m[ys, xs] = rng.uniform(0.4, 1.0, n)
    return np.clip(blur(blur(m, 2), 2) * 18 * rad_px, 0, 1)


# ----------------------------------------------------------------------------------------------------------------------
# tile families (modulation sets)
# ----------------------------------------------------------------------------------------------------------------------
def alu_panel(n=512, seed=1):
    """Painted / bare aluminium skin (wings, nacelles, doors, belly), 2.4 m repeat: 1.2 m panels, lap seams, fastener rows,
    fuel / hydraulic staining, orange peel."""
    m = TILE_M["alu_panel"]
    mpp = m / n
    cells = 2
    ps = n / cells
    nz = tile_noise(n, 1.7, seed)
    nz2 = tile_noise(n, 1.1, seed + 1)
    fine = tile_noise(n, 0.5, seed + 2)
    line1 = []
    for k in range(cells):
        line1.append(k * ps + 2)
    sm_x, dx_ = _seam_mask_1d(n, [p for p in line1] + [n + 2], 2.2)
    sm_y, dy_ = _seam_mask_1d(n, [p for p in line1] + [n + 2], 2.2)
    seam = np.clip(sm_x[None, :] + sm_y[:, None], 0, 1)
    # fastener rows 14 mm either side of every seam, pitch 25 mm
    pitch = 0.025 / mpp
    off = 0.014 / mpp
    xs = np.arange(n, dtype=F)
    rows = np.zeros(n, bool)
    for p in line1:
        for sgn in (-1, 1):
            rows |= np.abs(xs - (p + 2 + sgn * off)) < 0.8
    dots = np.abs((xs % pitch) - pitch * 0.5) < 0.8
    rv = ((rows[:, None] & dots[None, :]) | (rows[None, :] & dots[:, None])).astype(F)
    pid_x = (np.floor(xs / ps)).astype(int)
    rng = np.random.default_rng(seed + 7)
    tbl = rng.uniform(-1, 1, (cells, cells)).astype(F)
    tone = tbl[pid_x[:, None], pid_x[None, :]] * 0.03
    stain = np.clip((nz2 - 0.58) * 3.0, 0, 1) * np.clip((nz - 0.35) * 2.0, 0, 1)
    dirt = np.clip((nz - 0.5) * 0.30 + stain * 0.35, -0.12, 0.45)
    col = 0.955 + tone + (fine - 0.5) * 0.025 - dirt * 0.42 - seam * 0.14 - rv * 0.07
    colr = col * (1 + stain * 0.015)
    colb = col * (1 - stain * 0.05)
    rough = 0.80 + (nz - 0.5) * 0.12 + dirt * 0.5 + seam * 0.12 - tone * 0.6
    metal = 1.0 - dirt * 0.35 - seam * 0.05
    hm = -seam * 0.0004 + rv * 0.00018 + (fine - 0.5) * 0.00005 + (nz2 - 0.5) * 0.0004
    nm = normal_from_height_phys(hm, mpp, mpp, 7.0)
    return _pack(np.stack([colr, col, colb], -1), rough, metal, nm)


def paint_air(n=512, seed=5):
    """Aircraft paint on tail fin / trim / radome (3.2 m repeat): orange peel, faint lap seams, weathering."""
    m = TILE_M["paint_air"]
    mpp = m / n
    nz = tile_noise(n, 1.9, seed)
    nz2 = tile_noise(n, 1.2, seed + 1)
    fine = tile_noise(n, 0.3, seed + 2)
    peel = tile_noise(n, 0.9, seed + 3)
    cells = 2
    ps = n / cells
    sm_x, _ = _seam_mask_1d(n, [3.0, ps + 3.0, n + 3.0], 1.6)
    sm_y, _ = _seam_mask_1d(n, [3.0, ps + 3.0, n + 3.0], 1.6)
    seam = np.clip(sm_x[None, :] + sm_y[:, None], 0, 1) * 0.8
    streak = smear(np.clip((tile_noise(n, 1.0, seed + 4) - 0.55) * 6.0, 0, 1) * (tile_noise(n, 0.4, seed + 5) > 0.7), 60, 0)
    dirt = np.clip((nz - 0.5) * 0.25 + streak * 0.5 + np.clip((nz2 - 0.6) * 1.4, 0, 1) * 0.12, -0.1, 0.4)
    col = 0.97 + (peel - 0.5) * 0.02 - dirt * 0.35 - seam * 0.10
    rough = 0.72 + (nz2 - 0.5) * 0.14 + dirt * 0.55 + seam * 0.10
    metal = 1.0 - dirt * 0.4
    hm = (peel - 0.5) * 0.00012 + (fine - 0.5) * 0.00004 - seam * 0.00025
    nm = normal_from_height_phys(hm, mpp, mpp, 9.0)
    return _pack(col, rough, metal, nm)


def paint_veh(n=512, seed=11):
    """Vehicle paint (1.2 m repeat): orange peel, dust / road film, hairline scratches, tiny stone chips."""
    mpp = TILE_M["paint_veh"] / n
    nz = tile_noise(n, 1.8, seed)
    nz2 = tile_noise(n, 1.1, seed + 3)
    peel = tile_noise(n, 0.8, seed + 1)
    fine = tile_noise(n, 0.3, seed + 6)
    rng = np.random.default_rng(seed)
    im = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(im)
    for _ in range(110):
        x, y = rng.integers(0, n, 2)
        a = rng.uniform(0, math.pi)
        l = rng.uniform(8, 60)
        v = int(rng.uniform(60, 220))
        for ox in (-n, 0, n):
            for oy in (-n, 0, n):
                d.line([(x + ox, y + oy), (x + ox + l * math.cos(a), y + oy + l * math.sin(a))], fill=v, width=1)
    scratch = np.asarray(im, F) / 255.0
    chips = _speckle((n, n), seed + 9, 0.00022, 1.0)
    grime = sstep(nz, 0.45, 0.85)
    film = sstep(nz2, 0.4, 0.9) * 0.5
    col = 0.975 - grime * 0.10 - film * 0.06 - scratch * 0.09 - chips * 0.22 + (peel - 0.5) * 0.02
    rough = 0.82 + grime * 0.20 + film * 0.1 + (peel - 0.5) * 0.10 + scratch * 0.12 + chips * 0.2
    metal = 1.0 - grime * 0.18 - scratch * 0.35 - chips * 0.5
    hm = (peel - 0.5) * 0.00018 + (fine - 0.5) * 0.00006 - scratch * 0.00012 - chips * 0.0003
    nm = normal_from_height_phys(hm, mpp, mpp, 8.0)
    return _pack(col, rough, metal, nm)


def steel_rust(n=512, seed=21):
    """Brushed / machined steel (gear legs, wheels hubs, engines, GSE frames), 0.8 m repeat: brush marks, grease, rust bloom."""
    mpp = TILE_M["steel_rust"] / n
    nz = tile_noise(n, 1.9, seed)
    nz2 = tile_noise(n, 1.1, seed + 1)
    br = tile_noise(n, 0.4, seed + 2)
    brush = np.repeat(smooth_resize(tile_noise(n, 0.3, seed + 8, w=16), n, 1), n, 1)   # long streaks along x
    brush = brush * 0.6 + br * 0.4
    rust = 0.18 * np.clip((nz - 0.70) * 4.0, 0, 1) * np.clip((nz2 - 0.45) * 2.5, 0, 1)
    grease = sstep(tile_noise(n, 1.5, seed + 4), 0.64, 0.86) * 0.28
    col_g = 0.94 - (brush - 0.5) * 0.10 - grease * 0.45 - rust * 0.1
    col = np.stack([col_g + rust * 0.03 + grease * 0.01, col_g - rust * 0.30, col_g - rust * 0.55 - grease * 0.01], -1)
    rough = 0.72 + (brush - 0.5) * 0.18 + rust * 0.28 + grease * 0.25
    metal = 1.0 - rust * 0.65 - grease * 0.35
    hm = (brush - 0.5) * 0.00010 + rust * (nz2 - 0.5) * 0.0010
    nm = normal_from_height_phys(hm, mpp, mpp, 6.0)
    return _pack(col, rough, metal, nm)


def rubber(n=512, seed=31):
    """Matte rubber / dark plastic (seals, belts, boots, hoses), 0.5 m repeat."""
    mpp = TILE_M["rubber"] / n
    nz = tile_noise(n, 1.2, seed)
    fine = tile_noise(n, 0.25, seed + 1)
    dust = sstep(tile_noise(n, 1.6, seed + 2), 0.55, 0.9) * 0.3
    col = 0.90 + (nz - 0.5) * 0.14 + dust * 0.5 - (fine - 0.5) * 0.06
    rough = 0.90 + (fine - 0.5) * 0.12 - dust * 0.1
    metal = np.zeros((n, n), F)
    hm = (fine - 0.5) * 0.00045 + (nz - 0.5) * 0.0004
    nm = normal_from_height_phys(hm, mpp, mpp, 6.0)
    return _pack(col, rough, metal, nm)


def tyre(n=512, seed=41, name="AERO RADIAL  TUBELESS  32PR  MAX 225 MPH  NITROGEN"):
    """Aircraft / truck tyre.  Mesh UV: u across the tread profile (image x), v around the wheel (image y).  Sidewall lettering,
    moulded rings, a longitudinal-groove tread band and rubber bloom / brake dust."""
    w = h = n
    nz = tile_noise(n, 1.4, seed)
    fine = tile_noise(n, 0.3, seed + 1)
    try:
        font = ImageFont.truetype("DejaVuSans-Bold.ttf", 22)
    except Exception:
        font = ImageFont.load_default()
    txt = Image.new("L", (n, n), 0)
    for (xc, flip) in ((int(w * 0.075), False), (int(w * 0.925), True)):
        s = (name + "   ") * 3
        strip = Image.new("L", (n, 30), 0)
        ImageDraw.Draw(strip).text((6, 3), s, font=font, fill=255)
        strip = strip.rotate(90 if not flip else -90, expand=True)   # text now runs along image y
        sw = strip.size[0]
        txt.paste(strip, (xc - sw // 2, 0), strip)
    t = np.asarray(txt, F) / 255.0
    xs = np.arange(w, dtype=F)[None, :] / w
    ring = np.zeros((h, w), F)
    for xc in (0.04, 0.115, 0.885, 0.96):
        ring += np.exp(-((xs - xc) / 0.006) ** 2)
    ys = np.arange(h, dtype=F)[:, None]
    tread_band = ((xs > 0.30) & (xs < 0.70)).astype(F)
    groove = (np.abs(((xs * 4.0) % 1.0) - 0.5) > 0.44).astype(F) * tread_band
    block = (((ys / 16.0) % 1.0) < 0.12).astype(F) * tread_band
    bloom = sstep(nz, 0.5, 0.9) * 0.25
    col = 0.88 + (nz - 0.5) * 0.10 + t * 0.55 + ring * 0.05 + bloom * 0.30 - groove * 0.06
    rough = 0.90 - t * 0.10 + (fine - 0.5) * 0.10 + bloom * 0.1
    metal = np.zeros((h, w), F)
    hm = (fine - 0.5) * 0.0004 + t * 0.0010 + ring * 0.0006 - groove * 0.0030 - block * 0.0015
    nm = normal_from_height_phys(hm, 0.004, 0.006, 4.0)
    return _pack(col, rough, metal, nm)


# ----------------------------------------------------------------------------------------------------------------------
# interior families (control-tower cab): roughness is written as 0.8 * multiplier (the engine multiplies the material's roughness)
# ----------------------------------------------------------------------------------------------------------------------
def _hairlines(n, seed, count, lmin, lmax, vmin=60, vmax=220, width=1):
    rng = np.random.default_rng(seed)
    im = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(im)
    for _ in range(count):
        x, y = rng.integers(0, n, 2)
        a = rng.uniform(0, math.pi)
        l = rng.uniform(lmin, lmax)
        v = int(rng.uniform(vmin, vmax))
        for ox in (-n, 0, n):
            for oy in (-n, 0, n):
                d.line([(x + ox, y + oy), (x + ox + l * math.cos(a), y + oy + l * math.sin(a))], fill=v, width=width)
    return np.asarray(im, F) / 255.0


def carpet(n=512, seed=61):
    """Commercial loop-pile carpet tile (0.5 m repeat, ~1 mm/texel): individual yarn loops, tonal clumping, traffic flattening, flecks."""
    mpp = TILE_M["carpet"] / n
    loop = tile_noise(n, 0.15, seed)                              # per-texel yarn
    loop2 = blur(loop, 1)
    clump = tile_noise(n, 1.5, seed + 1)
    clump2 = tile_noise(n, 0.9, seed + 2)
    wear = sstep(tile_noise(n, 1.9, seed + 3), 0.45, 0.85)
    fleck = _speckle((n, n), seed + 4, 0.012, 0.5)
    fleck2 = _speckle((n, n), seed + 5, 0.010, 0.5)
    stain = sstep(tile_noise(n, 2.1, seed + 6), 0.72, 0.92) * 0.10
    col = 0.93 + (loop2 - 0.5) * 0.30 + (clump - 0.5) * 0.14 + (clump2 - 0.5) * 0.05 + fleck * 0.12 - fleck2 * 0.16 - wear * 0.06 - stain
    rough = 0.8 * (1.0 + (loop - 0.5) * 0.10 - wear * 0.10)
    hm = ((loop2 - 0.5) * 0.0011 + (loop - 0.5) * 0.0004 + (clump - 0.5) * 0.0016) * (1.0 - wear * 0.55)
    nm = normal_from_height_phys(hm, mpp, mpp, 0.9)
    return _pack(col, rough, np.ones((n, n), F), nm)


def ceiling(n=512, seed=71):
    """Mineral-fibre acoustic ceiling tile, one 0.6 m tile per repeat: fine grain, wormy fissures, pin-holes, tegular reveal edge."""
    mpp = TILE_M["ceiling"] / n
    grain = tile_noise(n, 0.7, seed)
    low = tile_noise(n, 1.6, seed + 1)
    rid = 1.0 - np.abs(2 * tile_noise(n, 1.8, seed + 2) - 1.0)           # ridged noise -> worm-like crack lines
    fiss = sstep(rid, 0.955, 0.995) * sstep(tile_noise(n, 1.0, seed + 3), 0.35, 0.65)
    rid2 = 1.0 - np.abs(2 * tile_noise(n, 1.3, seed + 4) - 1.0)
    fiss2 = sstep(rid2, 0.975, 0.998) * 0.7
    holes = _speckle((n, n), seed + 5, 0.0030, 1.4)
    holes = sstep(blur(holes, 1), 0.18, 0.55)
    x = (np.arange(n, dtype=F) + 0.5)
    ex = np.minimum(x, n - x)
    edge = np.minimum(ex[None, :], ex[:, None])
    reveal = 1.0 - sstep(edge, 3.0, 9.0)                                 # darker, recessed 8 mm rim
    lip = np.exp(-((edge - 9.0) / 1.6) ** 2)
    col = 0.965 + (grain - 0.5) * 0.07 + (low - 0.5) * 0.05 - fiss * 0.20 - fiss2 * 0.12 - holes * 0.38 - reveal * 0.22 - lip * 0.03
    rough = 0.8 * (1.02 + (grain - 0.5) * 0.06)
    hm = (grain - 0.5) * 0.00045 - fiss * 0.0006 - fiss2 * 0.0004 - holes * 0.0011 - reveal * 0.0030
    nm = normal_from_height_phys(hm, mpp, mpp, 1.0)
    return _pack(col, rough, np.ones((n, n), F), nm)


def laminate(n=512, seed=81):
    """High-pressure laminate / powder-coat on console tops and bodies (0.5 m repeat): orange peel, hairline scratches, finger smudges."""
    mpp = TILE_M["laminate"] / n
    peel = tile_noise(n, 0.85, seed)
    fine = tile_noise(n, 0.3, seed + 1)
    smudge = sstep(tile_noise(n, 1.9, seed + 2), 0.45, 0.9)
    smudge2 = sstep(tile_noise(n, 1.4, seed + 3), 0.55, 0.95)
    sc = _hairlines(n, seed + 4, 90, 18, 140, 40, 200)
    sc2 = _hairlines(n, seed + 5, 40, 40, 200, 30, 120)
    dust = _speckle((n, n), seed + 6, 0.0006, 0.8)
    col = 0.975 + (peel - 0.5) * 0.025 - smudge * 0.025 + dust * 0.06 + sc * 0.055 + sc2 * 0.03 - smudge2 * 0.012
    rough = 0.8 * (1.0 - smudge * 0.22 - smudge2 * 0.1 + sc * 0.28 + (peel - 0.5) * 0.10)
    hm = (peel - 0.5) * 0.00014 + (fine - 0.5) * 0.00004 - sc * 0.00006
    nm = normal_from_height_phys(hm, mpp, mpp, 1.4)
    return _pack(col, rough, np.ones((n, n), F), nm)


def worktop(n=512, seed=85):
    """Console / desk worktop: speckled high-pressure laminate (1 m repeat, 2 mm/texel) after years of 24/7 shifts:
    multi-tone stone fleck, hand-polished wear patches where forearms rest, coffee-cup rings, tape residue where strips
    and cheat sheets were stuck down, biro marks, hairline scratches and dust."""
    mpp = TILE_M["worktop"] / n
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:n, 0:n].astype(F)
    peel = tile_noise(n, 0.85, seed)
    fl = tile_noise(n, 0.05, seed + 1)
    fl2 = tile_noise(n, 0.05, seed + 2)
    fleck = sstep(fl, 0.70, 0.86) * 0.22 - sstep(fl2, 0.72, 0.88) * 0.16 + (tile_noise(n, 0.6, seed + 3) - 0.5) * 0.06
    # forearm / keyboard wear: broad low-frequency patches that are glossier and a touch lighter
    wear = sstep(tile_noise(n, 2.2, seed + 4), 0.55, 0.85)
    grime = sstep(tile_noise(n, 1.6, seed + 5), 0.62, 0.92)
    def wrap_d(cx, cy):
        dx = np.abs(x - cx); dx = np.minimum(dx, n - dx)
        dy = np.abs(y - cy); dy = np.minimum(dy, n - dy)
        return np.sqrt(dx * dx + dy * dy)
    rings = np.zeros((n, n), F)
    for _ in range(4):
        cx, cy = rng.uniform(0, n, 2)
        r = rng.uniform(15, 21)              # 60-85 mm cups
        d = wrap_d(cx, cy)
        a0 = rng.uniform(0, 6.283)
        ang = np.arctan2(y - cy, x - cx)
        part = 0.55 + 0.45 * np.cos(ang - a0)            # rings are never complete: heavier on one side
        rings = np.maximum(rings, np.clip(1 - np.abs(d - r) / 1.3, 0, 1) * part * rng.uniform(0.5, 1.0))
        rings = np.maximum(rings, np.clip(1 - d / r, 0, 1) ** 4 * 0.12)
    tape = np.zeros((n, n), F)
    for _ in range(5):
        cx, cy = rng.uniform(0, n, 2)
        w, h = rng.uniform(25, 70), rng.uniform(8, 12)
        if rng.uniform() < 0.5:
            w, h = h, w
        dx = np.abs(x - cx); dx = np.minimum(dx, n - dx)
        dy = np.abs(y - cy); dy = np.minimum(dy, n - dy)
        inside = np.clip(w / 2 - dx, 0, 1) * np.clip(h / 2 - dy, 0, 1)
        tape = np.maximum(tape, inside * rng.uniform(0.4, 1.0))
    tape_edge = np.clip(blur(tape, 1) - blur(tape, 3), 0, 1) * 3.0
    ink_im = Image.new("L", (n, n), 0)
    dr = ImageDraw.Draw(ink_im)
    for _ in range(3):                        # a few faded biro ticks where strips were annotated on the desk
        cx, cy = rng.uniform(40, n - 40, 2)
        a = rng.uniform(0, 6.283)
        L = rng.uniform(6, 16)
        dr.line([(cx, cy), (cx + np.cos(a) * L, cy + np.sin(a) * L), (cx + np.cos(a + 1.9) * L * 0.5 + np.cos(a) * L, cy + np.sin(a + 1.9) * L * 0.5 + np.sin(a) * L)], fill=int(rng.uniform(90, 170)), width=1)
    ink = blur(np.asarray(ink_im, F) / 255.0, 1) * 1.6
    sc = _hairlines(n, seed + 6, 70, 6, 60, 30, 160)
    sc2 = _hairlines(n, seed + 7, 25, 20, 110, 20, 90)
    dust = _speckle((n, n), seed + 8, 0.0008, 0.8)
    lum = 1.0 + fleck + (peel - 0.5) * 0.03 + wear * 0.06 - grime * 0.05 - rings * 0.20 + tape * 0.04 + tape_edge * 0.07 \
        + sc * 0.10 + sc2 * 0.05 + dust * 0.10
    col = np.stack([lum - ink * 0.45, lum - ink * 0.38, lum - ink * 0.05], -1) * 0.92
    rough = 0.78 * (1.0 - wear * 0.38 + grime * 0.12 + rings * 0.25 - tape * 0.20 + tape_edge * 0.2 + sc * 0.35 + (peel - 0.5) * 0.08)
    hm = (peel - 0.5) * 0.00012 - sc * 0.00006 - sc2 * 0.00003 + tape * 0.00003 + rings * 0.00001
    nm = normal_from_height_phys(hm, mpp, mpp, 1.4)
    return _pack(col, rough, np.ones((n, n), F), nm)


def paint_wall(n=512, seed=91):
    """Roller-applied matt wall paint on plaster board (1 m repeat, 2 mm/texel): stipple, roller lap marks, faint stains and scuffs."""
    mpp = TILE_M["paint_wall"] / n
    stip = tile_noise(n, 0.55, seed)
    stip2 = tile_noise(n, 0.95, seed + 1)
    low = tile_noise(n, 1.9, seed + 2)
    roll = np.repeat(smooth_resize(tile_noise(8, 0.8, seed + 3, w=64), n, 1), n, 1)[:, :n]  # faint vertical roller bands
    roll = smooth_resize(tile_noise(4, 0.8, seed + 3, w=24), n, n)
    scuff = _hairlines(n, seed + 4, 26, 10, 60, 30, 110, 2)
    scuff = blur(scuff, 1)
    stain = sstep(tile_noise(n, 2.0, seed + 5), 0.6, 0.95)
    col = 0.975 + (stip2 - 0.5) * 0.035 + (low - 0.5) * 0.04 + (roll - 0.5) * 0.025 - scuff * 0.07 - stain * 0.05
    rough = 0.8 * (1.02 + (stip - 0.5) * 0.10 + scuff * 0.15)
    hm = (stip - 0.5) * 0.00060 + (stip2 - 0.5) * 0.00045 + (roll - 0.5) * 0.0003
    nm = normal_from_height_phys(hm, mpp, mpp, 1.2)
    return _pack(col, rough, np.ones((n, n), F), nm)


def brushed(n=512, seed=101):
    """Satin / brushed anodised aluminium and powder-coated steel (0.4 m repeat): long brush grain along u, hairline scratches, fingerprints."""
    mpp = TILE_M["brushed"] / n
    strands = smooth_resize(tile_noise(n, 0.35, seed, w=10), n, n)          # long streaks along x
    fine = tile_noise(n, 0.3, seed + 1)
    brush = strands * 0.6 + fine * 0.4
    sc = _hairlines(n, seed + 2, 70, 30, 200, 40, 200)
    sc = np.maximum(sc * 0.0, sc)
    finger = sstep(tile_noise(n, 1.9, seed + 3), 0.5, 0.9)
    dust = _speckle((n, n), seed + 4, 0.0005, 0.8)
    col = 0.95 + (brush - 0.5) * 0.10 + sc * 0.07 - finger * 0.04 + dust * 0.05
    rough = 0.8 * (1.0 + (brush - 0.5) * 0.30 + finger * 0.20 - sc * 0.10)
    metal = 1.0 - finger * 0.05 - dust * 0.2
    hm = (brush - 0.5) * 0.00014 - sc * 0.00010
    nm = normal_from_height_phys(hm, mpp, mpp, 1.5)
    return _pack(col, rough, metal, nm)


def plastic(n=512, seed=111):
    """Moulded ABS / polycarbonate (0.3 m repeat, 0.6 mm/texel): VDI grain, mould flow marks, finger oil, dust."""
    mpp = TILE_M["plastic"] / n
    grain = tile_noise(n, 0.30, seed)
    grain2 = blur(grain, 1)
    flow = tile_noise(n, 1.7, seed + 1)
    oil = sstep(tile_noise(n, 1.8, seed + 2), 0.5, 0.9)
    dust = _speckle((n, n), seed + 3, 0.0009, 0.9)
    wear = _hairlines(n, seed + 4, 30, 10, 90, 40, 160)
    col = 0.97 + (flow - 0.5) * 0.05 + (grain - 0.5) * 0.05 + dust * 0.08 + wear * 0.05
    rough = 0.8 * (1.0 + (grain - 0.5) * 0.14 - oil * 0.22 + wear * 0.15)
    hm = (grain2 - 0.5) * 0.00032 + (grain - 0.5) * 0.00012 + (flow - 0.5) * 0.00012
    nm = normal_from_height_phys(hm, mpp, mpp, 1.3)
    return _pack(col, rough, np.ones((n, n), F), nm)


def fabric(n=512, seed=121):
    """Woven upholstery / mesh fabric (0.25 m repeat, 0.5 mm/texel): 2.0 mm twill threads, fibre fuzz, pilling, wear."""
    mpp = TILE_M["fabric"] / n
    pitch = 4.0
    y, x = np.mgrid[0:n, 0:n].astype(F)
    u = (x / pitch) % 1.0
    v = (y / pitch) % 1.0
    iu = np.floor(x / pitch).astype(int)
    iv = np.floor(y / pitch).astype(int)
    over = (((iu + iv) // 1) % 4 < 2)                                      # 2/2 twill-like over-under
    warp = np.sin(np.pi * u) ** 0.8 * (0.55 + 0.45 * np.sin(np.pi * v))
    weft = np.sin(np.pi * v) ** 0.8 * (0.55 + 0.45 * np.sin(np.pi * u))
    hgt = np.where(over, warp, weft)
    fuzz = tile_noise(n, 0.25, seed)
    thr = np.random.default_rng(seed).uniform(-1, 1, (n // 4 + 2, n // 4 + 2)).astype(F)
    tone = thr[iv % thr.shape[0], iu % thr.shape[1]] * 0.05
    low = tile_noise(n, 1.7, seed + 1)
    pill = _speckle((n, n), seed + 2, 0.0006, 1.0)
    # soft creases / folds (elongated ridged noise): clothing is never flat
    fold = 1.0 - np.abs(2 * smooth_resize(tile_noise(n, 1.6, seed + 3, w=n // 3), n, n) - 1.0)
    fold = sstep(fold, 0.78, 0.98)
    col = 0.90 + hgt * 0.14 + tone + (fuzz - 0.5) * 0.06 + (low - 0.5) * 0.06 + pill * 0.06 - fold * 0.07
    rough = 0.8 * (1.04 + (fuzz - 0.5) * 0.06)
    hm = hgt * 0.00055 + (fuzz - 0.5) * 0.00015 + fold * 0.0016
    nm = normal_from_height_phys(hm, mpp, mpp, 1.6)
    return _pack(col, rough, np.ones((n, n), F), nm)


def wood(n=512, seed=131):
    """Walnut veneer (0.8 m repeat): flat-sawn cathedral grain along u, open pores, tonal bands, satin lacquer wear."""
    mpp = TILE_M["wood"] / n
    warp = tile_noise(n, 1.8, seed)
    warp2 = tile_noise(n, 1.2, seed + 1)
    yy = (np.arange(n, dtype=F)[:, None] / n) + 0.0 * warp
    ring = 0.5 + 0.5 * np.sin(2 * math.pi * (yy * 34.0 + warp * 1.5 + warp2 * 0.5))
    ring = smear(ring, 0.0001 + 2.0, axis=1) * 0 + ring                     # (grain runs along x already: rows vary)
    pores = smooth_resize(tile_noise(n, 0.4, seed + 2, w=n // 8), n, n)
    pores = sstep(pores, 0.62, 0.82) * (0.6 + 0.4 * ring)
    band = tile_noise(n, 1.8, seed + 3)
    col_g = 0.86 + ring * 0.11 + (band - 0.5) * 0.12 - pores * 0.16
    col = np.stack([col_g * 1.04, col_g * 0.97, col_g * 0.88], -1)
    rough = 0.8 * (1.0 + pores * 0.35 - ring * 0.08)
    hm = -pores * 0.0004 + (ring - 0.5) * 0.00018
    nm = normal_from_height_phys(hm, mpp, mpp, 1.1)
    return _pack(col, rough, np.ones((n, n), F), nm)


def granite(n=512, seed=141):
    """Polished dark granite (0.4 m repeat): mica / feldspar flecks, faint veining, micro-pits."""
    mpp = TILE_M["granite"] / n
    low = tile_noise(n, 1.6, seed)
    fleck = _speckle((n, n), seed + 1, 0.020, 0.8)
    fleck2 = _speckle((n, n), seed + 2, 0.015, 0.7)
    vein = sstep(1.0 - np.abs(2 * tile_noise(n, 1.8, seed + 3) - 1.0), 0.93, 0.99)
    pit = _speckle((n, n), seed + 4, 0.0007, 0.9)
    col = 0.92 + (low - 0.5) * 0.18 + fleck * 0.55 - fleck2 * 0.12 + vein * 0.10 - pit * 0.15
    rough = 0.8 * (1.0 + pit * 0.6 + (low - 0.5) * 0.15)
    hm = -pit * 0.0003 + (fleck - 0.5) * 0.00004
    nm = normal_from_height_phys(hm, mpp, mpp, 0.8)
    return _pack(col, rough, np.ones((n, n), F), nm)


def skin(n=512, seed=151):
    """Human skin (0.2 m repeat, 0.4 mm/texel): pores, fine creases, faint redness / freckle mottling, oily sheen variation."""
    mpp = TILE_M["skin"] / n
    low = tile_noise(n, 1.8, seed)
    mid = tile_noise(n, 1.0, seed + 1)
    fine = tile_noise(n, 0.35, seed + 2)
    pores = _speckle((n, n), seed + 3, 0.0042, 1.5)
    pores = sstep(blur(pores, 1), 0.15, 0.6)
    crease = 1.0 - np.abs(2 * tile_noise(n, 1.5, seed + 4) - 1.0)
    crease = sstep(crease, 0.93, 0.99) * 0.8
    freck = sstep(_speckle((n, n), seed + 5, 0.0012, 2.4), 0.2, 0.8) * sstep(tile_noise(n, 1.6, seed + 6), 0.5, 0.9)
    red = sstep(low, 0.45, 0.85)
    gcol = 0.97 + (mid - 0.5) * 0.05 - pores * 0.10 - crease * 0.06 - freck * 0.10
    col = np.stack([gcol + red * 0.025, gcol - red * 0.03 - freck * 0.02, gcol - red * 0.045 - freck * 0.04], -1)
    rough = 0.8 * (1.0 + (fine - 0.5) * 0.18 + pores * 0.28 - (1 - red) * 0.08)
    hm = -pores * 0.00016 - crease * 0.00012 + (fine - 0.5) * 0.00004 + (mid - 0.5) * 0.00010
    nm = normal_from_height_phys(hm, mpp, mpp, 1.4)
    return _pack(col, rough, np.ones((n, n), F), nm)


def hair(n=512, seed=161):
    """Hair (0.1 m repeat, 0.2 mm/texel): fine strands along u with colour / gloss variation."""
    mpp = TILE_M["hair"] / n
    strand = smooth_resize(tile_noise(n, 0.2, seed, w=96), n, n)
    str2 = smooth_resize(tile_noise(n, 0.3, seed + 1, w=24), n, n)
    low = tile_noise(n, 1.4, seed + 2)
    clump = smooth_resize(tile_noise(n, 0.5, seed + 7, w=14), n, n)         # ~7 mm wide locks of hair along u
    clump2 = smooth_resize(tile_noise(n, 0.6, seed + 8, w=34), n, n)
    col = 0.80 + (strand - 0.5) * 0.40 + (str2 - 0.5) * 0.22 + (low - 0.5) * 0.18 + (clump - 0.5) * 0.30 + (clump2 - 0.5) * 0.14
    rough = 0.8 * (1.0 + (strand - 0.5) * 0.35 + (low - 0.5) * 0.10 - (clump - 0.5) * 0.30)
    hm = (strand - 0.5) * 0.00012 + (clump - 0.5) * 0.0010 + (clump2 - 0.5) * 0.0004
    nm = normal_from_height_phys(hm, mpp, mpp, 1.8)
    return _pack(col, rough, np.ones((n, n), F), nm)


def leaf(n=512, seed=171):
    """One whole broad leaf (UV 0..1, x = along the blade, y = across, midrib at y = 0.5): pinnate veins sweeping towards the
    tip, a pale midrib, waxy mottling, slightly paler margin.  Albedo is *relative* (the material factor supplies the green)."""
    x = (np.arange(n, dtype=F)[None, :] + 0.5) / n
    y = (np.arange(n, dtype=F)[:, None] + 0.5) / n
    x = np.broadcast_to(x, (n, n))
    y = np.broadcast_to(y, (n, n))
    d = np.abs(y - 0.5) * 2.0                                   # 0 at the midrib, 1 at the margin
    low = tile_noise(n, 1.6, seed)
    mid = tile_noise(n, 0.8, seed + 1)
    fine = tile_noise(n, 0.3, seed + 2)
    # pinnate side veins: lines x - k*d = const, slightly curved, ~11 per leaf half
    ph = (x * 11.0 - d * 1.5 - 0.35 * d * d + (mid - 0.5) * 0.25) % 1.0
    vein = sstep(np.abs(ph - 0.5) * 2.0, 0.80, 0.97)
    vein *= (1.0 - sstep(d, 0.88, 1.0)) * sstep(d, 0.03, 0.12)
    # fine reticulate veinlets
    ret = 1.0 - np.abs(2 * tile_noise(n, 0.55, seed + 3) - 1.0)
    ret = sstep(ret, 0.86, 0.98) * 0.5 * (1.0 - d * 0.4)
    rib = 1.0 - sstep(d, 0.0, 0.045 * (1.0 - 0.6 * x) + 0.012)
    margin = sstep(d, 0.86, 1.0)
    shade = 0.78 + (low - 0.5) * 0.30 + (mid - 0.5) * 0.14 + (fine - 0.5) * 0.06
    r = shade * 0.50 + vein * 0.30 + ret * 0.12 + rib * 0.42 + margin * 0.10
    g = shade * 0.82 + vein * 0.17 + ret * 0.07 + rib * 0.18 + margin * 0.04
    b = shade * 0.46 + vein * 0.12 + ret * 0.05 + rib * 0.26
    col = np.stack([r, g, b], -1)
    rough = 0.38 + (fine - 0.5) * 0.10 + vein * 0.10 + (low - 0.5) * 0.12
    hm = -vein * 0.0004 - ret * 0.00015 + rib * 0.0003 + (fine - 0.5) * 0.00004
    mpp = 0.16 / n
    nm = normal_from_height_phys(hm, mpp, mpp, 1.6, wrap_x=False)
    return _pack(col, rough, np.zeros((n, n), F), nm)


# ----------------------------------------------------------------------------------------------------------------------
# per-aircraft fuselage map
# ----------------------------------------------------------------------------------------------------------------------
def fuselage(L, D=3.8, w=2048, h=1024, seed=51, win_y=0.30, doors=(), wing_t=0.40, cargo=False, pitch=None):
    """Fuselage paint modulation in (t, angle) space: skin panels with lap seams and fastener rows, panel-to-panel tone, oil-canning,
    rain streaks running aft from windows and doors, exhaust soot, belly grime, fluid stains, nose insects.
    u = t along the fuselage (nose 0), v = angle from the crown / 2pi (0 crown, 0.25 side, 0.5 belly)."""
    rng = np.random.default_rng(seed)
    C = math.pi * D                                    # circumference (m)
    mu, mv = L / w, C / h                              # metres per pixel along / around
    xs = (np.arange(w, dtype=F) + 0.5)
    ys = (np.arange(h, dtype=F) + 0.5)
    X = (xs / w)[None, :]
    Y = (ys / h)[:, None]
    ang = np.minimum(Y, 1 - Y)                         # 0 crown .. 0.5 belly (symmetric), (h,1)
    zm = X * L
    nz = tile_noise(h, 1.7, seed, w=w)
    nz2 = tile_noise(h, 1.0, seed + 1, w=w)
    fine = tile_noise(h, 0.3, seed + 2, w=w)
    # ---- panel layout: orbital joints every ~2.2-3.8 m (staggered per lap band like real barrel panels), laps at fixed angle fractions
    lap_ang = np.array([0.0, 0.045, 0.10, 0.155, 0.215, 0.275, 0.335, 0.395, 0.45, 0.5])
    nb = len(lap_ang) - 1
    la = np.minimum(ys, h - ys) / h
    il = np.clip(np.searchsorted(lap_ang, la) - 1, 0, nb - 1)           # band of every row (h,)
    lap_rows = np.concatenate([lap_ang * h, (1 - lap_ang) * h])
    seam_y, dseam_y = _seam_mask_1d(h, lap_rows, 1.8)
    sx_b, dx_b, io_b, fx_b, nseg = [], [], [], [], 0
    for b in range(nb):
        orb = [-float(rng.uniform(0.0, 3.0))]
        while orb[-1] < L:
            orb.append(orb[-1] + float(rng.uniform(2.2, 3.8)))
        orb_px = np.array(orb) / mu
        sm, dd = _seam_mask_1d(w, orb_px, 1.8)
        idx = np.clip(np.searchsorted(orb_px, xs) - 1, 0, len(orb_px) - 2)
        fxb = np.clip((xs - orb_px[idx]) / np.maximum(orb_px[idx + 1] - orb_px[idx], 1.0), 0, 1)
        sx_b.append(sm); dx_b.append(dd); io_b.append(idx + b * 1000); fx_b.append(fxb)
    seam_x = np.stack(sx_b)[il]                                          # (h, w)
    dseam_x = np.stack(dx_b)[il]
    pid = np.stack(io_b)[il]                                             # unique id per (band, segment)
    fx = np.stack(fx_b)[il]
    # per-panel random values from the panel id (hash)
    def phash(k, salt):
        v = np.sin((pid * 12.9898 + salt * 78.233 + seed) * 1.0) * 43758.5453
        return (v - np.floor(v)).astype(F) * 2 - 1
    tone = phash(0, 1.0) * 0.016
    rtone = phash(0, 2.0) * 0.05
    canamp = phash(0, 3.0) * 0.5 + np.sign(phash(0, 4.0)) * 0.5
    ly0 = lap_ang[il] * h
    ly1 = lap_ang[il + 1] * h
    fy = np.clip((np.minimum(ys, h - ys) - ly0) / np.maximum(ly1 - ly0, 1.0), 0, 1)
    pillow = np.sin(np.pi * fx) * np.sin(np.pi * fy)[:, None] * canamp
    seam = np.clip(seam_x * 0.85 + seam_y[:, None] * 0.55, 0, 1)
    # fastener rows (3 px beside every seam), dotted every 4 px
    pitch_px = 4.0
    dots_x = ((xs % pitch_px) < 1.4)[None, :]
    dots_y = ((ys % pitch_px) < 1.4)[:, None]
    rv = ((np.abs(dseam_x - 3.2) < 0.8) & dots_y).astype(F)
    rv = np.maximum(rv, ((np.abs(dseam_y - 3.2) < 0.8)[:, None] & dots_x).astype(F))
    # ---- weathering
    belly = sstep(ang, 0.30, 0.50)
    belly_n = belly * (0.55 + 0.5 * nz)
    # window / door rain streaks: impulses where water leaves the frames, smeared aft
    imp = np.zeros((h, w), F)
    zwin0 = (doors[0] * L + 1.0) if doors else 0.18 * L
    zwin1 = (doors[-1] * L - 1.0) if doors else 0.85 * L
    wang = math.acos(max(-1.0, min(1.0, win_y))) / (2 * math.pi)
    if not cargo:
        for z in np.arange(zwin0, zwin1, 0.508):
            x = int(z / mu)
            if 0 <= x < w:
                a = rng.uniform(0.3, 1.0)
                for sgn in (1, -1):
                    yy = int(((wang + 0.010) if sgn > 0 else 1 - (wang + 0.010)) * h)
                    imp[yy % h, x] += a * rng.uniform(0.4, 1.0)
                    imp[(yy + rng.integers(-2, 3)) % h, x] += a * 0.3
    for dt in doors:
        x = int(dt * L / mu)
        wdt = int(0.5 / mu)
        for sgn in (1, -1):
            for yy in np.linspace(0.08, 0.25, 36):
                yv = int((yy if sgn > 0 else 1 - yy) * h)
                imp[yv % h, max(0, x - wdt):x + wdt] += 0.35
    s_short = smear(imp, 0.35 / mu)
    s_long = smear(imp, 1.8 / mu)
    rain = np.clip(s_short * 0.8 + s_long * 1.4, 0, 1.0)
    rain *= (0.6 + 0.8 * smooth_resize(tile_noise(8, 1.0, seed + 11, w=64), h, w)) * (0.7 + 0.6 * nz2)
    # general aft-running film (long thin streaks across the upper fuselage)
    thin = smooth_resize(tile_noise(h // 2, 0.9, seed + 4, w=w // 40), h, w)
    film = sstep(thin, 0.55, 0.85) * sstep(X, 0.08, 0.5) * (1 - belly) * 0.16
    # exhaust / APU soot at the tail, wing-root grime, forward nose erosion
    tail_soot = np.exp(-((X - 0.965) / 0.04) ** 2) * np.exp(-((ang - 0.10) / 0.10) ** 2) * 0.32 * (0.6 + 0.8 * nz2)
    tail_soot += smear(np.exp(-((X - 0.955) / 0.003) ** 2) * np.exp(-((ang - 0.095) / 0.015) ** 2) * 1.0, 0.8 / mu) * 0.3
    root = np.exp(-(((X - wing_t - 0.045) * L) / 2.4) ** 2) * sstep(ang, 0.30, 0.46) * (0.6 + 0.8 * nz) * 0.20
    fluid = np.clip((nz2 - 0.74) * 6.0, 0, 1) * belly * 0.40
    nose_bugs = _speckle((h, w), seed + 21, 0.00025, 0.8) * sstep(0.12 - X, 0.0, 0.1) * 0.45
    nose_wear = np.exp(-((X - 0.0) / 0.012) ** 2) * 0.25
    dirt = np.clip(belly_n * 0.30 + rain * 0.30 + film + tail_soot + root + fluid + nose_bugs + nose_wear + (nz - 0.5) * 0.06, 0, 0.78)
    # ---- compose
    gradient = 1.0 - 0.05 * sstep(ang, 0.30, 0.5)
    base = (0.985 + tone) * gradient
    warm = fluid * 0.12 + rain * 0.02                           # hydraulic fluid / rust-brown run-off
    colr = base - dirt * 0.50 + warm * 0.2 - seam * 0.065 - rv * 0.05
    colg = base - dirt * 0.52 - seam * 0.065 - rv * 0.05
    colb = base - dirt * 0.58 - warm * 0.5 - seam * 0.065 - rv * 0.05
    wax = smooth_resize(tile_noise(16, 1.6, seed + 6, w=48), h, w)
    rough = 0.72 + rtone + (wax - 0.5) * 0.14 + dirt * 0.60 + seam * 0.12 + (nz - 0.5) * 0.04
    metal = np.clip(1.0 - dirt * 0.45, 0, 1)
    hm = -seam * 0.00055 + rv * 0.00028 + pillow * 0.0012 + (fine - 0.5) * 0.00007
    nm = normal_from_height_phys(hm, mu, mv, 5.0, wrap_x=False)
    return _pack(np.stack([colr, colg, colb], -1), rough, metal, nm)


SETS = {"alu_panel": alu_panel, "paint_air": paint_air, "paint_veh": paint_veh, "steel_rust": steel_rust, "rubber": rubber, "tyre": tyre,
        "carpet": carpet, "ceiling": ceiling, "laminate": laminate, "worktop": worktop, "paint_wall": paint_wall, "brushed": brushed, "plastic": plastic,
        "fabric": fabric, "wood": wood, "granite": granite, "skin": skin, "hair": hair, "leaf": leaf}
_cache = {}


def jpg(a, q=86, sub=2):
    b = io.BytesIO()
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(b, "JPEG", quality=q, optimize=True, subsampling=sub)
    return b.getvalue()


def png(a):
    b = io.BytesIO()
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(b, "PNG", optimize=True)
    return b.getvalue()


def encoded(name, **kw):
    """-> dict(base, mr, normal = bytes, *_mime)"""
    key = (name, tuple(sorted(kw.items())))
    if key not in _cache:
        c, mr, nm = (fuselage(**kw) if name == "fuselage" else SETS[name]())
        _cache[key] = dict(base=jpg(c, 88, 2), mr=jpg(mr, 90, 0), normal=jpg(nm, 93, 0),
                           base_mime="image/jpeg", mr_mime="image/jpeg", normal_mime="image/jpeg")
    return _cache[key]


if __name__ == "__main__":
    import sys, time
    out = sys.argv[1] if len(sys.argv) > 1 else "."
    for nme in list(SETS) + ["fuselage"]:
        t0 = time.time()
        c, mr, nm = fuselage(L=37.6, D=3.95, doors=(0.15, 0.58, 0.86)) if nme == "fuselage" else SETS[nme]()
        for tag, a in (("c", c), ("mr", mr), ("n", nm)):
            Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save("%s/tex_%s_%s.png" % (out, nme, tag))
        print(nme, c.shape, "%.1fs" % (time.time() - t0), "mean %.3f" % c.mean())
