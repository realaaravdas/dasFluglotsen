"""Articulated ground-crew figures + small crew props for dasFluglotsen.  Run: python3 tools/workers.py
(writes only the worker/prop .glb files; does not touch aircraft / landmark models).

Rig convention (see src/render/models.rs `Ch::Joint`): every moving part is its own glTF node whose name carries a
chain of joint tags `g:<joint>,<k>,<px,py,pz>,<ax,ay,az>+g:...` (outermost first).  Joint angles are radians set by the
engine per worker (walk / carry / reach / sit / wave ...).  Sign convention (figure faces -Z, +X is its right):
  legl/legr  hip, + = leg swings forward      kneel/kneer  + = knee flexes (shin goes back)   (k = -1 baked in)
  arml/armr  shoulder, + = arm swings forward elbl/elbr   + = elbow flexes (forearm comes forward)
  abdl/abdr  + = arm raised outwards          head  + = turns to the figure's left            torso + = leans forward
Height 1.78 m (hat 1.86).  Vest and helmet use tintable slots `vest` / `helm` so roles differ by colour only."""
import math, os, sys
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_models as MM
from make_models import Model, MATS

MATS.update({
    "vest": ((0.95, 0.80, 0.08, 1), 0.7, 0.0, (0, 0, 0)),
    "helm": ((0.96, 0.96, 0.94, 1), 0.4, 0.05, (0, 0, 0)),
    "hair": ((0.10, 0.07, 0.05, 1), 0.8, 0.0, (0, 0, 0)),
    "glove": ((0.07, 0.07, 0.08, 1), 0.8, 0.0, (0, 0, 0)),
    "wand_glow": ((1.0, 0.45, 0.05, 1), 0.3, 0.0, (1.2, 0.5, 0.05)),
    "hose_black": ((0.03, 0.03, 0.035, 1), 0.7, 0.0, (0, 0, 0)),
    "seat_leather": ((0.10, 0.10, 0.12, 1), 0.85, 0.0, (0, 0, 0)),
})

HIP = (0.0, 0.93, 0.0)
SH = 0.20           # shoulder half-width
SHY = 1.42
ELB = 1.15
WRI = 0.93
X = (1, 0, 0)


def ball(m, mat, c, r, seg=8):
    prof = [(-r, 0.001), (-r * 0.8, r * 0.6), (0, r), (r * 0.8, r * 0.6), (r, 0.001)]
    m.revolve(mat, prof, "y", c, seg=seg)


def build_worker(name, helmet=True, wands=False, jacket_len=1.0):
    m = Model(name)
    # pelvis (static) + belt
    m.revolve("trousers", [(0.80, 0.001), (0.82, 0.11), (0.90, 0.16), (0.99, 0.165), (1.0, 0.001)], "y", (0, 0, 0), seg=14, scale=(1.0, 0.62))
    for sx in (-1, 1):
        x = sx * 0.09
        s = "l" if sx < 0 else "r"
        hip = (x * 1.05, 0.93, 0.0)
        knee = (x, 0.50, 0.0)
        with m.chain("thigh_" + s, [("leg" + s, 1.0, hip, X)]):
            m.cyl("trousers", hip, knee, 0.082, seg=9)
            ball(m, "trousers", knee, 0.07)
        with m.chain("shin_" + s, [("leg" + s, 1.0, hip, X), ("knee" + s, -1.0, knee, X)]):
            m.cyl("trousers", knee, (x * 0.98, 0.10, 0.0), 0.062, seg=9)
            m.rbox("boots", (x, 0.055, -0.05), (0.115, 0.11, 0.29), 0.04)
            m.box("reflective", (x, 0.30, 0.0), (0.0, 0.0, 0.0)) if False else None
    # torso
    with m.chain("torso", [("torso", -1.0, HIP, X)]):
        m.revolve("vest", [(0.93, 0.17), (1.02, 0.172), (1.2, 0.16), (1.36, 0.185), (1.46, 0.19), (1.50, 0.11)], "y", (0, 0, 0), seg=18, scale=(1.0, 0.64))
        for (y0, y1, r) in ((1.07, 1.12, 0.1735), (1.26, 1.31, 0.172)):
            m.revolve("reflective", [(y0, r), (y1, r)], "y", (0, 0, 0), seg=18, scale=(1.0, 0.64))
        for sx in (-1, 1):
            MM_stripe(m, (sx * 0.075, 1.0, -0.118), (sx * 0.09, 1.44, -0.098), 0.04)
            MM_stripe(m, (sx * 0.075, 1.0, 0.118), (sx * 0.09, 1.44, 0.098), 0.04)
        m.cyl("skin", (0, 1.48, 0), (0, 1.57, -0.005), 0.05, seg=8)
        for sx in (-1, 1):
            ball(m, "vest", (sx * SH, SHY, 0), 0.062)
    # head
    with m.chain("head", [("torso", -1.0, HIP, X), ("head", 1.0, (0, 1.52, 0), (0, 1, 0))]):
        m.revolve("skin", [(1.56, 0.001), (1.58, 0.07), (1.66, 0.092), (1.74, 0.088), (1.79, 0.05), (1.81, 0.001)], "y", (0, 0, -0.005), seg=14, scale=(0.9, 1.05))
        m.box("skin", (0, 1.65, -0.095), (0.03, 0.045, 0.035))
        for sx in (-1, 1):
            m.box("boots", (sx * 0.035, 1.69, -0.088), (0.022, 0.012, 0.01))
        if helmet:
            for sx in (-1, 1):
                m.rbox("helm", (sx * 0.095, 1.69, 0.0), (0.06, 0.1, 0.075), 0.03)          # ear defenders (cups)
            m.cyl("helm", (-0.095, 1.78, 0.0), (0.095, 1.78, 0.0), 0.01, seg=5)
            m.revolve("helm", [(1.72, 0.099), (1.74, 0.107), (1.80, 0.105), (1.84, 0.075), (1.86, 0.001)], "y", (0, 0, -0.005), seg=16, scale=(1.0, 1.1))
            m.box("helm", (0, 1.735, -0.125), (0.19, 0.012, 0.09))
            m.box("reflective", (0, 1.82, -0.005), (0.02, 0.012, 0.2))
        else:
            m.revolve("hair", [(1.70, 0.092), (1.74, 0.098), (1.80, 0.09), (1.835, 0.05), (1.85, 0.001)], "y", (0, 0, 0.004), seg=14, scale=(0.98, 1.08))
    # arms
    for sx in (-1, 1):
        s = "l" if sx < 0 else "r"
        sh = (sx * SH, SHY, 0.0)
        el = (sx * (SH + 0.015), ELB, 0.0)
        wr = (sx * (SH + 0.02), WRI, 0.0)
        axis_abd = (0, 0, sx)
        base = [("torso", -1.0, HIP, X), ("abd" + s, 1.0, sh, axis_abd), ("arm" + s, 1.0, sh, X)]
        with m.chain("uarm_" + s, base):
            m.cyl("vest", sh, el, 0.052, seg=8)
            ball(m, "vest", el, 0.048)
        with m.chain("farm_" + s, base + [("elb" + s, 1.0, el, X)]):
            m.cyl("vest", el, wr, 0.044, seg=8)
            m.cyl("reflective", (el[0], el[1] - 0.06, 0), (el[0], el[1] - 0.10, 0), 0.0475, seg=8)
            m.rbox("glove", (wr[0], wr[1] - 0.06, 0), (0.075, 0.13, 0.09), 0.03)
            if wands:
                tip = (wr[0], wr[1] - 0.06, -0.0)
                m.cyl("glove", (wr[0], wr[1] - 0.08, 0), (wr[0], wr[1] - 0.14, 0), 0.02, seg=6)          # grip
                m.cyl("wand_glow", (wr[0], wr[1] - 0.14, 0), (wr[0], wr[1] - 0.58, 0), 0.018, seg=6)   # light wand
    return m


def MM_stripe(m, p0, p1, w):
    p0, p1 = np.array(p0), np.array(p1)
    d = p1 - p0
    side = np.array([1.0, 0, 0])
    n = np.cross(d, side)
    n = n / np.linalg.norm(n)
    h = side * w / 2
    m.quad("reflective", p0 - h, p0 + h, p1 + h, p1 - h, n=n * (1 if n[2] * p0[2] > 0 else -1))


def build_cab_rig():
    """Driver's seat + steering wheel, origin = hip point of the seated driver (faces -Z).  The wheel spins on `steer`."""
    m = Model("cab_rig")
    m.rbox("seat_leather", (0, -0.07, 0.04), (0.46, 0.12, 0.46), 0.04)                    # cushion
    m.rbox("seat_leather", (0, 0.30, 0.27), (0.46, 0.62, 0.10), 0.04)                     # backrest
    m.box("seat_leather", (0, 0.66, 0.29), (0.30, 0.16, 0.08))                            # headrest
    m.box("dark_plastic", (0, -0.30, 0.04), (0.2, 0.46, 0.2))                             # pedestal
    # steering column + wheel (tilted ~55 deg)
    wc = np.array([0.0, 0.40, -0.52])
    tilt = math.radians(40)
    ax = np.array([0.0, math.sin(tilt), math.cos(tilt)])           # column axis pointing toward the driver
    m.cyl("dark_plastic", wc - ax * 0.28, wc, 0.03, seg=8)
    with m.group("wheel", "steer", wc, tuple(ax), 1.0):
        # rim as a torus-ish ring
        u = np.cross(ax, [1, 0, 0]); u /= np.linalg.norm(u)
        v = np.cross(ax, u)
        n = 20
        for i in range(n):
            a0, a1 = 2 * math.pi * i / n, 2 * math.pi * (i + 1) / n
            p0 = wc + (u * math.cos(a0) + v * math.sin(a0)) * 0.19
            p1 = wc + (u * math.cos(a1) + v * math.sin(a1)) * 0.19
            m.cyl("dark_plastic", p0, p1, 0.016, seg=6, cap=False)
        for a in (0, 2.1, 4.2):
            p1 = wc + (u * math.cos(a) + v * math.sin(a)) * 0.19
            m.cyl("dark_plastic", wc, p1, 0.012, seg=5)
        m.cyl("dark_plastic", wc, wc + ax * 0.04, 0.05, seg=8)
    return m


def build_chock():
    m = Model("chock")
    prism_pts = [(-0.14, 0.0), (0.14, 0.0), (0.14, 0.17), (-0.14, 0.04)]
    m.prism("paint_yellow", prism_pts, -0.11, 0.11, crease=20)
    m.box("paint_black", (0, 0.02, 0.0), (0.22, 0.01, 0.3)) if False else None
    m.cyl("hose_black", (0.0, 0.08, -0.12), (0.0, 0.03, -0.30), 0.006, seg=4)         # rope
    return m


def build_towbar():
    """Aircraft tow bar: 3.2 m A-frame, nose-wheel end at z=0, tug end toward +Z.  Pivots at the tug end on `pitch`."""
    m = Model("towbar")
    L = 3.2
    for sx in (-1, 1):
        m.cyl("paint_red", (sx * 0.30, 0.18, 0.0), (sx * 0.04, 0.42, L), 0.035, seg=7)
    m.cyl("paint_red", (-0.30, 0.18, 0.0), (0.30, 0.18, 0.0), 0.035, seg=7)
    m.box("steel", (0, 0.42, L), (0.14, 0.14, 0.14))
    for i in range(5):
        m.box("paint_white", (0, 0.3, 0.4 + i * 0.5), (0.0, 0.0, 0.0)) if False else None
    return m


def build_hose_end():
    m = Model("hose_end")
    m.cyl("steel", (0, 0, 0), (0, 0, -0.30), 0.05, seg=10)
    m.cyl("paint_yellow", (0, 0, -0.05), (0, 0, -0.12), 0.062, seg=10)
    m.cyl("hose_black", (0, 0, 0), (0, 0, 0.3), 0.04, seg=8)
    return m


def build_trolley():
    """Galley trolley (catering): 0.4 x 1.0 x 0.3 cart, long axis along Z, origin on the floor."""
    m = Model("trolley")
    m.rbox("alu", (0, 0.55, 0), (0.42, 0.95, 0.30), 0.02)
    for k in range(4):
        m.box("paint_white", (0, 0.2 + k * 0.22, 0.0), (0.44, 0.16, 0.32))
    m.box("paint_blue", (0, 1.0, 0.0), (0.44, 0.03, 0.32))
    for sx in (-1, 1):
        for sz in (-1, 1):
            m.box("dark_plastic", (sx * 0.17, 0.04, sz * 0.4), (0.04, 0.08, 0.08)) if False else None
    return m


def build_all():
    import vehicles
    cat = vehicles.v_catering()
    return [
        cat, vehicles._CATERING_BOX, build_trolley(),
        build_worker("worker"),
        build_worker("worker_wand", wands=True),
        build_worker("civ", helmet=False),
        build_cab_rig(),
        build_chock(),
        build_towbar(),
        build_hose_end(),
    ]


if __name__ == "__main__":
    for m in build_all():
        t = m.write_glb(os.path.join(MM.OUT, m.name + ".glb"))
        print(f"{m.name:12s} {t:6d} tris")
