#!/usr/bin/env python3
"""
Bake a real-world airport into dasFluglotsen game data.

  python3 tools/bake_airport.py KSFO [--radius-km 6] [--meta tools/meta/KSFO.json]

Sources (all open data):
  * OurAirports      -> runway thresholds, elevations, widths           (public domain)
  * OpenStreetMap    -> taxiways, aprons, terminals, buildings, roads,
                        rail, land use, water, holds, stands, tower     (ODbL, (c) OSM contributors)
  * AWS Terrarium    -> terrain elevation (SRTM/ASTER/NED composite)    (open)

Outputs:
  assets/real/<ICAO>.geo      binary vector geometry (see src/data/real/mod.rs for reader)
  assets/real/<ICAO>_lc.png   RGBA8 land cover  (R forest, G water, B built-up, A farmland)
  assets/real/<ICAO>_dem.png  16-bit gray terrain: height_m = v/16 - 500  (-500..3595 m, 6 cm steps; the old
                              v/40 - 200 encoding saturated at 1438 m, which flattened Denver)
  src/data/real/<icao>.rs     generated sim data (AirportDef)
"""
import argparse, csv, io, json, math, os, struct, sys
sys.path.insert(0, os.path.dirname(__file__))
from osmlib import *
import numpy as np
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# ---- geometry kinds (must match src/data/real/mod.rs) ----
P_APRON, P_TERMINAL, P_BUILDING, P_HANGAR, P_PARKING = 0, 1, 2, 3, 4
L_TAXIWAY, L_TAXILANE, L_ROAD_MAJOR, L_ROAD_MINOR, L_RAIL, L_JETBRIDGE, L_SERVICE, L_RUNWAY = 0, 1, 2, 3, 4, 5, 6, 7
PT_HOLD, PT_WINDSOCK, PT_PAPI, PT_TREE, PT_LAMP, PT_GATE = 0, 1, 2, 3, 4, 5

def main():
    # set/dict iteration over strings follows the per-process hash seed: pin it so two bakes of the same cached
    # data write byte-identical files (otherwise the generated taxi graph comes out in a different order every run)
    if os.environ.get("PYTHONHASHSEED") != "0":
        os.environ["PYTHONHASHSEED"] = "0"
        os.execv(sys.executable, [sys.executable] + sys.argv)
    ap_ = argparse.ArgumentParser()
    ap_.add_argument("icao")
    ap_.add_argument("--radius-km", type=float, default=6.0)
    ap_.add_argument("--dem-km", type=float, default=36.0)
    ap_.add_argument("--meta")
    ap_.add_argument("--no-dem", action="store_true")
    # closed airports (EDDI Tempelhof, VHHX Kai Tak): OurAirports lists them under another ident with closed runways,
    # and OSM no longer maps their taxiways/stands, so only the surroundings are baked and the airfield stays hand-made.
    # Each option can also be set in the meta file: "ourairports_ident", "closed_runways": true, "geo_only": true.
    ap_.add_argument("--ourairports", help="OurAirports ident to read the airport and runways from (default: ICAO)")
    ap_.add_argument("--closed-runways", action="store_true", help="keep runways OurAirports marks closed")
    ap_.add_argument("--geo-only", action="store_true", help="write .geo / land cover / DEM only, no Rust AirportDef")
    a = ap_.parse_args()
    icao = a.icao.upper()
    meta_path = a.meta or os.path.join(ROOT, "tools", "meta", icao + ".json")
    meta = json.load(open(meta_path)) if os.path.exists(meta_path) else {}
    src_ident = a.ourairports or meta.get("ourairports_ident") or icao
    closed_ok = a.closed_runways or bool(meta.get("closed_runways"))
    geo_only = a.geo_only or bool(meta.get("geo_only"))

    # ---------------- OurAirports ----------------
    apt_csv = http_get("https://davidmegginson.github.io/ourairports-data/airports.csv", os.path.join(CACHE, "airports.csv")).decode()
    run_csv = http_get("https://davidmegginson.github.io/ourairports-data/runways.csv", os.path.join(CACHE, "runways.csv")).decode()
    arow = [r for r in csv.DictReader(io.StringIO(apt_csv)) if r["ident"] == src_ident][0]
    lat0, lon0 = float(arow["latitude_deg"]), float(arow["longitude_deg"])
    elev_ft = int(float(arow["elevation_ft"] or 0))
    elev_m = elev_ft * 0.3048
    proj = Proj(lat0, lon0)
    R = a.radius_km * 1000.0
    print("%s %s  ARP %.5f %.5f  elev %d ft" % (icao, arow["name"], lat0, lon0, elev_ft))

    rws = []
    for r in csv.DictReader(io.StringIO(run_csv)):
        if r["airport_ident"] != src_ident or (r["closed"] == "1" and not closed_ok):
            continue
        try:
            la, lo = float(r["le_latitude_deg"]), float(r["le_longitude_deg"])
            ha, ho = float(r["he_latitude_deg"]), float(r["he_longitude_deg"])
        except ValueError:
            continue
        w_m = float(r["width_ft"] or 150) * 0.3048
        rws.append(dict(le=r["le_ident"], he=r["he_ident"], p_le=proj.fwd(la, lo), p_he=proj.fwd(ha, ho), width=w_m,
                        surface=r["surface"], le_disp=float(r["le_displaced_threshold_ft"] or 0) * 0.3048,
                        he_disp=float(r["he_displaced_threshold_ft"] or 0) * 0.3048, lighted=r["lighted"] == "1"))
    print("runways:", [(r["le"], r["he"]) for r in rws])

    # ---------------- OSM ----------------
    dlat = R / 110574.0
    dlon = R / (111320.0 * math.cos(math.radians(lat0)))
    files = fetch_osm_bbox(lat0 - dlat, lon0 - dlon, lat0 + dlat, lon0 + dlon)
    osm = OSM()
    for f in files:
        osm.load(f)
    print("osm: nodes %d ways %d rels %d" % (len(osm.nodes), len(osm.ways), len(osm.rels)))
    apply_meta_osm(osm, proj, meta)

    def way_pts(nds):
        return [proj.fwd(*osm.nodes[n]) for n in nds if n in osm.nodes]

    def height_of(tags, default):
        for k in ("height", "building:height"):
            if k in tags:
                try:
                    return float(tags[k].split()[0].replace("m", "").replace(",", "."))
                except Exception:
                    pass
        for k in ("building:levels", "levels"):
            if k in tags:
                try:
                    return max(float(tags[k]), 1) * 3.4 + 1.0
                except Exception:
                    pass
        return default

    polys = []   # (kind, height, pts, name)
    lines = []   # (kind, width, pts, ref)
    points = []  # (kind, x, z, heading, label)

    # multipolygon outer rings
    def rel_rings(rel):
        mem, tags = rel
        outers = [osm.ways[ref][0] for (t, ref, role) in mem if t == "way" and role in ("outer", "") and ref in osm.ways]
        return assemble_rings(outers)

    lc_polys = {"forest": [], "water": [], "urban": [], "farm": [], "grass": [], "wetland": []}
    building_polys = []

    def classify_area(tags):
        nat, lu, lei = tags.get("natural"), tags.get("landuse"), tags.get("leisure")
        if nat in ("wood", "tree_row") or lu in ("forest",) or tags.get("landcover") == "trees":
            return "forest"
        if nat in ("water", "bay") or tags.get("waterway") == "riverbank" or lu in ("reservoir", "basin"):
            return "water"
        if nat in ("wetland", "mud"):
            return "wetland"
        if lu in ("residential", "commercial", "industrial", "retail", "railway", "garages", "construction", "military") or tags.get("amenity") == "parking":
            return "urban"
        if lu in ("farmland", "farmyard", "orchard", "vineyard", "meadow", "greenhouse_horticulture", "allotments"):
            return "farm"
        if lei in ("park", "golf_course", "pitch", "garden", "recreation_ground") or lu in ("grass", "recreation_ground", "village_green", "cemetery"):
            return "grass"
        return None

    def add_area(ring_pts, tags):
        if len(ring_pts) < 4:
            return
        aw = tags.get("aeroway")
        if aw == "apron":
            polys.append((P_APRON, 0.0, ring_pts, tags.get("name", "")))
        elif aw == "terminal" or (tags.get("building") and aw in ("terminal",)):
            polys.append((P_TERMINAL, height_of(tags, 22.0), ring_pts, tags.get("name", "")))
        elif aw == "hangar":
            polys.append((P_HANGAR, height_of(tags, 16.0), ring_pts, tags.get("name", "")))
        elif tags.get("building") and tags.get("building") not in ("no",):
            b = tags["building"]
            dflt = {"house": 7.0, "residential": 9.0, "apartments": 14.0, "hangar": 16.0, "industrial": 9.0, "warehouse": 9.0,
                    "commercial": 12.0, "retail": 8.0, "garage": 3.5, "parking": 12.0, "roof": 5.0, "shed": 3.0, "hotel": 22.0,
                    "office": 20.0, "train_station": 12.0, "terminal": 20.0}.get(b, 8.0)
            kind = P_TERMINAL if (b == "terminal" or tags.get("aeroway") == "terminal") else (P_HANGAR if b == "hangar" else P_BUILDING)
            polys.append((kind, height_of(tags, dflt), ring_pts, tags.get("name", "")))
        elif tags.get("amenity") == "parking" and tags.get("parking") in ("multi-storey", "multi_storey"):
            polys.append((P_PARKING, height_of(tags, 16.0), ring_pts, ""))
        cls = classify_area(tags)
        if cls:
            lc_polys[cls].append(ring_pts)
        if aw in ("apron", "taxiway", "runway") or tags.get("aeroway") == "aerodrome":
            pass

    for wid, (nds, tags) in osm.ways.items():
        if len(nds) >= 4 and nds[0] == nds[-1]:
            if tags.get("area") == "no":
                continue
            add_area(way_pts(nds), tags)
    for rid, rel in osm.rels.items():
        tags = rel[1]
        if tags.get("type") != "multipolygon":
            continue
        for ring in rel_rings(rel):
            pts = way_pts(ring)
            add_area(pts, tags)

    # linear features
    road_w = {"motorway": 26, "motorway_link": 10, "trunk": 20, "trunk_link": 9, "primary": 14, "primary_link": 8, "secondary": 11,
              "secondary_link": 7, "tertiary": 9, "tertiary_link": 6, "residential": 7, "unclassified": 7, "service": 5, "living_street": 6}
    taxi_ways = []  # (nds, ref, width)
    for wid, (nds, tags) in osm.ways.items():
        aw = tags.get("aeroway")
        hw = tags.get("highway")
        pts = None
        if aw in ("taxiway", "taxilane") and not (len(nds) >= 4 and nds[0] == nds[-1] and tags.get("area") == "yes"):
            try:
                w = float(tags.get("width", "").replace("m", "") or 0)
            except Exception:
                w = 0
            taxi_ways.append((nds, tags.get("ref", ""), w if w > 5 else (23.0 if aw == "taxiway" else 15.0), aw))
        elif aw == "jet_bridge":
            lines.append((L_JETBRIDGE, 3.6, way_pts(nds), ""))
        elif hw in road_w and tags.get("tunnel") not in ("yes", "building_passage", "culvert") and tags.get("area") != "yes":
            if hw == "service" and tags.get("service") in ("driveway",):
                continue
            kind = L_ROAD_MAJOR if hw in ("motorway", "motorway_link", "trunk", "trunk_link", "primary", "secondary") else (L_SERVICE if hw == "service" else L_ROAD_MINOR)
            lanes = tags.get("lanes")
            w = road_w[hw]
            try:
                if lanes:
                    w = max(w, float(lanes) * 3.6 + 1.5)
            except Exception:
                pass
            br = tags.get("bridge") not in (None, "no")
            try:
                lay = int(tags.get("layer", "0"))
            except Exception:
                lay = 0
            lvl = min(3, max(lay, 1 if br else 0)) if (br or lay > 0) else 0
            lines.append((kind, w, way_pts(nds), lvl))
        elif tags.get("railway") in ("rail", "light_rail", "monorail", "subway") and tags.get("tunnel") != "yes" and tags.get("service") != "yard":
            lines.append((L_RAIL, 5.0, way_pts(nds), 1 if tags.get("bridge") not in (None, "no") else 0))
        elif tags.get("waterway") in ("river", "stream", "canal", "drain") and tags.get("tunnel") != "yes":
            wl = {"river": 14, "canal": 10, "stream": 3, "drain": 3}[tags["waterway"]]
            lc_polys.setdefault("waterline", []).append((way_pts(nds), wl))

    for nid, tags in osm.node_tags.items():
        if nid not in osm.nodes:
            continue
        x, z = proj.fwd(*osm.nodes[nid])
        aw = tags.get("aeroway")
        if aw == "holding_position":
            points.append((PT_HOLD, x, z, 0.0, tags.get("ref", "")))
        elif aw == "windsock":
            points.append((PT_WINDSOCK, x, z, 0.0, ""))
        elif aw == "navigationaid" and "papi" in (tags.get("navigationaid") or "").lower():
            points.append((PT_PAPI, x, z, 0.0, ""))
        elif tags.get("natural") == "tree":
            points.append((PT_TREE, x, z, 0.0, ""))
        elif tags.get("highway") == "street_lamp":
            points.append((PT_LAMP, x, z, 0.0, ""))

    # ---------------- Runways ----------------
    game_rw = []
    for r in rws:
        (ax, az), (bx, bz) = r["p_he"], r["p_le"]   # designator_a = he, heading from he toward le? (see below)
    # Game convention: heading_deg = direction of travel when operating toward designator_a; node_a sits at the
    # *arrival threshold* of designator_a (start of landing roll). So A = threshold of ident A, heading = bearing A -> opposite end.
    def bearing(p, q):
        dx, dz = q[0] - p[0], q[1] - p[1]
        return (math.degrees(math.atan2(dx, -dz)) + 360.0) % 360.0
    for r in rws:
        # name A as the lower-numbered ident like the existing hand-authored data (28R/10L keeps hand order below via meta)
        a_id, b_id, pa, pb = r["le"], r["he"], r["p_le"], r["p_he"]
        hdg = bearing(pa, pb)
        cx, cz = (pa[0] + pb[0]) / 2, (pa[1] + pb[1]) / 2
        L = math.hypot(pb[0] - pa[0], pb[1] - pa[1])
        game_rw.append(dict(name="%s/%s" % (a_id, b_id), a=a_id, b=b_id, pa=pa, pb=pb, hdg=hdg, center=(cx, cz), length=L, width=r["width"]))
    # partner (simultaneous parallel) detection
    for i, r in enumerate(game_rw):
        r["pair"] = None
        for j, o in enumerate(game_rw):
            if i == j:
                continue
            dh = abs((r["hdg"] - o["hdg"] + 180) % 360 - 180)
            dh = min(dh, abs(dh - 180))
            lat = abs((o["center"][0] - r["center"][0]) * math.cos(math.radians(r["hdg"])) + (o["center"][1] - r["center"][1]) * math.sin(math.radians(r["hdg"])))
            if dh < 4 and 100 < lat < 700:
                r["pair"] = o["name"]

    # ---------------- Taxi graph ----------------
    # vertices keyed by osm node id; junction nodes preserved, curves simplified
    usage = {}
    for nds, ref, w, aw in taxi_ways:
        for n in set(nds):
            usage[n] = usage.get(n, 0) + 1
    verts = []     # [x, z]
    vkey = {}
    edges = []     # (i, j, ref)
    def vget(nid):
        if nid in vkey:
            return vkey[nid]
        verts.append(list(proj.fwd(*osm.nodes[nid])))
        vkey[nid] = len(verts) - 1
        return vkey[nid]
    centerlines = []  # for rendering: (width, pts, ref, aw)
    for nds, ref, w, aw in taxi_ways:
        nds = [n for n in nds if n in osm.nodes]
        if len(nds) < 2:
            continue
        pts_full = [proj.fwd(*osm.nodes[n]) for n in nds]
        centerlines.append((w, pts_full, ref, aw))
        # split at junctions
        cut = [0] + [i for i in range(1, len(nds) - 1) if usage.get(nds[i], 0) > 1] + [len(nds) - 1]
        for ca, cb in zip(cut, cut[1:]):
            seg_n = nds[ca:cb + 1]
            seg_p = [proj.fwd(*osm.nodes[n]) for n in seg_n]
            simp = dp_simplify(seg_p, 5.0)
            # map simplified points back to node ids by position
            idx = {p: n for p, n in zip(seg_p, seg_n)}
            ids = [idx[p] for p in simp]
            for u, v in zip(ids, ids[1:]):
                if u != v:
                    edges.append((vget(u), vget(v), ref or "T"))
    # merge near-coincident vertices (unshared joins) with a 3 m spatial hash
    remap = list(range(len(verts)))
    grid = {}
    for i, (x, z) in enumerate(verts):
        k = (int(x // 3), int(z // 3))
        hit = None
        for dx in (-1, 0, 1):
            for dz in (-1, 0, 1):
                for j in grid.get((k[0] + dx, k[1] + dz), []):
                    if math.hypot(verts[j][0] - x, verts[j][1] - z) < 3.0:
                        hit = j
        if hit is None:
            grid.setdefault(k, []).append(i)
        else:
            remap[i] = hit
    edges = [(remap[u], remap[v], r) for u, v, r in edges if remap[u] != remap[v]]
    # compact
    used = sorted(set([u for u, v, r in edges] + [v for u, v, r in edges]))
    newid = {o: i for i, o in enumerate(used)}
    verts = [verts[o] for o in used]
    edges = list({(min(newid[u], newid[v]), max(newid[u], newid[v]), r) for u, v, r in edges})
    print("taxi graph: %d verts %d edges" % (len(verts), len(edges)))

    def pseg_dist(p, a, b):
        ax, az = a; bx, bz = b; px, pz = p
        dx, dz = bx - ax, bz - az
        L2 = dx * dx + dz * dz or 1e-9
        t = max(0.0, min(1.0, ((px - ax) * dx + (pz - az) * dz) / L2))
        qx, qz = ax + t * dx, az + t * dz
        return math.hypot(px - qx, pz - qz), t, (qx, qz)

    # runway nodes & chains
    rw_nodes = []  # dict(id,pos,kind)
    rw_chain = {}
    extra_edges = []
    for r in game_rw:
        chain = [(0.0, "RW%s_A" % r["a"], r["pa"], "RunwayEnd"), (1.0, "RW%s_B" % r["a"], r["pb"], "RunwayEnd")]
        r["node_a"], r["node_b"] = "RW%s_A" % r["a"], "RW%s_B" % r["a"]
        rw_chain[r["name"]] = chain
    # connect taxi endpoints / near-runway vertices
    deg = {}
    for u, v, rf in edges:
        deg[u] = deg.get(u, 0) + 1; deg[v] = deg.get(v, 0) + 1
    ci = 0
    for vi, p in enumerate(verts):
        for r in game_rw:
            d, t, q = pseg_dist(p, r["pa"], r["pb"])
            if d < r["width"] / 2 + 28 and 0.01 < t < 0.99 or (d < r["width"] / 2 + 28 and (t <= 0.01 or t >= 0.99) and deg.get(vi, 0) <= 1):
                if deg.get(vi, 0) > 2:
                    continue
                t = max(0.0, min(1.0, t))
                if t <= 0.001 or t >= 0.999:
                    # attach straight to runway end node
                    nm = r["node_a"] if t <= 0.5 else r["node_b"]
                    extra_edges.append((("v", vi), ("n", nm), "T"))
                    continue
                ci += 1
                nid = "RX%d" % ci
                rw_chain[r["name"]].append((t, nid, q, "Taxi"))
                extra_edges.append((("v", vi), ("n", nid), "T"))
    # runway-runway crossings
    for i, r in enumerate(game_rw):
        for o in game_rw[i + 1:]:
            (x1, z1), (x2, z2) = r["pa"], r["pb"]; (x3, z3), (x4, z4) = o["pa"], o["pb"]
            den = (x1 - x2) * (z3 - z4) - (z1 - z2) * (x3 - x4)
            if abs(den) < 1e-6:
                continue
            tt = ((x1 - x3) * (z3 - z4) - (z1 - z3) * (x3 - x4)) / den
            uu = -((x1 - x2) * (z1 - z3) - (z1 - z2) * (x1 - x3)) / den
            if 0.01 < tt < 0.99 and 0.01 < uu < 0.99:
                ci += 1
                nid = "RX%d" % ci
                q = (x1 + tt * (x2 - x1), z1 + tt * (z2 - z1))
                rw_chain[r["name"]].append((tt, nid, q, "Taxi"))
                rw_chain[o["name"]].append((uu, nid, q, "Taxi"))

    # ---------------- terminals ----------------
    def obb(pts):
        best = None
        for k in range(len(pts)):
            x1, z1 = pts[k]; x2, z2 = pts[(k + 1) % len(pts)]
            ang = math.atan2(z2 - z1, x2 - x1)
            c, s = math.cos(-ang), math.sin(-ang)
            rp = [(x * c - z * s, x * s + z * c) for x, z in pts]
            minx, maxx = min(p[0] for p in rp), max(p[0] for p in rp)
            minz, maxz = min(p[1] for p in rp), max(p[1] for p in rp)
            area = (maxx - minx) * (maxz - minz)
            if best is None or area < best[0]:
                best = (area, ang, minx, maxx, minz, maxz)
        area, ang, minx, maxx, minz, maxz = best
        cxr, czr = (minx + maxx) / 2, (minz + maxz) / 2
        c, s = math.cos(ang), math.sin(ang)
        cx, cz = cxr * c - czr * s, cxr * s + czr * c
        w, d = maxx - minx, maxz - minz
        yaw = (math.degrees(math.atan2(math.cos(ang), -math.sin(ang))) if False else (math.degrees(ang) + 90.0)) % 360.0
        # heading of the long axis in game convention (0 = north = -z)
        hdg = (math.degrees(math.atan2(math.cos(ang), -math.sin(ang)))) % 360.0
        if d > w:
            w, d = d, w
            hdg = (hdg + 90.0) % 360.0
        return (cx, cz), (w, d), hdg
    term_polys = [p for p in polys if p[0] == P_TERMINAL and ring_area(p[2]) != 0 and abs(ring_area(p[2])) > 400]
    term_polys.sort(key=lambda p: -abs(ring_area(p[2])))
    terminals = []
    for k, (kind, h, pts, name) in enumerate(term_polys[:14]):
        (cx, cz), (w, d), hdg = obb(pts)
        terminals.append(dict(name=name or ("Terminal %d" % (k + 1)), c=(cx, cz), w=w, d=d, h=min(h, 40.0), yaw=hdg))
    # ---------------- stands / gates ----------------
    stands = []
    for nid, tags in osm.node_tags.items():
        if nid in osm.nodes and tags.get("aeroway") in ("gate", "parking_position"):
            x, z = proj.fwd(*osm.nodes[nid])
            if math.hypot(x, z) > 4500:
                continue
            stands.append(dict(pos=(x, z), ref=tags.get("ref", ""), kind=tags.get("aeroway")))
    # also parking_position ways (lines): use midpoint
    for wid, (nds, tags) in osm.ways.items():
        if tags.get("aeroway") == "parking_position":
            pts = way_pts(nds)
            if pts:
                stands.append(dict(pos=pts[len(pts) // 2], ref=tags.get("ref", ""), kind="parking_position"))
    # dedupe by 12 m
    dd = []
    for s in sorted(stands, key=lambda s: (s["kind"] != "gate", s["ref"] == "")):
        if all(math.hypot(s["pos"][0] - t["pos"][0], s["pos"][1] - t["pos"][1]) > 14 for t in dd):
            dd.append(s)
    stands = dd
    print("stands: %d, terminals: %d" % (len(stands), len(terminals)))

    def nearest_term_pt(p):
        best = None
        for (kind, h, pts, name) in term_polys:
            for k in range(len(pts)):
                d, t, q = pseg_dist(p, pts[k], pts[(k + 1) % len(pts)])
                if best is None or d < best[0]:
                    best = (d, q)
        return best

    gates = []
    for s in stands:
        nt = nearest_term_pt(s["pos"])
        if nt is None:
            continue
        s["dterm"], s["tq"] = nt
        gates.append(s)
    gates.sort(key=lambda s: s["dterm"])
    gate_sel = [g for g in gates if g["dterm"] < 140][:60]
    remote_sel = [g for g in gates if g["dterm"] >= 140 and math.hypot(*g["pos"]) < 3000][:10]
    remote_sel = sorted(remote_sel, key=lambda g: -g["dterm"])[:6]
    print("gates %d remote %d" % (len(gate_sel), len(remote_sel)))

    # ---------------- tower ----------------
    towers = []
    for nid, tags in osm.node_tags.items():
        if nid in osm.nodes and tags.get("aeroway") == "tower" or (nid in osm.nodes and tags.get("man_made") == "tower" and tags.get("tower:type") == "air_traffic_control"):
            x, z = proj.fwd(*osm.nodes[nid])
            try:
                h = float(tags.get("height", "").replace("m", "") or 0)
            except Exception:
                h = 0
            towers.append(dict(pos=(x, z), h=h, name=tags.get("name", "")))
    for wid, (nds, tags) in osm.ways.items():
        if tags.get("aeroway") == "tower" or tags.get("tower:type") == "air_traffic_control":
            pts = way_pts(nds)
            if pts:
                cx = sum(p[0] for p in pts) / len(pts); cz = sum(p[1] for p in pts) / len(pts)
                towers.append(dict(pos=(cx, cz), h=height_of(tags, 0), name=tags.get("name", "")))
    print("towers:", len(towers))
    # rank: genuine ATC towers first (named tower / ATC, not concourse ramp or historic), taller first; drop near-duplicates
    def tscore(t):
        n = t["name"].lower()
        sc = 0
        if "tower" in n or "atc" in n or "control" in n or "air traffic" in n: sc += 2
        if any(b in n for b in ("concourse", "ramp", "vorfeld", "historic", "alter", "old ", "apron")): sc -= 4
        return (sc, t["h"])
    towers.sort(key=tscore, reverse=True)
    uniq = []
    for t in towers:
        if all(math.hypot(t["pos"][0] - u["pos"][0], t["pos"][1] - u["pos"][1]) > 120 for u in uniq):
            uniq.append(t)
    towers = [t for t in uniq if tscore(t)[0] > -2][:2] or uniq[:1]
    leg_t = meta.get("legacy_towers", [])
    if len(leg_t) < 2:
        towers = towers[:1]
    if meta.get("tower"):
        towers = [dict(pos=proj.fwd(*meta["tower"]["latlon"]), h=meta["tower"].get("h", 0), name=meta["tower"].get("name", ""))]
    if not towers:
        # no tower mapped: place it beside the terminal closest to the runway field centre
        cx = sum(r["center"][0] for r in rws_c) / len(rws_c) if (rws_c := [g for g in game_rw]) else 0.0
        cz = sum(r["center"][1] for r in rws_c) / len(rws_c) if rws_c else 0.0
        best = None
        for t in terminals:
            d = math.hypot(t["c"][0] - cx, t["c"][1] - cz)
            if best is None or d < best[0]:
                best = (d, t)
        if best:
            t = best[1]
            ang = math.radians(t["yaw"])
            off = t["d"] * 0.5 + 70.0
            towers = [dict(pos=(t["c"][0] + math.cos(ang) * off, t["c"][1] + math.sin(ang) * off), h=0, name="")]
        else:
            towers = [dict(pos=(cx, cz + 250.0), h=0, name="")]
    if len(leg_t) >= 2 and len(towers) < 2 and terminals:
        far = max(terminals, key=lambda t: math.hypot(t["c"][0] - towers[0]["pos"][0], t["c"][1] - towers[0]["pos"][1]))
        towers.append(dict(pos=(far["c"][0], far["c"][1] + far["d"] * 0.5 + 70.0), h=0, name=leg_t[1].get("name", "")))
    towers = towers[:2]

    # ---------------- emit .geo ----------------
    outdir = os.path.join(ROOT, "assets", "real"); os.makedirs(outdir, exist_ok=True)
    def clip(pts):
        return pts
    out = bytearray(b"DFLG")
    out += struct.pack("<I", 1)
    # optionally simplify/clip polys
    keep_polys = []
    for kind, h, pts, name in polys:
        if kind in (P_APRON, P_TERMINAL, P_BUILDING, P_HANGAR, P_PARKING):
            p2 = pts[:-1] if pts[0] == pts[-1] else pts
            if len(p2) < 3:
                continue
            if max(abs(p[0]) for p in p2) > R or max(abs(p[1]) for p in p2) > R:
                continue
            if kind != P_APRON and abs(ring_area(p2)) < 12:
                continue
            keep_polys.append((kind, h, p2))
    out += struct.pack("<I", len(keep_polys))
    for kind, h, p2 in keep_polys:
        out += struct.pack("<BfI", kind, h, len(p2))
        for x, z in p2:
            out += struct.pack("<ff", x, z)
    all_lines = []
    for w, pts, ref, aw in centerlines:
        all_lines.append((L_TAXIWAY if aw == "taxiway" else L_TAXILANE, w, pts))
    for kind, w, pts, extra in lines:
        if len(pts) >= 2:
            all_lines.append((kind | ((extra if isinstance(extra, int) else 0) << 4), w, dp_simplify(pts, 1.2)))
    for r in game_rw:
        all_lines.append((L_RUNWAY, r["width"], [r["pa"], r["pb"]]))
    out += struct.pack("<I", len(all_lines))
    for kind, w, pts in all_lines:
        out += struct.pack("<BfI", kind, w, len(pts))
        for x, z in pts:
            out += struct.pack("<ff", x, z)
    # points; compute hold-position headings later (zero)
    pts_out = [p for p in points if abs(p[1]) < R and abs(p[2]) < R]
    out += struct.pack("<I", len(pts_out))
    for kind, x, z, hdg, lab in pts_out:
        out += struct.pack("<Bfff", kind, x, z, hdg)
    open(os.path.join(outdir, icao + ".geo"), "wb").write(out)
    print("geo: %d polys %d lines %d points  (%.1f MB)" % (len(keep_polys), len(all_lines), len(pts_out), len(out) / 1e6))

    # ---------------- land cover raster ----------------
    LC = 4096
    span = 2 * R
    def px(p):
        return ((p[0] + R) / span * LC, (p[1] + R) / span * LC)
    layers = {}
    for name in ("forest", "water", "urban", "farm"):
        im = Image.new("L", (LC, LC), 0)
        layers[name] = im
    def paint(name, ring):
        if len(ring) >= 3:
            ImageDraw.Draw(layers[name]).polygon([px(p) for p in ring], fill=255)
    for ring in lc_polys["farm"]:
        paint("farm", ring)
    for ring in lc_polys["urban"]:
        paint("urban", ring)
    for ring in lc_polys["wetland"]:
        paint("water", ring) if False else None
    for ring in lc_polys["forest"]:
        paint("forest", ring)
    for ring in lc_polys["grass"]:   # parks override urban/forest/farm for their area
        for nm in ("forest", "urban", "farm"):
            ImageDraw.Draw(layers[nm]).polygon([px(p) for p in ring], fill=0)
    for ring in lc_polys["water"]:
        paint("water", ring)
    for pts, wl in lc_polys.get("waterline", []):
        ImageDraw.Draw(layers["water"]).line([px(p) for p in pts], fill=255, width=max(1, int(wl / span * LC)))
    # --- sea from coastline: rasterise the coastline as a barrier, flood-label the rest, and classify each region
    # by which side of the coast it lies on (OSM convention: land on the left, water on the right) ---
    from scipy import ndimage
    coast = [nds for wid, (nds, tags) in osm.ways.items() if tags.get("natural") == "coastline"]
    coast_pts = []
    for nds in coast:
        pts = [proj.fwd(*osm.nodes[n]) for n in nds if n in osm.nodes]
        if len(pts) >= 2:
            coast_pts.append(pts)
    water_rings = []
    open_chains = coast_pts
    if coast_pts:
        barrier = Image.new("L", (LC, LC), 0)
        bd = ImageDraw.Draw(barrier)
        for pts in coast_pts:
            bd.line([px(p) for p in pts], fill=255, width=3)
        free = np.array(barrier) == 0
        labels, nlab = ndimage.label(free)
        votes = np.zeros(nlab + 1, np.int64)
        off = 9.0   # metres either side of the coast
        def pix(p):
            x, y = px(p)
            return int(x), int(y)
        for pts in coast_pts:
            for p, q in zip(pts, pts[1:]):
                dx, dz = q[0] - p[0], q[1] - p[1]
                L_ = math.hypot(dx, dz)
                if L_ < 1e-6:
                    continue
                n_s = max(1, int(L_ // 120))
                for k in range(n_s):
                    t = (k + 0.5) / n_s
                    mx, mz = p[0] + dx * t, p[1] + dz * t
                    rx, rz = -dz / L_, dx / L_      # right of travel in (east, south) coordinates
                    for sgn, wgt in ((1, 1), (-1, -1)):
                        sx, sz = pix((mx + rx * off * sgn, mz + rz * off * sgn))
                        if 0 <= sx < LC and 0 <= sz < LC:
                            lb = labels[sz, sx]
                            if lb > 0:
                                votes[lb] += wgt
        water_lab = votes > 0
        water_lab[0] = False
        sea = water_lab[labels]
        # the barrier pixels themselves belong to whichever side is water-adjacent: dilate by one pixel
        sea = ndimage.binary_dilation(sea, iterations=2) & (np.array(barrier) > 0) | sea
        wl = np.array(layers["water"])
        wl[sea] = 255
        layers["water"] = Image.fromarray(wl)
    # meta "land_fill": areas that were airfield (Kai Tak's terminal reclamation, the nullah under its apron) read as
    # open land whatever OSM maps there today
    for ring in meta.get("land_fill", []):
        for nm in ("forest", "water", "urban", "farm"):
            ImageDraw.Draw(layers[nm]).polygon([px(p) for p in ring], fill=0)
    rgba = np.zeros((LC, LC, 4), np.uint8)
    for k, nm in enumerate(("forest", "water", "urban", "farm")):
        rgba[:, :, k] = np.array(layers[nm])
    # airport pavements etc shouldn't read as water/forest: clear under aprons & runways handled in shader via geo meshes.
    Image.fromarray(rgba, "RGBA").save(os.path.join(outdir, icao + "_lc.png"), optimize=True)
    print("landcover written; coast chains:", len(open_chains))

    # ---------------- DEM ----------------
    if not a.no_dem:
        bake_dem(icao, lat0, lon0, a.dem_km * 1000.0, outdir)

    # ---------------- Rust AirportDef ----------------
    if geo_only:
        print("geo only: no Rust AirportDef written (the airfield stays hand-made)")
        return
    emit_rust(icao, arow, meta, elev_ft, lat0, lon0, game_rw, rw_chain, extra_edges, verts, edges, centerlines,
              gate_sel, remote_sel, terminals, towers, nearest_term_pt, deg, proj)

def point_in_ring(p, ring):
    x, z = p
    inside = False
    j = len(ring) - 1
    for i in range(len(ring)):
        (xi, zi), (xj, zj) = ring[i], ring[j]
        if (zi > z) != (zj > z) and x < (xj - xi) * (z - zi) / (zj - zi + 1e-12) + xi:
            inside = not inside
        j = i
    return inside


def apply_meta_osm(osm, proj, meta):
    """Edit the OSM data before it is parsed, from the meta file (all coordinates local metres, x east / z south):
      "clear_zones":   polygons where today's city is removed (an area whose centroid is inside, a tagged node inside,
                       the inside part of a line; coastline / water / waterways stay): Kai Tak's runway is now lined
                       with towers.
      "way_overrides": [{"near": [x, z], "radius": m, "min_area": m2, "set": {tags}}]: retag the building whose
                       footprint centroid is near (Tempelhof's arc becomes the terminal, with a real height).
      "synthetic":     {"nodes": {name: [x, z]}, "ways": [{"tags": {...}, "nodes": [names]}], "points": [{"tags": {...},
                       "at": [x, z]}]}: map features OSM no longer has (taxiways, aprons, stands, terminal, tower of a
                       closed airport); they then go through the normal pipeline, so the sim graph is baked from them."""
    zones = [[tuple(p) for p in z] for z in meta.get("clear_zones", [])]
    loc = lambda n: proj.fwd(*osm.nodes[n]) if n in osm.nodes else None
    def centroid(nds):
        pts = [q for q in (loc(n) for n in nds) if q]
        if not pts:
            return None
        return (sum(q[0] for q in pts) / len(pts), sum(q[1] for q in pts) / len(pts))
    def keep(tags):
        return tags.get("natural") in ("coastline", "water", "bay", "strait") or "waterway" in tags or tags.get("place") is not None
    if zones:
        inside = lambda p: p is not None and any(point_in_ring(p, z) for z in zones)
        removed = [0, 0, 0]
        for rid in list(osm.rels):
            mem, tags = osm.rels[rid]
            if keep(tags):
                continue
            outer = [ref for (t, ref, role) in mem if t == "way" and role in ("outer", "") and ref in osm.ways]
            if outer and inside(centroid(osm.ways[outer[0]][0])):
                del osm.rels[rid]
                removed[0] += 1
        next_id = min(list(osm.ways) + [0]) - 1
        for wid in list(osm.ways):
            nds, tags = osm.ways[wid]
            if not tags or keep(tags):
                continue
            if len(nds) >= 4 and nds[0] == nds[-1]:
                if inside(centroid(nds)):
                    del osm.ways[wid]
                    removed[1] += 1
                continue
            flags = [inside(loc(n)) for n in nds]
            if not any(flags):
                continue
            del osm.ways[wid]
            removed[1] += 1
            run = []
            for n, f in zip(nds + [None], flags + [True]):
                if f:
                    if len(run) >= 2:
                        osm.ways[next_id] = (run, tags)
                        next_id -= 1
                    run = []
                else:
                    run.append(n)
        for nid in list(osm.node_tags):
            if not keep(osm.node_tags[nid]) and inside(loc(nid)):
                del osm.node_tags[nid]
                removed[2] += 1
        print("clear zones: removed %d relations, %d ways (lines cut at the zone edge), %d tagged nodes" % tuple(removed))
    for ov in meta.get("way_overrides", []):
        near, rad, amin = ov["near"], ov.get("radius", 50.0), ov.get("min_area", 0.0)
        def match(nds):
            c = centroid(nds)
            pts = [q for q in (loc(n) for n in nds) if q]
            return c and math.hypot(c[0] - near[0], c[1] - near[1]) < rad and len(pts) >= 3 and abs(ring_area(pts)) >= amin
        hits = 0
        for wid, (nds, tags) in osm.ways.items():
            if "building" in tags and match(nds):
                tags.update(ov["set"])
                hits += 1
        for rid, (mem, tags) in osm.rels.items():
            outer = [ref for (t, ref, role) in mem if t == "way" and role in ("outer", "") and ref in osm.ways]
            if "building" in tags and outer and match(osm.ways[outer[0]][0]):
                tags.update(ov["set"])
                hits += 1
        print("override near (%.0f, %.0f): %d building(s) retagged" % (near[0], near[1], hits))
    syn = meta.get("synthetic")
    if syn:
        nid = min(list(osm.nodes) + [0]) - 1
        wid = min(list(osm.ways) + [0]) - 1
        names = {}
        for name, (x, z) in syn.get("nodes", {}).items():
            osm.nodes[nid] = proj.inv(x, z)
            names[name] = nid
            nid -= 1
        for w in syn.get("ways", []):
            osm.ways[wid] = ([names[n] for n in w["nodes"]], dict(w["tags"]))
            wid -= 1
        for p in syn.get("points", []):
            osm.nodes[nid] = proj.inv(*p["at"])
            osm.node_tags[nid] = dict(p["tags"])
            nid -= 1
        print("synthetic: %d nodes, %d ways, %d points" % (len(names), len(syn.get("ways", [])), len(syn.get("points", []))))


def despike(h):
    """Replace single bad source pixels (VHHX had 9 reading 1.1-3.5 km next to sea-level ones, KSEA/KLAX ocean holes)
    with the 5x5 median: nothing real differs from its 175 m neighbourhood median by more than 150 m at 35 m/px
    (the Alps at LSGG have no such pixel)."""
    from scipy import ndimage
    med = ndimage.median_filter(h, size=5, mode="nearest")
    bad = np.abs(h - med) > 150.0
    return np.where(bad, med, h)


def bake_dem(icao, lat0, lon0, size_m, outdir):
    z = 12
    n = 2 ** z
    def tile_xy(lat, lon):
        x = (lon + 180.0) / 360.0 * n
        y = (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n
        return x, y
    half = size_m / 2
    dlat = half / 110574.0; dlon = half / (111320.0 * math.cos(math.radians(lat0)))
    x0, y1 = tile_xy(lat0 - dlat, lon0 - dlon); x1, y0 = tile_xy(lat0 + dlat, lon0 + dlon)
    tx0, tx1, ty0, ty1 = int(x0), int(x1), int(y0), int(y1)
    W, H = (tx1 - tx0 + 1) * 256, (ty1 - ty0 + 1) * 256
    mosaic = np.zeros((H, W), np.float32)
    for tx in range(tx0, tx1 + 1):
        for ty in range(ty0, ty1 + 1):
            url = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/%d/%d/%d.png" % (z, tx, ty)
            data = http_get(url, os.path.join(CACHE, "dem_%d_%d_%d.png" % (z, tx, ty)))
            im = np.array(Image.open(io.BytesIO(data)).convert("RGB"), np.float32)
            h = im[:, :, 0] * 256 + im[:, :, 1] + im[:, :, 2] / 256 - 32768
            mosaic[(ty - ty0) * 256:(ty - ty0 + 1) * 256, (tx - tx0) * 256:(tx - tx0 + 1) * 256] = h
    N = 1024
    # sample the mosaic on the local metric grid (x east, z south)
    xs = (np.arange(N) + 0.5) / N * size_m - half
    zs = (np.arange(N) + 0.5) / N * size_m - half
    lon = lon0 + xs / (111320.0 * math.cos(math.radians(lat0)))
    lat = lat0 - zs / 110574.0
    fx = ((lon + 180.0) / 360.0 * n - tx0) * 256 - 0.5
    fy = ((1 - np.arcsinh(np.tan(np.radians(lat))) / math.pi) / 2 * n - ty0) * 256 - 0.5
    gx, gy = np.meshgrid(fx, fy)
    x0i = np.clip(np.floor(gx).astype(int), 0, W - 2); y0i = np.clip(np.floor(gy).astype(int), 0, H - 2)
    tx_ = np.clip(gx - x0i, 0, 1); ty_ = np.clip(gy - y0i, 0, 1)
    h = (mosaic[y0i, x0i] * (1 - tx_) * (1 - ty_) + mosaic[y0i, x0i + 1] * tx_ * (1 - ty_) +
         mosaic[y0i + 1, x0i] * (1 - tx_) * ty_ + mosaic[y0i + 1, x0i + 1] * tx_ * ty_)
    # no-data holes in the ocean tiles read as kilometres deep (KJFK -19.7 km): nothing below -200 m is ever visible
    h = np.maximum(h, -200.0)
    h = despike(h)
    enc = np.clip(np.round((h + 500.0) * 16.0), 0, 65535).astype(np.uint16)
    Image.fromarray(enc).save(os.path.join(outdir, icao + "_dem.png"))
    print("dem: range %.1f..%.1f m, %d px over %.0f km" % (h.min(), h.max(), N, size_m / 1000))

def emit_rust(icao, arow, meta, elev_ft, lat0, lon0, game_rw, rw_chain, extra_edges, verts, edges, centerlines,
              gate_sel, remote_sel, terminals, towers, nearest_term_pt, deg, proj):
    L = []
    nodes = []   # (id, x, z, kind, hdg, cargo)
    eds = []     # (from, to, name)
    vid = lambda i: "T%d" % i
    for i, (x, z) in enumerate(verts):
        nodes.append((vid(i), x, z, "Taxi", 0.0, False))
    for u, v, rf in edges:
        eds.append((vid(u), vid(v), rf))
    def hdg_rw(r): return r["hdg"]
    for r in game_rw:
        chain = sorted(rw_chain[r["name"]], key=lambda c: c[0])
        for t, nid, q, kind in chain:
            hd = r["hdg"] if kind == "RunwayEnd" and nid == r["node_a"] else ((r["hdg"] + 180) % 360 if kind == "RunwayEnd" else 0.0)
            nodes.append((nid, q[0], q[1], kind, hd, False))
        for c0, c1 in zip(chain, chain[1:]):
            eds.append((c0[1], c1[1], r["a"]))
    for (k0, a0), (k1, a1), nm in extra_edges:
        eds.append((vid(a0) if k0 == "v" else a0, vid(a1) if k1 == "v" else a1, nm))
    # gates
    taxi_idx = [(i, p) for i, p in enumerate(verts)]
    def nearest_taxi(p, maxd=600):
        best = None
        for i, q in taxi_idx:
            d = math.hypot(p[0] - q[0], p[1] - q[1])
            if best is None or d < best[0]:
                best = (d, i)
        return best
    def bearing(p, q):
        return (math.degrees(math.atan2(q[0] - p[0], -(q[1] - p[1]))) + 360.0) % 360.0
    used_ids = set()
    def uid(base):
        s = "".join(ch if ch.isalnum() else "" for ch in base) or "X"
        k = s; n = 2
        while k in used_ids:
            k = "%s%d" % (s, n); n += 1
        used_ids.add(k); return k
    for kind, sel in (("Gate", gate_sel), ("RemoteStand", remote_sel)):
        for g in sel:
            gid = ("G_" if kind == "Gate" else "R_") + uid(g["ref"] or ("S%d" % len(used_ids)))
            hd = bearing(g["pos"], g["tq"]) if kind == "Gate" else 0.0
            nt = nearest_taxi(g["pos"])
            if kind == "RemoteStand":
                hd = bearing(g["pos"], verts[nt[1]]) if nt else 0.0
            nodes.append((gid, g["pos"][0], g["pos"][1], kind, hd, kind == "RemoteStand" and sel.index(g) < 2))
            if nt:
                eds.append((gid, vid(nt[1]), (g["ref"] or "G")[:1]))
    # keep only the connected component containing runways
    adj = {}
    for a_, b_, nm in eds:
        adj.setdefault(a_, set()).add(b_); adj.setdefault(b_, set()).add(a_)
    start = game_rw[0]["node_a"]
    seen = {start}; st = [start]
    while st:
        c = st.pop()
        for nb in adj.get(c, ()):
            if nb not in seen:
                seen.add(nb); st.append(nb)
    nodes = [n for n in nodes if n[0] in seen]
    _seen_ids = set(); _dd = []
    for n in nodes:
        if n[0] not in _seen_ids:
            _seen_ids.add(n[0]); _dd.append(n)
    nodes = _dd
    eds = list(dict.fromkeys((a_, b_, nm) for a_, b_, nm in eds if a_ != b_))
    eds = [e for e in eds if e[0] in seen and e[1] in seen]
    print("sim graph: %d nodes %d edges (of which gates %d)" % (len(nodes), len(eds), sum(1 for n in nodes if n[3] in ("Gate", "RemoteStand"))))
    q = lambda s: json.dumps(s, ensure_ascii=False)
    L.append("// @generated by tools/bake_airport.py from OpenStreetMap + OurAirports data. DO NOT EDIT BY HAND.")
    L.append("// Map data (c) OpenStreetMap contributors, ODbL. Runway data: OurAirports (public domain).")
    L.append("use crate::data::airlines::RegionTag;")
    L.append("use crate::data::airports::*;")
    L.append("use crate::data::airports::SpecialFeature::*;")
    L.append("use crate::data::airports::TaxiNodeKind::*;")
    L.append("use crate::data::airports::TerminalStyle::*;")
    L.append("use crate::{rw, tedge, term, tnode, tower};")
    L.append("")
    L.append("pub const %s: AirportDef = AirportDef {" % icao)
    L.append("    icao: %s, iata: %s," % (q(icao), q(meta.get("iata", arow.get("iata_code", icao[1:])))))
    L.append("    name: %s, city: %s, country: %s," % (q(meta.get("name", arow["name"])), q(meta.get("city", arow["municipality"])), q(meta.get("country", arow["iso_country"]))))
    L.append("    region: RegionTag::%s, difficulty: %d, unlock_cost: %d, latitude_deg: %.4f, elevation_ft: %d," % (meta.get("region", "US"), meta.get("difficulty", 3), meta.get("unlock_cost", 1000), lat0, elev_ft))
    L.append("    description: %s," % q(meta.get("description", "")))
    L.append("    famous_for: %s," % q(meta.get("famous_for", "")))
    L.append("    special_feature: %s," % meta.get("special_feature", "SuperHub"))
    L.append("    runways: &[")
    for r in game_rw:
        pair = "Some(%s)" % q(r["pair"]) if r["pair"] else "None"
        leg = {x["name"].replace(" ", ""): x for x in meta.get("legacy_runways", [])}
        lg = leg.get(r["name"]) or leg.get("%s/%s" % (r["b"], r["a"])) or {}
        steep = lg.get("steep", 3.0); curved = "true" if lg.get("curved") else "false"
        ils = "true" if lg.get("ils", True) else "false"
        L.append("        rw!(%s, %s, %s, %.2f, %.2f, %.2f, %.2f, %.2f, %s, %s, %.2f, %s, %s, %s)," % (
            q(r["name"]), q(r["a"]), q(r["b"]), r["hdg"], r["center"][0], r["center"][1], r["length"], r["width"], ils, pair, steep, curved, q(r["node_a"]), q(r["node_b"])))
    L.append("    ],")
    L.append("    taxi_nodes: &[")
    for nid, x, z, kind, hd, cargo in nodes:
        L.append("        tnode!(%s, %.1f, %.1f, %s, %.1f, %s)," % (q(nid), x, z, kind, hd, "true" if cargo else "false"))
    L.append("    ],")
    L.append("    taxi_edges: &[")
    for a_, b_, nm in eds:
        L.append("        tedge!(%s, %s, %s)," % (q(a_), q(b_), q(nm)))
    L.append("    ],")
    L.append("    terminals: &[")
    for t in terminals:
        L.append("        term!(%s, %.1f, %.1f, %.1f, %.1f, %.1f, %.1f, Concourse, [0.80, 0.83, 0.87])," % (q(t["name"]), t["c"][0], t["c"][1], t["w"], t["h"], t["d"], t["yaw"]))
    L.append("    ],")
    L.append("    towers: &[")
    for i, t in enumerate(towers):
        nm = t["name"] or (meta.get("legacy_towers", [{}] * 2)[min(i, 1)].get("name") if meta.get("legacy_towers") else None) or meta.get("tower", {}).get("name") or ("%s Tower" % icao)
        lt = meta.get("legacy_towers") or [{}]
        cab = t["h"] if t["h"] > 20 else max(lt[min(i, len(lt) - 1)].get("h", 60.0), 45.0)
        L.append("        tower!(%s, %s, %.1f, %.1f, %.1f, 9.0, %s)," % (q("%s_T%d" % (icao, i)), q(nm), t["pos"][0], t["pos"][1], cab, "true" if i == 0 else "false"))
    L.append("    ],")
    L.append("    landmarks: &[],")
    L.append("};")
    os.makedirs(os.path.join(ROOT, "src", "data", "real"), exist_ok=True)
    open(os.path.join(ROOT, "src", "data", "real", icao.lower() + ".rs"), "w").write("\n".join(L) + "\n")

if __name__ == "__main__":
    main()
