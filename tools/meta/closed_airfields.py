"""Airfield layouts for the two closed airports, written into their meta files for tools/bake_airport.py.

OpenStreetMap no longer maps the taxiways, aprons, stands or towers of Berlin Tempelhof (EDDI, a park since 2010) or
Hong Kong Kai Tak (VHHX, closed 1998, its runway now lined with towers), so the baker cannot find a sim graph there.
This script lays them out in the bake's local frame (metres, x east / z south, origin = the OurAirports reference point
of DE-0456 / HK-0099) and stores them as meta "synthetic" OSM features, "clear_zones" (today's city removed from the old
airfield), "land_fill" (areas forced back to land) and "way_overrides". Re-run it after changing a layout, then bake:

    python3 tools/meta/closed_airfields.py
    python3 tools/bake_airport.py EDDI
    python3 tools/bake_airport.py VHHX

Runways come from OurAirports' closed-runway records (09L/27R + 09R/27L at Tempelhof, 13/31 at Kai Tak); the rest is
approximate: Tempelhof's apron follows the inner face of its arc (fitted circle, centre (-550, -555), radius 588 m, to
the OSM footprint), Kai Tak's terminal and apron sit at the north-west end on the north-east side of the runway.
"""
import json
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))


class Layout:
    def __init__(self):
        self.nodes = {}
        self.ways = []
        self.points = []

    def node(self, name, p):
        self.nodes[name] = [round(p[0], 2), round(p[1], 2)]
        return name

    def way(self, tags, names):
        self.ways.append({"tags": tags, "nodes": names})

    def point(self, tags, p):
        self.points.append({"tags": tags, "at": [round(p[0], 2), round(p[1], 2)]})

    def area(self, tags, pts, prefix):
        names = [self.node("%s%d" % (prefix, i), p) for i, p in enumerate(pts)]
        self.way(tags, names + names[:1])

    def dump(self):
        return {"nodes": self.nodes, "ways": self.ways, "points": self.points}


def rect(f, s0, s1, t0, t1):
    return [f(s0, t0), f(s1, t0), f(s1, t1), f(s0, t1)]


# ------------------------------------------------------------------------------------------------------------------
# EDDI: Tempelhof. The arc's inner (field-side) face is a circle round C; the apron fills the concave side.
# ------------------------------------------------------------------------------------------------------------------
def eddi():
    C, R_FACE = (-550.0, -555.0), 588.0
    A0, A1 = -172.0, -82.0          # angular extent of the apron (atan2(z, x) round C, degrees)

    def P(r, a):
        a = math.radians(a)
        return (C[0] + r * math.cos(a), C[1] + r * math.sin(a))

    L = Layout()
    # apron: annular sector from 345 m out to just under the canopy
    pts = [P(R_FACE - 2.0, a) for a in frange(A0, A1, 3.0)] + [P(345.0, a) for a in frange(A1, A0, -3.0)]
    L.area({"aeroway": "apron", "surface": "concrete"}, pts, "AP")
    # apron taxilane along r = 445 with a stand lead-in at every stand
    gate_a = list(frange(-164.0, -92.0, 6.0))          # 13 gates under the canopy
    remote_a = [-155.0, -137.0, -119.0, -101.0]        # 4 remote stands on the outer apron
    lane = sorted(set([round(a, 1) for a in frange(A0 + 2.0, A1 - 2.0, 4.0)] + gate_a + remote_a))
    names = [L.node("TL%d" % i, P(445.0, a)) for i, a in enumerate(lane)]
    L.way({"aeroway": "taxilane", "ref": "A"}, names)
    idx = {a: n for a, n in zip(lane, names)}
    for k, a in enumerate(gate_a):
        L.way({"aeroway": "taxilane", "ref": "A"}, [idx[round(a, 1)], L.node("GL%d" % k, P(487.0, a))])
        L.point({"aeroway": "parking_position", "ref": str(k + 1)}, P(522.0, a))
    for k, a in enumerate(remote_a):
        L.way({"aeroway": "taxilane", "ref": "A"}, [idx[round(a, 1)], L.node("RL%d" % k, P(408.0, a))])
        L.point({"aeroway": "parking_position", "ref": "R%d" % (k + 1)}, P(376.0, a))
    w_end, e_end, mid = names[0], names[-1], idx[round(-119.0, 1)]
    # runway ends (OurAirports): 09L/27R west (-1164.1, -205.6) east (920.2, -354.2); 09R/27L west (-1064.9, 193.6)
    # east (1051.7, 110.9). Taxiway W: apron west end -> 09L threshold -> 09R threshold; E: apron east end round the
    # north of the field -> 27R threshold -> 27L threshold; C: apron middle -> across 27R -> 27L.
    L.way({"aeroway": "taxiway", "ref": "W"}, [w_end, L.node("W1", (-1080.0, -380.0)), L.node("W2", (-1164.1, -205.6))])
    L.way({"aeroway": "taxiway", "ref": "W"}, ["W2", L.node("W3", (-1130.0, 0.0)), L.node("W4", (-1064.9, 193.6))])
    L.way({"aeroway": "taxiway", "ref": "E"}, [e_end, L.node("E1", (-120.0, -880.0)), L.node("E2", (420.0, -660.0)),
                                               L.node("E3", (800.0, -470.0)), L.node("E4", (920.2, -354.2))])
    L.way({"aeroway": "taxiway", "ref": "E"}, ["E4", L.node("E5", (1000.0, -120.0)), L.node("E6", (1051.7, 110.9))])
    # C crosses 27R at x = -150 (on its centreline) and ends on 27L's centreline at x = -20
    z27r = -205.6 + (-150.0 + 1164.1) * (-354.2 + 205.6) / (920.2 + 1164.1)
    z27l = 193.6 + (-20.0 + 1064.9) * (110.9 - 193.6) / (1051.7 + 1064.9)
    L.way({"aeroway": "taxiway", "ref": "C"}, [mid, L.node("C1", (-430.0, -560.0)), L.node("C2", (-150.0, z27r)), L.node("C3", (-20.0, z27l))])
    # the tower stands at the east end of the arc, looking down the apron and across the field
    L.point({"aeroway": "tower", "height": "42", "name": "Tempelhof Heritage Tower"}, P(560.0, -76.0))
    meta = {
        # the arc (OSM footprint, 124 553 m2, mapped 8 m high) becomes the terminal: ~20 m with the hangar canopy
        "way_overrides": [{"near": [-959.0, -1041.0], "radius": 60.0, "min_area": 100000.0,
                           "set": {"aeroway": "terminal", "building": "terminal", "height": "20"}}],
        # allotment sheds and paths on the old apron
        "clear_zones": [[list(p) for p in [P(R_FACE - 3.0, a) for a in frange(A0 - 3, A1 + 8, 3.0)] + [P(330.0, a) for a in frange(A1 + 8, A0 - 3, -3.0)]]],
        "synthetic": L.dump(),
    }
    return meta


# ------------------------------------------------------------------------------------------------------------------
# VHHX: Kai Tak. Frame along runway 13/31: s metres from the 13 threshold towards 31, t metres to the right of the
# landing direction on 13 (south-west); the terminal area is at negative t (north-east of the runway).
# ------------------------------------------------------------------------------------------------------------------
def vhhx():
    A = (-213.7, -165.4)               # RWY 13 threshold (OurAirports HK-0099 le end)
    h = math.radians(133.0)
    d = (math.sin(h), -math.cos(h))
    n = (math.cos(h), math.sin(h))

    def f(s, t):
        return (A[0] + d[0] * s + n[0] * t, A[1] + d[1] * s + n[1] * t)

    L = Layout()
    L.area({"aeroway": "terminal", "building": "terminal", "height": "22", "name": "Kai Tak Passenger Terminal"},
           rect(f, -170.0, 170.0, -740.0, -650.0), "TB")
    L.area({"aeroway": "apron", "surface": "concrete"}, rect(f, -200.0, 320.0, -648.0, -175.0), "AP")
    # parallel taxiway J on the runway peninsula, entries at both ends and three exits for runway 13
    js = [-150.0, -60.0, 300.0, 990.0, 1590.0, 2190.0, 2735.0]
    jn = {s: L.node("J%d" % i, f(s, -110.0)) for i, s in enumerate(js)}
    L.way({"aeroway": "taxiway", "ref": "J"}, [jn[s] for s in js])
    L.way({"aeroway": "taxiway", "ref": "J"}, [jn[-60.0], L.node("R13", f(0.0, 0.0))])
    L.way({"aeroway": "taxiway", "ref": "J"}, [jn[2735.0], L.node("R31", f(2675.0, 0.0))])
    for k, (s_rw, s_j) in enumerate(((900.0, 990.0), (1500.0, 1590.0), (2100.0, 2190.0))):
        L.way({"aeroway": "taxiway", "ref": "J%d" % (k + 1)}, [L.node("X%d" % k, f(s_rw, 0.0)), jn[s_j]])
    # apron taxilane A with stand lead-ins, joined to J at both ends
    gate_s = [-138.0, -92.0, -46.0, 0.0, 46.0, 92.0, 138.0]
    remote_s = [-120.0, 0.0, 120.0, 240.0]
    lane = sorted(set([-150.0, 300.0] + gate_s + remote_s))
    ln = {s: L.node("A%d" % i, f(s, -470.0)) for i, s in enumerate(lane)}
    L.way({"aeroway": "taxilane", "ref": "A"}, [ln[s] for s in lane])
    L.way({"aeroway": "taxiway", "ref": "A"}, [ln[-150.0], jn[-150.0]])
    L.way({"aeroway": "taxiway", "ref": "B"}, [ln[300.0], jn[300.0]])
    for k, s in enumerate(gate_s):
        L.way({"aeroway": "taxilane", "ref": "A"}, [ln[s], L.node("GL%d" % k, f(s, -560.0))])
        L.point({"aeroway": "parking_position", "ref": str(k + 1)}, f(s, -598.0))
    for k, s in enumerate(remote_s):
        L.way({"aeroway": "taxilane", "ref": "A"}, [ln[s], L.node("RL%d" % k, f(s, -380.0))])
        L.point({"aeroway": "parking_position", "ref": "R%d" % (k + 1)}, f(s, -300.0))
    L.point({"aeroway": "tower", "height": "48", "name": "Kai Tak Control Tower"}, f(230.0, -700.0))
    meta = {
        # the runway peninsula and the terminal / apron area: Kai Tak's new towers, roads and the cruise terminal go
        "clear_zones": [[list(p) for p in rect(f, -160.0, 3000.0, -175.0, 125.0)],
                        [list(p) for p in rect(f, -260.0, 340.0, -790.0, -170.0)]],
        "land_fill": [[list(p) for p in rect(f, -260.0, 340.0, -790.0, -150.0)]],
        "synthetic": L.dump(),
    }
    return meta


def frange(a, b, step):
    out, x = [], a
    while (step > 0 and x <= b + 1e-9) or (step < 0 and x >= b - 1e-9):
        out.append(round(x, 4))
        x += step
    return out


def main():
    for icao, fn in (("EDDI", eddi), ("VHHX", vhhx)):
        path = os.path.join(HERE, icao + ".json")
        meta = json.load(open(path))
        for k in ("synthetic", "clear_zones", "land_fill", "way_overrides", "geo_only"):
            meta.pop(k, None)
        meta.update(fn())
        json.dump(meta, open(path, "w"), indent=1, sort_keys=True)
        print("%s: %d synthetic nodes, %d ways, %d points" % (icao, len(meta["synthetic"]["nodes"]), len(meta["synthetic"]["ways"]), len(meta["synthetic"]["points"])))


if __name__ == "__main__":
    main()
