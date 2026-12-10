#!/usr/bin/env python3
"""Tiny numpy software rasteriser for eyeballing generated models without launching the game.

    from preview_model import render_views
    render_views(model, "/tmp/out_prefix", [("front", eye, target), ...], region=(zmin, zmax))

Colours come from make_models.MATS (livery_* are shown white / grey so the paint is visible), Lambert + sky fill + a crude
specular so that normals and silhouettes can be judged.  Only triangles with any vertex inside `region` (z range in model
space) are drawn so a nose close-up takes a couple of seconds.
"""
import numpy as np
from PIL import Image
import make_models as mm

LIVERY_VIEW = (0.90, 0.91, 0.93)


def _color(name):
    base = name.split("|")[0]
    if base in ("livery_body", "livery_tail"):
        return np.array(LIVERY_VIEW)
    if base == "livery_trim":
        return np.array([0.85, 0.75, 0.15])
    rgba = mm.MATS[base][0]
    return np.array(rgba[:3])


def _collect(model, region):
    tris = []
    for prims in [model.prims] + [g[1] for g in model.groups.values()]:
        for mat, d in prims.items():
            if not d["P"]:
                continue
            P = np.concatenate(d["P"]).astype(np.float64)
            N = np.concatenate(d["N"]).astype(np.float64)
            I = np.concatenate(d["I"]).astype(np.int64).reshape(-1, 3)
            if region is not None:
                z = P[:, 2]
                ok = (z[I] >= region[0]).any(1) & (z[I] <= region[1]).any(1)
                I = I[ok]
            if len(I):
                tris.append((P, N, I, _color(mat), mat))
    return tris


def render_view(tris, eye, target, size=(900, 600), fov=40.0, sun=(0.4, 0.8, -0.45), bg=(0.55, 0.68, 0.85)):
    W, H = size
    eye, target = np.asarray(eye, float), np.asarray(target, float)
    f = target - eye
    f /= np.linalg.norm(f)
    r = np.cross(f, [0, 1, 0])
    r /= np.linalg.norm(r)
    u = np.cross(r, f)
    tanf = np.tan(np.radians(fov) / 2)
    img = np.zeros((H, W, 3)) + np.array(bg)
    zbuf = np.full((H, W), 1e18)
    sun = np.asarray(sun, float)
    sun /= np.linalg.norm(sun)
    for P, N, I, col, mat in tris:
        rel = P - eye
        cx, cy, cz = rel @ r, rel @ u, rel @ f
        sx = (cx / np.maximum(cz, 1e-3) / tanf * (H / W) * 0.5 + 0.5) * W
        sy = (0.5 - cy / np.maximum(cz, 1e-3) / tanf * 0.5) * H
        view = -(rel / np.maximum(np.linalg.norm(rel, axis=1, keepdims=True), 1e-9))
        diff = np.clip(N @ sun, 0, 1)
        sky = 0.5 + 0.5 * N[:, 1]
        h = view + sun
        h /= np.maximum(np.linalg.norm(h, axis=1, keepdims=True), 1e-9)
        spec = np.clip(np.einsum("ij,ij->i", N, h), 0, 1) ** 40
        glassy = mat.startswith("glass")
        shade = 0.25 * sky[:, None] + 0.85 * diff[:, None]
        vc = col[None, :] * shade + (0.35 if glassy else 0.04) * spec[:, None]
        for (a, b, c) in I:
            if cz[a] < 0.1 or cz[b] < 0.1 or cz[c] < 0.1:
                continue
            xs, ys = sx[[a, b, c]], sy[[a, b, c]]
            x0, x1 = int(max(xs.min(), 0)), int(min(xs.max() + 1, W - 1))
            y0, y1 = int(max(ys.min(), 0)), int(min(ys.max() + 1, H - 1))
            if x1 <= x0 or y1 <= y0:
                continue
            den = (ys[1] - ys[2]) * (xs[0] - xs[2]) + (xs[2] - xs[1]) * (ys[0] - ys[2])
            if abs(den) < 1e-9:
                continue
            gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
            l0 = ((ys[1] - ys[2]) * (gx - xs[2]) + (xs[2] - xs[1]) * (gy - ys[2])) / den
            l1 = ((ys[2] - ys[0]) * (gx - xs[2]) + (xs[0] - xs[2]) * (gy - ys[2])) / den
            l2 = 1 - l0 - l1
            m = (l0 >= -1e-4) & (l1 >= -1e-4) & (l2 >= -1e-4)
            if not m.any():
                continue
            z = l0 * cz[a] + l1 * cz[b] + l2 * cz[c]
            zb = zbuf[y0:y1 + 1, x0:x1 + 1]
            m &= z < zb
            if not m.any():
                continue
            zb[m] = z[m]
            colr = l0[..., None] * vc[a] + l1[..., None] * vc[b] + l2[..., None] * vc[c]
            img[y0:y1 + 1, x0:x1 + 1][m] = colr[m]
    return Image.fromarray((np.clip(img, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8))


def render_views(model, prefix, views, region=None, size=(900, 600), fov=40.0):
    tris = _collect(model, region)
    outs = []
    for name, eye, target in views:
        im = render_view(tris, eye, target, size, fov)
        p = f"{prefix}_{name}.png"
        im.save(p)
        outs.append(p)
    return outs


def contact_sheet(paths, out, cols=2):
    ims = [Image.open(p) for p in paths]
    w, h = ims[0].size
    rows = (len(ims) + cols - 1) // cols
    sheet = Image.new("RGB", (w * cols, h * rows))
    for i, im in enumerate(ims):
        sheet.paste(im, ((i % cols) * w, (i // cols) * h))
    sheet.save(out)
    return out
