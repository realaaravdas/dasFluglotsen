"""Shared helpers for baking real-world airport data (OSM + OurAirports + Terrarium DEM)."""
import math, os, sys, time, urllib.request, xml.etree.ElementTree as ET

CACHE = os.environ.get("DFL_CACHE", "/tmp/dfl_cache")
os.makedirs(CACHE, exist_ok=True)
UA = {"User-Agent": "dasFluglotsen-baker/1.0"}

def http_get(url, path=None, retries=4):
    if path and os.path.exists(path) and os.path.getsize(path) > 0:
        return open(path, "rb").read()
    last = None
    for i in range(retries):
        try:
            req = urllib.request.Request(url, headers=UA)
            data = urllib.request.urlopen(req, timeout=180).read()
            if path:
                open(path, "wb").write(data)
            return data
        except urllib.error.HTTPError as e:
            last = e
            if e.code in (400, 509):  # too many nodes / rate limited
                raise
            time.sleep(2 + 3 * i)
        except Exception as e:
            last = e
            time.sleep(2 + 3 * i)
    raise last

class Proj:
    """Local tangent-plane projection: x = east, z = south (game convention, heading 0 = -Z = north)."""
    def __init__(self, lat0, lon0):
        self.lat0, self.lon0 = lat0, lon0
        self.kx = 111320.0 * math.cos(math.radians(lat0))
        self.kz = 110574.0
    def fwd(self, lat, lon):
        return ((lon - self.lon0) * self.kx, -(lat - self.lat0) * self.kz)
    def inv(self, x, z):
        return (self.lat0 - z / self.kz, self.lon0 + x / self.kx)

def fetch_osm_bbox(s, w, n, e, depth=0):
    """Fetch OSM XML for bbox; recursively split on node-limit errors. Returns list of xml byte blobs."""
    key = "osm_%.5f_%.5f_%.5f_%.5f.xml" % (s, w, n, e)
    path = os.path.join(CACHE, key)
    url = "https://api.openstreetmap.org/api/0.6/map?bbox=%.6f,%.6f,%.6f,%.6f" % (w, s, e, n)
    try:
        http_get(url, path)
        return [path]
    except urllib.error.HTTPError as ex:
        if ex.code != 400 or depth > 4:
            raise
        ms, mw = (s + n) / 2, (w + e) / 2
        out = []
        for (a, b, c, d) in [(s, w, ms, mw), (s, mw, ms, e), (ms, w, n, mw), (ms, mw, n, e)]:
            out += fetch_osm_bbox(a, b, c, d, depth + 1)
        return out

class OSM:
    def __init__(self):
        self.nodes = {}      # id -> (lat, lon)
        self.node_tags = {}  # id -> tags
        self.ways = {}       # id -> (nds, tags)
        self.rels = {}       # id -> (members, tags)
    def load(self, path):
        for ev, el in ET.iterparse(path, events=("end",)):
            t = el.tag
            if t == "node":
                i = int(el.get("id"))
                self.nodes[i] = (float(el.get("lat")), float(el.get("lon")))
                tg = {c.get("k"): c.get("v") for c in el.findall("tag")}
                if tg:
                    self.node_tags[i] = tg
                el.clear()
            elif t == "way":
                i = int(el.get("id"))
                nds = [int(c.get("ref")) for c in el.findall("nd")]
                self.ways[i] = (nds, {c.get("k"): c.get("v") for c in el.findall("tag")})
                el.clear()
            elif t == "relation":
                i = int(el.get("id"))
                mem = [(m.get("type"), int(m.get("ref")), m.get("role")) for m in el.findall("member")]
                self.rels[i] = (mem, {c.get("k"): c.get("v") for c in el.findall("tag")})
                el.clear()

def dp_simplify(pts, tol):
    if len(pts) < 3:
        return pts
    keep = [False] * len(pts)
    keep[0] = keep[-1] = True
    stack = [(0, len(pts) - 1)]
    while stack:
        a, b = stack.pop()
        ax, az = pts[a]; bx, bz = pts[b]
        dx, dz = bx - ax, bz - az
        L = math.hypot(dx, dz) or 1e-9
        md, mi = 0, -1
        for i in range(a + 1, b):
            d = abs((pts[i][0] - ax) * dz - (pts[i][1] - az) * dx) / L
            if d > md:
                md, mi = d, i
        if md > tol:
            keep[mi] = True
            stack += [(a, mi), (mi, b)]
    return [p for p, k in zip(pts, keep) if k]

def ring_area(pts):
    a = 0.0
    for i in range(len(pts)):
        x1, z1 = pts[i]; x2, z2 = pts[(i + 1) % len(pts)]
        a += x1 * z2 - x2 * z1
    return a / 2.0

def assemble_rings(segments):
    """Join way node-id lists into closed rings (for multipolygon outers)."""
    segs = [list(s) for s in segments if len(s) >= 2]
    rings = []
    while segs:
        cur = segs.pop()
        changed = True
        while cur[0] != cur[-1] and changed:
            changed = False
            for i, s in enumerate(segs):
                if s[0] == cur[-1]:
                    cur += s[1:]; segs.pop(i); changed = True; break
                if s[-1] == cur[-1]:
                    cur += s[::-1][1:]; segs.pop(i); changed = True; break
                if s[-1] == cur[0]:
                    cur = s[:-1] + cur; segs.pop(i); changed = True; break
                if s[0] == cur[0]:
                    cur = s[::-1][:-1] + cur; segs.pop(i); changed = True; break
        if cur[0] == cur[-1] and len(cur) >= 4:
            rings.append(cur)
    return rings
