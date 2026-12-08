#!/usr/bin/env python3
"""Download CC0 photo-scanned PBR materials from Poly Haven (polyhaven.com) and pack them into
assets/textures/L<layer>_albedo.png and L<layer>_pbr.png (RGBA: normal.xy, roughness, AO), 1024x1024.
Layer indices match src/render/textures.rs.   Textures: CC0 1.0, (c) the Poly Haven contributors."""
import io, json, os, sys
sys.path.insert(0, os.path.dirname(__file__))
from osmlib import http_get, CACHE
import numpy as np
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LAYERS = {0: "aerial_asphalt_01", 1: "aerial_grass_rock", 2: "concrete_pavement", 9: "grey_roof_tiles"}

def fetch_map(asset, key, files):
    url = files[key]["1k"]["jpg"]["url"]
    return Image.open(io.BytesIO(http_get(url, os.path.join(CACHE, os.path.basename(url))))).convert("RGB")

out = os.path.join(ROOT, "assets", "textures"); os.makedirs(out, exist_ok=True)
for layer, asset in LAYERS.items():
    files = json.loads(http_get("https://api.polyhaven.com/files/" + asset, os.path.join(CACHE, asset + ".json")))
    alb = fetch_map(asset, "Diffuse", files).resize((1024, 1024), Image.LANCZOS)
    nor = np.array(fetch_map(asset, "nor_gl", files).resize((1024, 1024), Image.LANCZOS))
    rough = np.array(fetch_map(asset, "Rough", files).convert("L").resize((1024, 1024), Image.LANCZOS))
    try:
        ao = np.array(fetch_map(asset, "AO", files).convert("L").resize((1024, 1024), Image.LANCZOS))
    except Exception:
        ao = np.full((1024, 1024), 255, np.uint8)
    a = np.array(alb); a = np.dstack([a, np.full((1024, 1024), 255, np.uint8)])
    p = np.dstack([nor[:, :, 0], nor[:, :, 1], rough, ao])
    Image.fromarray(a, "RGBA").save(os.path.join(out, "L%d_albedo.png" % layer), optimize=True)
    Image.fromarray(p, "RGBA").save(os.path.join(out, "L%d_pbr.png" % layer), optimize=True)
    print("layer", layer, asset, "ok")
open(os.path.join(out, "LICENSE.txt"), "w").write("Textures: CC0 1.0 Universal, from Poly Haven (https://polyhaven.com): " + ", ".join(LAYERS.values()) + "\n")
