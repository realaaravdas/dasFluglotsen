"""Realistic articulated people for dasFluglotsen: tower staff (`staff_a..d`), passengers/civilians (`civ`).
Same rig convention as tools/workers.py (joint-tag chains legl/legr/kneel/kneer/torso/head/abdl/abdr/arml/armr/elbl/elbr,
figure faces -Z, +X is its right, 1.76-1.80 m), so `render/crew.rs::Rig` poses (walk / sit / reach / stand) drive them.

Tintable slots (see crew.rs::push_rigged):  `vest` = shirt / blouse,  `helm` = trousers.
Everything else is a fixed material (several skin tones / hair colours are separate materials, so each staff model
is one person)."""
import math, os, sys
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_models as MM
import workers  # registers the tintable vest / helm / hair slots
from make_models import Model, MATS

MATS.update({
    "skin_1": ((0.86, 0.66, 0.54, 1), 0.55, 0.0, (0, 0, 0)),
    "skin_2": ((0.58, 0.38, 0.27, 1), 0.55, 0.0, (0, 0, 0)),
    "skin_3": ((0.93, 0.76, 0.64, 1), 0.55, 0.0, (0, 0, 0)),
    "skin_4": ((0.40, 0.26, 0.19, 1), 0.55, 0.0, (0, 0, 0)),
    "hair_black": ((0.035, 0.03, 0.03, 1), 0.55, 0.0, (0, 0, 0)),
    "hair_brown": ((0.17, 0.10, 0.06, 1), 0.6, 0.0, (0, 0, 0)),
    "hair_blond": ((0.62, 0.46, 0.22, 1), 0.55, 0.0, (0, 0, 0)),
    "hair_grey": ((0.66, 0.66, 0.68, 1), 0.6, 0.0, (0, 0, 0)),
    "hair_red": ((0.36, 0.12, 0.06, 1), 0.55, 0.0, (0, 0, 0)),
    "eye_white": ((0.93, 0.93, 0.92, 1), 0.3, 0.0, (0, 0, 0)),
    "iris_brown": ((0.12, 0.07, 0.04, 1), 0.2, 0.0, (0, 0, 0)),
    "iris_blue": ((0.14, 0.26, 0.42, 1), 0.2, 0.0, (0, 0, 0)),
    "lips": ((0.50, 0.24, 0.22, 1), 0.5, 0.0, (0, 0, 0)),
    "belt_leather": ((0.05, 0.035, 0.03, 1), 0.5, 0.0, (0, 0, 0)),
    "shoe_leather": ((0.07, 0.045, 0.035, 1), 0.38, 0.0, (0, 0, 0)),
    "sole": ((0.03, 0.03, 0.03, 1), 0.8, 0.0, (0, 0, 0)),
    "tie_navy": ((0.06, 0.09, 0.22, 1), 0.5, 0.0, (0, 0, 0)),
    "tie_red": ((0.45, 0.06, 0.08, 1), 0.5, 0.0, (0, 0, 0)),
    "lanyard": ((0.10, 0.30, 0.68, 1), 0.6, 0.0, (0, 0, 0)),
    "badge": ((0.92, 0.93, 0.95, 1), 0.4, 0.0, (0, 0, 0)),
    "watch": ((0.12, 0.12, 0.14, 1), 0.3, 0.6, (0, 0, 0)),
    "glasses": ((0.06, 0.06, 0.07, 1), 0.3, 0.5, (0, 0, 0)),
    "lens": ((0.5, 0.6, 0.65, 1), 0.05, 0.5, (0, 0, 0)),
    "headset": ((0.04, 0.045, 0.05, 1), 0.5, 0.1, (0, 0, 0)),
    "cuff": ((0.88, 0.88, 0.9, 1), 0.7, 0.0, (0, 0, 0)),
    "jeans": ((0.14, 0.20, 0.34, 1), 0.85, 0.0, (0, 0, 0)),
})

HIP = (0.0, 0.93, 0.0)
SH = 0.195
SHY = 1.415
ELB = 1.14
WRI = 0.93
X = (1, 0, 0)


def ball(m, mat, c, r, seg=8, sc=(1.0, 1.0)):
    prof = [(-r, 0.001), (-r * 0.8, r * 0.6), (0, r), (r * 0.8, r * 0.6), (r, 0.001)]
    m.revolve(mat, prof, "y", c, seg=seg, scale=sc)


def limb(m, mat, x, z, prof, seg=10, sc=(1.0, 1.0)):
    """Vertical tapered limb: prof = [(y, radius), ...] (y descending or ascending)."""
    p = sorted(prof)
    m.revolve(mat, p, "y", (x, 0, z), seg=seg, scale=sc)


# ----------------------------------------------------------------------------------------------------------------
def head(m, skin, hair, hair_style, iris, headset, glasses, female):
    """Detailed head: skull + jaw, nose, eyes, brows, lips, ears, hair, optional glasses / ATC headset."""
    # skull (slightly egg-shaped) and a separate chin/jaw volume for a real profile
    m.revolve(skin, [(1.545, 0.001), (1.553, 0.034), (1.575, 0.056), (1.62, 0.078), (1.69, 0.092), (1.76, 0.09), (1.805, 0.066), (1.83, 0.02), (1.835, 0.001)],
              "y", (0, 0, -0.004), seg=18, scale=(0.86 if female else 0.90, 1.08))
    # nose: bridge + tip + nostril wings
    m.rbox(skin, (0, 1.665, -0.103), (0.024, 0.06, 0.03), 0.01)
    ball(m, skin, (0, 1.642, -0.113), 0.013, seg=8)
    for sx in (-1, 1):
        ball(m, skin, (sx * 0.013, 1.638, -0.106), 0.008, seg=6)
    # eyes: sockets shade + white + iris, with lids / brows
    for sx in (-1, 1):
        m.box("lips", (sx * 0.036, 1.688, -0.090), (0.034, 0.014, 0.01)) if False else None
        m.rbox("eye_white", (sx * 0.036, 1.688, -0.0915), (0.028, 0.013, 0.008), 0.003)
        ball(m, iris, (sx * 0.036, 1.688, -0.0975), 0.0062, seg=6)
        m.box(hair, (sx * 0.037, 1.706, -0.092), (0.040, 0.006, 0.008))                      # brow
        m.rbox(skin, (sx * 0.037, 1.697, -0.0905), (0.034, 0.006, 0.008), 0.002)            # upper lid
    # lips + philtrum shading
    m.rbox("lips", (0, 1.606, -0.0925), (0.040, 0.007, 0.008), 0.002)
    m.rbox("lips", (0, 1.597, -0.0925), (0.032, 0.006, 0.008), 0.002)
    # ears
    for sx in (-1, 1):
        m.rbox(skin, (sx * 0.081, 1.665, 0.004), (0.012, 0.045, 0.028), 0.006)
    # neck is part of the torso chain
    # hair: crown cap starting above the hairline + a back/side mass starting behind the face (never covers the eyes)
    cx = 0.006 if hair_style == "side" else 0.0
    if hair_style != "bald":
        m.revolve(hair, [(1.735, 0.099), (1.765, 0.098), (1.795, 0.089), (1.82, 0.069), (1.838, 0.040), (1.848, 0.001)], "y", (cx, 0, 0.004), seg=16, scale=(0.94, 1.12))
        m.revolve(hair, [(1.64, 0.001), (1.665, 0.080), (1.72, 0.089), (1.75, 0.084), (1.775, 0.05)], "y", (0, 0, 0.034), seg=16, scale=(1.0, 1.06))
        for sx in (-1, 1):
            m.rbox(hair, (sx * 0.0845, 1.72, 0.0), (0.012, 0.075, 0.075), 0.005)     # sideburn / temple
    if hair_style == "side":
        m.rbox(hair, (-0.035, 1.768, -0.066), (0.09, 0.012, 0.05), 0.005)
    elif hair_style == "ponytail":
        m.cyl(hair, (0, 1.745, 0.115), (0, 1.66, 0.150), 0.028, seg=8)
        m.cyl(hair, (0, 1.66, 0.150), (0, 1.52, 0.135), 0.024, seg=8)
        m.cyl(hair, (0, 1.52, 0.135), (0, 1.46, 0.115), 0.013, seg=8)
        m.cyl("lanyard", (0, 1.752, 0.112), (0, 1.742, 0.118), 0.031, seg=8)       # hair tie
    elif hair_style == "bun":
        ball(m, hair, (0, 1.80, 0.105), 0.042, seg=10)
    elif hair_style == "bald":
        for sx in (-1, 1):
            m.rbox(hair, (sx * 0.0845, 1.69, 0.03), (0.012, 0.06, 0.09), 0.005)
        m.rbox(hair, (0, 1.70, 0.095), (0.12, 0.05, 0.02), 0.008)
    if glasses:
        for sx in (-1, 1):
            m.rbox("lens", (sx * 0.037, 1.688, -0.1015), (0.044, 0.033, 0.003), 0.008)
            for (cx, cy, w, h) in ((sx * 0.037, 1.707, 0.048, 0.004), (sx * 0.037, 1.671, 0.048, 0.004)):
                m.box("glasses", (cx, cy, -0.1025), (w, h, 0.004))
            m.box("glasses", (sx * 0.0615, 1.688, -0.1025), (0.004, 0.036, 0.004))
            m.box("glasses", (sx * 0.0125, 1.688, -0.1025), (0.004, 0.036, 0.004))
            m.cyl("glasses", (sx * 0.062, 1.688, -0.1), (sx * 0.083, 1.682, 0.0), 0.0028, seg=4)
        m.box("glasses", (0, 1.69, -0.1025), (0.016, 0.004, 0.004))
    if headset:
        for sx in (-1, 1):
            m.revolve("headset", [(-0.016, 0.001), (-0.016, 0.034), (0.016, 0.034), (0.016, 0.001)], "x", (sx * 0.093, 1.665, 0.006), seg=12)
            m.revolve("headset", [(-0.002, 0.001), (-0.002, 0.026), (0.002, 0.026), (0.002, 0.001)], "x", (sx * 0.112, 1.665, 0.006), seg=10)
        # band over the head
        n = 9
        pts = []
        for k in range(n + 1):
            a = math.pi * k / n
            pts.append((math.cos(a) * 0.098, 1.665 + math.sin(a) * 0.19, 0.004))
        for a, b in zip(pts[:-1], pts[1:]):
            m.cyl("headset", a, b, 0.0055, seg=5)
        m.cyl("headset", (-0.105, 1.64, -0.004), (-0.06, 1.595, -0.085), 0.0042, seg=5)         # boom
        ball(m, "headset", (-0.058, 1.594, -0.092), 0.0105, seg=6)


def hand(m, skin, sx, wr_y, nail=True):
    """Palm + curled fingers + thumb hanging at the end of the forearm (x offset applied by caller via sx*...)."""
    x = sx * (SH + 0.02)
    m.rbox(skin, (x, wr_y - 0.045, -0.004), (0.046, 0.078, 0.092), 0.016)               # palm
    m.rbox(skin, (x, wr_y - 0.115, -0.012), (0.040, 0.075, 0.076), 0.02)                # fingers (relaxed curl)
    m.rbox(skin, (x - sx * 0.026, wr_y - 0.065, -0.036), (0.016, 0.06, 0.02), 0.008)     # thumb


def build_person(name, kind, skin="skin_1", hair="hair_brown", hair_style="short", iris="iris_brown", female=False,
                 sleeves="long", tie=None, glasses=False, headset=False, lanyard=True, jeans=False, shoe="shoe_leather", bulk=1.0):
    m = Model(name)
    wmat = "jeans" if jeans else "helm"
    # ---- pelvis + trousers (static pelvis, legs articulated) ----
    m.revolve(wmat, [(0.80, 0.001), (0.83, 0.115), (0.90, 0.155 * bulk), (0.985, 0.158 * bulk), (1.0, 0.001)], "y", (0, 0, 0), seg=16, scale=(1.0, 0.62))
    for sx in (-1, 1):
        x = sx * 0.088
        s = "l" if sx < 0 else "r"
        hip = (x * 1.05, 0.93, 0.0)
        knee = (x, 0.50, 0.0)
        with m.chain("thigh_" + s, [("leg" + s, 1.0, hip, X)]):
            limb(m, wmat, x, 0.0, [(0.50, 0.064), (0.62, 0.075), (0.78, 0.088 * bulk), (0.93, 0.086 * bulk)], seg=12, sc=(1.0, 1.05))
            ball(m, wmat, knee, 0.066)
        with m.chain("shin_" + s, [("leg" + s, 1.0, hip, X), ("knee" + s, -1.0, knee, X)]):
            limb(m, wmat, x, 0.0, [(0.085, 0.052), (0.14, 0.050), (0.30, 0.066), (0.40, 0.064), (0.50, 0.062)], seg=12, sc=(1.0, 1.05))
            # trouser cuff / break over the shoe
            m.revolve(wmat, [(0.085, 0.056), (0.125, 0.056)], "y", (x, 0, 0.0), seg=12, scale=(1.0, 1.05))
            # shoe: upper + toe cap + sole + heel
            m.rbox(shoe, (x, 0.062, -0.052), (0.098, 0.082, 0.275), 0.034)
            m.rbox(shoe, (x, 0.07, -0.145), (0.092, 0.062, 0.095), 0.03)
            m.box("sole", (x, 0.011, -0.05), (0.102, 0.022, 0.285))
            m.box("sole", (x, 0.02, 0.058), (0.098, 0.04, 0.07))
    # ---- torso: shirt, belt, collar, tie, lanyard ----
    with m.chain("torso", [("torso", -1.0, HIP, X)]):
        # shirt body tucked in at the waist, chest + shoulder yoke
        m.revolve("vest", [(0.955, 0.148 * bulk), (1.03, 0.150 * bulk), (1.16, 0.158 * bulk), (1.30, 0.178 * bulk), (1.38, 0.186), (1.43, 0.172), (1.46, 0.095), (1.475, 0.052)],
                  "y", (0, 0, 0), seg=22, scale=(1.0, 0.62 if not female else 0.60))
        if female:
            for sx in (-1, 1):
                ball(m, "vest", (sx * 0.052, 1.265, -0.062), 0.062, seg=10, sc=(1.0, 0.85))      # bust shaping
        # belt + buckle
        m.revolve("belt_leather", [(0.945, 0.152 * bulk), (0.985, 0.153 * bulk)], "y", (0, 0, 0), seg=22, scale=(1.0, 0.62))
        m.box("alu", (0, 0.965, -0.099 * bulk), (0.034, 0.03, 0.008))
        # placket + buttons
        m.box("cuff", (0, 1.19, -0.1135), (0.026, 0.46, 0.004)) if False else None
        for k in range(6):
            ball(m, "cuff", (0, 1.38 - k * 0.075, -0.1155 + (0.003 if k > 2 else 0)), 0.0065, seg=5)
        # neck + collar
        m.cyl(skin, (0, 1.455, 0), (0, 1.56, -0.004), 0.052, seg=10)
        m.revolve("vest", [(1.455, 0.064), (1.485, 0.066), (1.50, 0.058)], "y", (0, 0, 0.004), seg=14)
        for sx in (-1, 1):
            m.prism("vest", [(0.0, 0.0), (0.046, -0.002), (0.012, -0.055)], -0.0, 0.0) if False else None
            m.rbox("vest", (sx * 0.034, 1.478, -0.062), (0.046, 0.020, 0.036), 0.006, rot=sx * 0.5)     # collar points
        if tie:
            m.rbox(tie, (0, 1.36, -0.1235), (0.036, 0.22, 0.014), 0.005)
            m.rbox(tie, (0, 1.472, -0.0905), (0.032, 0.022, 0.016), 0.006)
            m.rbox(tie, (0, 1.25, -0.119), (0.050, 0.045, 0.012), 0.004)
        if lanyard:
            m.cyl("lanyard", (-0.058, 1.48, -0.05), (0.0, 1.255, -0.122), 0.0045, seg=4)
            m.cyl("lanyard", (0.058, 1.48, -0.05), (0.0, 1.255, -0.122), 0.0045, seg=4)
            m.rbox("badge", (0, 1.205, -0.123), (0.058, 0.085, 0.005), 0.004)
            m.box("lanyard", (0, 1.236, -0.1263), (0.058, 0.014, 0.002))
        for sx in (-1, 1):
            ball(m, "vest", (sx * SH, SHY, 0), 0.058, seg=10)
    # ---- head ----
    with m.chain("head", [("torso", -1.0, HIP, X), ("head", 1.0, (0, 1.52, 0), (0, 1, 0))]):
        head(m, skin, hair, hair_style, iris, headset, glasses, female)
    # ---- arms ----
    for sx in (-1, 1):
        s = "l" if sx < 0 else "r"
        sh = (sx * SH, SHY, 0.0)
        el = (sx * (SH + 0.015), ELB, 0.0)
        wr = (sx * (SH + 0.02), WRI, 0.0)
        axis_abd = (0, 0, sx)
        base = [("torso", -1.0, HIP, X), ("abd" + s, 1.0, sh, axis_abd), ("arm" + s, 1.0, sh, X)]
        sleeve_mat = "vest"
        with m.chain("uarm_" + s, base):
            x = sh[0] + sx * 0.005
            if sleeves == "short":
                limb(m, "vest", x, 0.0, [(1.235, 0.050), (1.32, 0.052), (1.40, 0.056)], seg=10)
                limb(m, skin, x, 0.0, [(ELB + 0.02, 0.040), (1.235, 0.047)], seg=10)
            else:
                limb(m, "vest", x, 0.0, [(ELB + 0.02, 0.043), (1.25, 0.049), (1.34, 0.053), (1.40, 0.056)], seg=10)
            ball(m, "vest" if sleeves != "short" else skin, el, 0.041, seg=8)
        with m.chain("farm_" + s, base + [("elb" + s, 1.0, el, X)]):
            x = wr[0]
            if sleeves == "short":
                limb(m, skin, x, 0.0, [(0.96, 0.031), (1.04, 0.036), (1.11, 0.043), (ELB, 0.041)], seg=10)
            else:
                limb(m, "vest", x, 0.0, [(1.0, 0.037), (1.06, 0.040), (1.11, 0.045), (ELB, 0.042)], seg=10)
                limb(m, skin, x, 0.0, [(0.945, 0.029), (1.0, 0.033)], seg=10)
                m.revolve("vest", [(0.99, 0.040), (1.02, 0.040)], "y", (x, 0, 0), seg=10)          # cuff
            if sleeves == "long":
                m.revolve("watch", [(0.985, 0.036), (1.005, 0.036)], "y", (x, 0, 0), seg=10) if sx < 0 else None
            elif sx < 0:
                m.revolve("watch", [(0.965, 0.035), (0.99, 0.035)], "y", (x, 0, 0), seg=10)
            hand(m, skin, sx, WRI + 0.01)
    return m


def build_all():
    staff_a = build_person("staff_a", "staff", skin="skin_3", hair="hair_brown", hair_style="ponytail", iris="iris_blue", female=True,
                           sleeves="short", headset=True, lanyard=True)
    staff_b = build_person("staff_b", "staff", skin="skin_2", hair="hair_black", hair_style="short", iris="iris_brown",
                           sleeves="long", headset=True, lanyard=True, bulk=1.04)
    staff_c = build_person("staff_c", "staff", skin="skin_1", hair="hair_grey", hair_style="side", iris="iris_blue", glasses=True,
                           sleeves="long", tie="tie_navy", lanyard=True, bulk=1.1)
    staff_d = build_person("staff_d", "staff", skin="skin_4", hair="hair_black", hair_style="bun", iris="iris_brown", female=True,
                           sleeves="short", lanyard=True)
    civ_a = build_person("civ", "civ", skin="skin_3", hair="hair_brown", hair_style="short", sleeves="short", lanyard=False, jeans=True,
                         shoe="shoe_leather")
    civ_b = build_person("civ_f", "civ", skin="skin_1", hair="hair_blond", hair_style="ponytail", iris="iris_blue", female=True,
                         sleeves="short", lanyard=False, jeans=True)
    civ_c = build_person("civ_d", "civ", skin="skin_4", hair="hair_black", hair_style="bald", sleeves="short", lanyard=False,
                         jeans=True, bulk=1.1)
    civ_d = build_person("civ_g", "civ", skin="skin_2", hair="hair_grey", hair_style="side", sleeves="long", lanyard=False, glasses=True)
    return [staff_a, staff_b, staff_c, staff_d, civ_a, civ_b, civ_c, civ_d]


if __name__ == "__main__":
    for m in build_all():
        t = m.write_glb(os.path.join(MM.OUT, m.name + ".glb"))
        print(f"{m.name:12s} {t:6d} tris")
