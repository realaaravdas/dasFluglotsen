"""Procedural PBR texture maps (numpy + PIL) that tools/make_models.py embeds in the .glb files.

Every set is a *modulation* map (mean ~0.9-1.0) because glTF multiplies baseColorTexture by baseColorFactor, and the
metallic-roughness texture (G rough, B metal) by the factors: the engine's livery tint / material factors stay valid.
Sets: alu_panel, paint_veh, steel_rust, rubber, tyre (sidewall lettering) and per-aircraft fuselage (UV = t along, theta/2pi around).
"""
import io, math
import numpy as np
from PIL import Image, ImageDraw, ImageFont


def tile_noise(n, beta, seed, w=None):
    """Tileable 1/f^beta noise in [0,1] (FFT synthesis), size (h, w)."""
    rng = np.random.default_rng(seed)
    h, w = (n, n) if w is None else (n, w)
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    f = np.sqrt(fx * fx + fy * fy)
    f[0, 0] = 1.0
    spec = (rng.standard_normal((h, w)) + 1j * rng.standard_normal((h, w))) / f ** beta
    spec[0, 0] = 0
    a = np.fft.ifft2(spec).real
    a = (a - a.min()) / (a.max() - a.min() + 1e-12)
    return a


def normal_from_height(hmap, strength):
    gx = (np.roll(hmap, -1, 1) - np.roll(hmap, 1, 1)) * 0.5 * strength
    gy = (np.roll(hmap, -1, 0) - np.roll(hmap, 1, 0)) * 0.5 * strength
    n = np.stack([-gx, -gy, np.ones_like(gx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5


def _pack(color, rough, metal, height, nstr, normal_only=False):
    c = np.clip(color, 0, 1)
    if c.ndim == 2:
        c = np.repeat(c[..., None], 3, -1)
    mr = np.stack([np.ones_like(rough), np.clip(rough, 0, 1), np.clip(metal, 0, 1)], -1)
    nm = normal_from_height(height, nstr)
    return c, mr, nm


def _lines(n, cells, width_px, off=0.0):
    """1 on seam lines of an n x n tile split in `cells` panels (both directions), blurred width."""
    x = (np.arange(n) / n * cells + off) % 1.0
    d = np.minimum(x, 1 - x) * n / cells
    return np.clip(1 - d / width_px, 0, 1)


def alu_panel(n=512, seed=1):
    cells = 4
    px = n / cells
    nz = tile_noise(n, 1.6, seed)
    fine = tile_noise(n, 0.6, seed + 1)
    brushed = tile_noise(n, 0.5, seed + 2, w=n)
    brushed = np.repeat(brushed[:, :1], n, 1) * 0.5 + brushed * 0.5   # streaky along x
    ly = _lines(n, cells, 1.6)[:, None]
    lx = _lines(n, cells, 1.6)[None, :]
    seam = np.clip(ly + lx, 0, 1)
    pid = (np.floor(np.arange(n) / px)[:, None] * 7 + np.floor(np.arange(n) / px)[None, :] * 13)
    tone = (np.sin(pid * 12.9898) * 43758.5453 % 1.0) * 0.07 - 0.035            # per-panel tone shift
    # rivet rows 6 px inside each seam
    yy, xx = np.mgrid[0:n, 0:n]
    rv = np.zeros((n, n))
    pitch = n / (cells * 12)
    for off in (7, px - 7):
        for axis in (0, 1):
            coord = yy if axis == 0 else xx
            other = xx if axis == 0 else yy
            ring = np.abs(((coord % px) - off)) < 1.2
            dots = ((other % pitch) < 2.4)
            rv = np.maximum(rv, (ring & dots).astype(float))
    streak = tile_noise(n, 1.2, seed + 3, w=n)
    streak = np.repeat(streak[:1, :], n, 0) * 0.6 + 0.4 * tile_noise(n, 1.0, seed + 4)
    dirt = np.clip((nz - 0.5) * 0.35 + (streak - 0.5) * 0.25, -0.2, 0.2)
    col = 0.95 + tone + (fine - 0.5) * 0.03 + dirt * 0.5 - seam * 0.22 - rv * 0.12
    rough = 0.80 + (nz - 0.5) * 0.18 + seam * 0.2 + dirt * -0.4 + (brushed - 0.5) * 0.1
    metal = 0.97 - seam * 0.1 - dirt * 0.2
    h = 0.5 + (brushed - 0.5) * 0.04 - seam * 0.5 + rv * 0.35 + (fine - 0.5) * 0.04
    return _pack(col, rough, metal, h, 3.0)


def paint_veh(n=512, seed=11):
    nz = tile_noise(n, 1.8, seed)
    peel = tile_noise(n, 0.4, seed + 1)
    scratch = np.zeros((n, n))
    rng = np.random.default_rng(seed)
    im = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(im)
    for _ in range(90):
        x, y = rng.integers(0, n, 2)
        a = rng.uniform(0, math.pi)
        l = rng.uniform(6, 40)
        for ox in (-n, 0, n):
            for oy in (-n, 0, n):
                d.line([(x + ox, y + oy), (x + ox + l * math.cos(a), y + oy + l * math.sin(a))], fill=int(rng.uniform(80, 255)), width=1)
    scratch = np.asarray(im, float) / 255.0
    grime = np.clip((nz - 0.45) * 1.3, 0, 1)
    col = 0.97 - grime * 0.20 - scratch * 0.10 + (peel - 0.5) * 0.03
    rough = 0.85 + grime * 0.15 + (peel - 0.5) * 0.12 + scratch * 0.1
    metal = 1.0 - grime * 0.15 - scratch * 0.3
    h = 0.5 + (peel - 0.5) * 0.05 - scratch * 0.25
    return _pack(col, rough, metal, h, 2.0)


def steel_rust(n=512, seed=21):
    nz = tile_noise(n, 1.9, seed)
    nz2 = tile_noise(n, 1.1, seed + 1)
    br = tile_noise(n, 0.4, seed + 2)
    br = np.repeat(br[:, :1], n, 1) * 0.6 + br * 0.4
    rust = 0.6 * np.clip((nz - 0.68) * 4.0, 0, 1) * np.clip((nz2 - 0.35) * 2.5, 0, 1)
    col = np.stack([0.96 - (br - 0.5) * 0.08 + rust * 0.02, 0.96 - (br - 0.5) * 0.08 - rust * 0.30, 0.97 - (br - 0.5) * 0.08 - rust * 0.55], -1)
    rough = 0.75 + (br - 0.5) * 0.15 + rust * 0.25
    metal = 1.0 - rust * 0.6
    h = 0.5 + (br - 0.5) * 0.05 + rust * (nz2 - 0.5) * 0.4
    return _pack(col, rough, metal, h, 3.0)


def rubber(n=256, seed=31):
    nz = tile_noise(n, 1.2, seed)
    fine = tile_noise(n, 0.3, seed + 1)
    col = 0.9 + (nz - 0.5) * 0.12
    rough = 0.9 + (fine - 0.5) * 0.1
    metal = np.zeros((n, n))
    h = 0.5 + (fine - 0.5) * 0.2
    return _pack(col, rough, metal, h, 1.5)


def tyre(n=512, seed=41):
    """UV: u across the tyre profile (sidewalls at both ends), v around.  Sidewall lettering + moulding ring on both sides."""
    w, h_ = n * 2, n
    nz = tile_noise(h_, 1.4, seed, w=w)
    fine = tile_noise(h_, 0.3, seed + 1, w=w)
    # layout: image x = v (around, 2n px), image y = u (profile, n px): sidewalls y in [0,0.15] and [0.85,1]
    txt = Image.new("L", (w, h_), 0)
    d = ImageDraw.Draw(txt)
    try:
        font = ImageFont.truetype("DejaVuSans-Bold.ttf", 22)
    except Exception:
        font = ImageFont.load_default()
    for (yc, flip) in ((int(h_ * 0.075), False), (int(h_ * 0.925), True)):
        s = "AERO RADIAL  TUBELESS  H46x18.0R20  32PR  MAX 225 MPH   "
        s = s * 3
        im = Image.new("L", (w, 40), 0)
        ImageDraw.Draw(im).text((8, 6), s, font=font, fill=255)
        if flip:
            im = im.transpose(Image.FLIP_TOP_BOTTOM)
        txt.paste(im, (0, yc - 20), im)
    t = np.asarray(txt, float) / 255.0
    ring = np.zeros((h_, w))
    for yc in (0.04, 0.115, 0.885, 0.96):
        ring += np.exp(-((np.arange(h_) / h_ - yc) / 0.006) ** 2)[:, None]
    tread = ((np.arange(w)[None, :] % 32) < 4) * ((np.arange(h_)[:, None] > h_ * 0.3) & (np.arange(h_)[:, None] < h_ * 0.7))
    col = 0.9 + (nz - 0.5) * 0.10 + t * 0.55 + ring * 0.04 - tread * 0.05
    rough = 0.9 - t * 0.1 + (fine - 0.5) * 0.1
    metal = np.zeros((h_, w))
    hh = 0.5 + t * 0.25 + ring * 0.12 - tread * 0.2 + (fine - 0.5) * 0.1
    return _pack(col, rough, metal, hh, 2.2)


def fuselage(L, w=2048, h=1024, seed=51, pitch=4.2, door_t=(), eng_t=0.4, cargo=False):
    """Fuselage paint modulation in (t, theta/2pi) space: panel tone, frame seams, rivet rows, exhaust / dirt streaking,
    belly grime and oil stains.  u = t along the fuselage (nose 0), v = angle from the crown (0 crown, 0.25 side, 0.5 belly)."""
    rng = np.random.default_rng(seed)
    xs = np.arange(w) / w
    ys = np.arange(h) / h
    X, Y = np.meshgrid(xs, ys)
    ang = np.minimum(Y, 1 - Y)                                  # 0 crown .. 0.5 belly (symmetric)
    zm = X * L
    nz = tile_noise(h, 1.7, seed, w=w)
    nz2 = tile_noise(h, 1.0, seed + 1, w=w)
    # panel grid: frames every `pitch` m, stringer rows every 0.04 of the circumference
    fr = (zm % pitch) / pitch
    panel_id = np.floor(zm / pitch) * 3.1 + np.floor(ang / 0.045) * 1.7
    tone = (np.sin(panel_id * 12.9898) * 43758.5453 % 1.0 - 0.5) * 0.045
    px_per_m = w / L
    seam_f = np.clip(1 - np.minimum(fr, 1 - fr) * pitch * px_per_m / 1.5, 0, 1)
    sa = ((ang / 0.045) % 1.0)
    seam_s = np.clip(1 - np.minimum(sa, 1 - sa) * 0.045 * h * 2 / 1.5, 0, 1) * 0.6
    seam = np.maximum(seam_f, seam_s * (ang > 0.01))
    # rivet rows along each frame (both sides)
    riv = np.zeros((h, w))
    for off in (0.012, -0.012 + 1.0):
        near = np.abs(((zm % pitch) / pitch) - off) < (1.0 / (pitch * px_per_m))
        dots = ((ang * h * 2) % 5.0) < 1.6
        riv = np.maximum(riv, (near & dots).astype(float))
    # streaks: rain/exhaust run aft from the windows, doors and the engine/wing area, stronger towards the tail
    streak = np.repeat(tile_noise(h, 1.0, seed + 4, w=32), w // 32, axis=1) * 0.75 + 0.25 * tile_noise(h, 1.5, seed + 5, w=w)
    sk = np.clip((streak - 0.5) * 2.0, 0, 1) * np.clip(X * 1.3, 0, 1)
    side = np.exp(-((ang - 0.27) / 0.07) ** 2)                  # window belt
    streak_term = sk * (0.5 * side + 0.25)
    belly = np.clip((ang - 0.36) / 0.14, 0, 1)                  # grime accumulates on the underside
    tail_soot = np.exp(-((X - 0.93) / 0.06) ** 2) * np.exp(-((ang - 0.12) / 0.12) ** 2) * 0.5
    wing_root = np.exp(-((X - eng_t) / 0.07) ** 2) * np.clip((ang - 0.25) / 0.2, 0, 1) * 0.6
    oil = np.clip((nz2 - 0.7) * 5.0, 0, 1) * belly * 0.7
    dirt = np.clip(belly * 0.35 + streak_term * 0.30 + tail_soot + wing_root * 0.35 + oil * 0.5 + (nz - 0.5) * 0.08, 0, 0.75)
    for t in door_t:
        dirt -= np.exp(-((X - t) / 0.002) ** 2) * 0.0
    gradient = 1.0 - 0.06 * np.clip((ang - 0.3) / 0.2, 0, 1)    # paint fades slightly toward the belly
    col = (0.985 + tone) * gradient - dirt * 0.55 - seam * 0.16 - riv * 0.10
    rough = 0.78 + dirt * 0.5 + seam * 0.15 + (nz - 0.5) * 0.1 - tone * 0.5
    metal = np.clip(1.0 - dirt * 0.5, 0, 1)
    hh = 0.5 - seam * 0.35 + riv * 0.5 + (nz2 - 0.5) * 0.03
    return _pack(col, rough, metal, hh, 3.0)


SETS = {"alu_panel": alu_panel, "paint_veh": paint_veh, "steel_rust": steel_rust, "rubber": rubber, "tyre": tyre}
_cache = {}


def jpg(a, q=84):
    b = io.BytesIO()
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(b, "JPEG", quality=q, optimize=True)
    return b.getvalue()


def png(a):
    b = io.BytesIO()
    Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(b, "PNG", optimize=True)
    return b.getvalue()


def encoded(name, **kw):
    """-> dict(base=jpeg bytes, mr=png bytes, normal=jpeg bytes)"""
    key = (name, tuple(sorted(kw.items())))
    if key not in _cache:
        c, mr, nm = (fuselage(**kw) if name == "fuselage" else SETS[name]())
        _cache[key] = dict(base=jpg(c), mr=jpg(mr, 88), normal=jpg(nm, 92))
    return _cache[key]
