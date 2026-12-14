//! Collision world for the walking / driving player: signed-distance shapes, a cached outdoor world (building
//! footprints, aprons, roads, tower podiums) and a spatial index over the KSFO terminal walk map.
//!
//! Everything is plain data + pure functions so the controller in `sim::player` stays deterministic and testable.
use crate::data::airports::AirportDef;
use crate::data::real::geo::{self, GeoData, L_ROAD_MAJOR, L_ROAD_MINOR, L_SERVICE, P_APRON, P_TERMINAL};
use crate::render::scene::walkmap::{terminal_walk_map, TerminalWalkMap};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// What the player is standing on (drives footstep sounds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Terrazzo,
    Carpet,
    Asphalt,
    Grass,
    Metal,
}

// ---------------------------------------------------------------------------------------------------------------------
//  shapes
// ---------------------------------------------------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub enum Shape {
    Circle { c: [f32; 2], r: f32 },
    Capsule { a: [f32; 2], b: [f32; 2], r: f32 },
    /// oriented box: `rt` / `fw` unit axes, `half` extents along (rt, fw)
    Obb { c: [f32; 2], rt: [f32; 2], fw: [f32; 2], half: [f32; 2] },
}

fn len2(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// Closest point on segment a-b to p.
pub fn closest_on_seg(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> [f32; 2] {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    if l2 < 1e-9 {
        return a;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
    [a[0] + dx * t, a[1] + dz * t]
}

impl Shape {
    /// Signed distance (negative inside) and outward unit normal at `p`.
    pub fn sdf(&self, p: [f32; 2]) -> (f32, [f32; 2]) {
        match self {
            Shape::Circle { c, r } => {
                let d = [p[0] - c[0], p[1] - c[1]];
                let l = len2(d);
                if l < 1e-5 {
                    (-*r, [1.0, 0.0])
                } else {
                    (l - r, [d[0] / l, d[1] / l])
                }
            }
            Shape::Capsule { a, b, r } => {
                let q = closest_on_seg(*a, *b, p);
                let d = [p[0] - q[0], p[1] - q[1]];
                let l = len2(d);
                if l < 1e-5 {
                    let (sx, sz) = (b[0] - a[0], b[1] - a[1]);
                    let sl = len2([sx, sz]).max(1e-4);
                    (-*r, [-sz / sl, sx / sl])
                } else {
                    (l - r, [d[0] / l, d[1] / l])
                }
            }
            Shape::Obb { c, rt, fw, half } => {
                let d = [p[0] - c[0], p[1] - c[1]];
                let q = [d[0] * rt[0] + d[1] * rt[1], d[0] * fw[0] + d[1] * fw[1]];
                let qd = [q[0].abs() - half[0], q[1].abs() - half[1]];
                let ox = qd[0].max(0.0);
                let oz = qd[1].max(0.0);
                let out = (ox * ox + oz * oz).sqrt();
                if out > 1e-5 {
                    let g = [q[0].signum() * ox / out, q[1].signum() * oz / out];
                    (out, [rt[0] * g[0] + fw[0] * g[1], rt[1] * g[0] + fw[1] * g[1]])
                } else if qd[0] > qd[1] {
                    (qd[0], [rt[0] * q[0].signum(), rt[1] * q[0].signum()])
                } else {
                    (qd[1], [fw[0] * q[1].signum(), fw[1] * q[1].signum()])
                }
            }
        }
    }

    pub fn bbox(&self) -> [f32; 4] {
        match self {
            Shape::Circle { c, r } => [c[0] - r, c[1] - r, c[0] + r, c[1] + r],
            Shape::Capsule { a, b, r } => [a[0].min(b[0]) - r, a[1].min(b[1]) - r, a[0].max(b[0]) + r, a[1].max(b[1]) + r],
            Shape::Obb { c, rt, fw, half } => {
                let ex = rt[0].abs() * half[0] + fw[0].abs() * half[1];
                let ez = rt[1].abs() * half[0] + fw[1].abs() * half[1];
                [c[0] - ex, c[1] - ez, c[0] + ex, c[1] + ez]
            }
        }
    }
}

/// Oriented box from a heading (0 = -z, 90 = +x): `half_w` across, `half_l` along.
pub fn obb_heading(c: [f32; 2], heading_deg: f32, half_w: f32, half_l: f32) -> Shape {
    let r = heading_deg.to_radians();
    Shape::Obb { c, rt: [r.cos(), r.sin()], fw: [r.sin(), -r.cos()], half: [half_w, half_l] }
}

pub fn point_in_poly(p: [f32; 2], pts: &[[f32; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Signed distance to a polygon outline plus outward normal.
pub fn poly_sdf(pts: &[[f32; 2]], p: [f32; 2]) -> (f32, [f32; 2]) {
    let n = pts.len();
    let mut best = (f32::MAX, [0.0f32, 0.0]);
    for i in 0..n {
        let q = closest_on_seg(pts[i], pts[(i + 1) % n], p);
        let d = [p[0] - q[0], p[1] - q[1]];
        let l = len2(d);
        if l < best.0 {
            best = (l, if l < 1e-5 { [0.0, 0.0] } else { [d[0] / l, d[1] / l] });
        }
    }
    if point_in_poly(p, pts) {
        // inside: the normal that pushes out is the direction from p to the closest edge point
        (-best.0, [-best.1[0], -best.1[1]])
    } else {
        best
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  spatial hash
// ---------------------------------------------------------------------------------------------------------------------
#[derive(Default)]
pub struct Grid {
    cell: f32,
    map: HashMap<(i32, i32), Vec<u32>>,
}

impl Grid {
    pub fn new(cell: f32) -> Self {
        Self { cell, map: HashMap::new() }
    }
    pub fn insert(&mut self, bb: [f32; 4], id: u32) {
        let (x0, x1) = ((bb[0] / self.cell).floor() as i32, (bb[2] / self.cell).floor() as i32);
        let (z0, z1) = ((bb[1] / self.cell).floor() as i32, (bb[3] / self.cell).floor() as i32);
        if (x1 - x0 + 1) as i64 * (z1 - z0 + 1) as i64 > 4000 {
            return; // enormous polygon (land cover, water): never an obstacle
        }
        for cx in x0..=x1 {
            for cz in z0..=z1 {
                self.map.entry((cx, cz)).or_default().push(id);
            }
        }
    }
    /// ids of everything registered in cells touched by the circle (may contain duplicates across calls, not within).
    pub fn near(&self, p: [f32; 2], r: f32, out: &mut Vec<u32>) {
        out.clear();
        let (x0, x1) = (((p[0] - r) / self.cell).floor() as i32, ((p[0] + r) / self.cell).floor() as i32);
        let (z0, z1) = (((p[1] - r) / self.cell).floor() as i32, ((p[1] + r) / self.cell).floor() as i32);
        for cx in x0..=x1 {
            for cz in z0..=z1 {
                if let Some(v) = self.map.get(&(cx, cz)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  outdoor world
// ---------------------------------------------------------------------------------------------------------------------
pub struct Footprint {
    pub bb: [f32; 4],
    pub pts: Vec<[f32; 2]>,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub struct RoadSeg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub hw: f32,
    pub fast: bool,
}

pub struct StaticWorld {
    pub icao: &'static str,
    pub buildings: Vec<Footprint>,
    bgrid: Grid,
    pub terminals: Vec<Footprint>,
    tgrid: Grid,
    pub aprons: Vec<Footprint>,
    agrid: Grid,
    pub roads: Vec<RoadSeg>,
    rgrid: Grid,
    /// min x, min z, max x, max z of the area the player may roam
    pub bounds: [f32; 4],
    /// tower podiums (solid)
    pub podiums: Vec<Shape>,
}

fn bb_of(pts: &[[f32; 2]]) -> [f32; 4] {
    let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for q in pts {
        bb = [bb[0].min(q[0]), bb[1].min(q[1]), bb[2].max(q[0]), bb[3].max(q[1])];
    }
    bb
}

/// Tower podium (axis-aligned box, mirrors `push_tower_structure`).
pub fn tower_podium(tw: &crate::data::airports::TowerDef) -> Shape {
    let base_w = tw.cab_radius_m * 2.35;
    Shape::Obb { c: [tw.pos[0], tw.pos[2]], rt: [1.0, 0.0], fw: [0.0, -1.0], half: [base_w * 0.5 + 0.25, base_w * 0.85 * 0.5 + 0.25] }
}

/// A room only counts for a body whose feet are within this height of its floor (rooms stacked over open ground, such as
/// the raised concourse above the tower plaza, do not exist for someone walking underneath).
const ROOM_REACH: f32 = 1.5;
/// Ground around a tower is an open plaza even where the (coarse) terminal footprint polygon covers it.
const PLAZA_R: f32 = 44.0;

/// Where the ground-level lobby door of a tower is (north face of the podium) and a standing spot just outside it.
pub fn tower_ground_door(tw: &crate::data::airports::TowerDef) -> ([f32; 2], [f32; 2]) {
    let base_w = tw.cab_radius_m * 2.35;
    let zf = tw.pos[2] - base_w * 0.85 * 0.5;
    ([tw.pos[0], zf - 0.9], [tw.pos[0], zf - 3.4])
}

impl StaticWorld {
    fn build(ap: &AirportDef) -> StaticWorld {
        let mut w = StaticWorld {
            icao: ap.icao,
            buildings: Vec::new(),
            bgrid: Grid::new(64.0),
            terminals: Vec::new(),
            tgrid: Grid::new(64.0),
            aprons: Vec::new(),
            agrid: Grid::new(128.0),
            roads: Vec::new(),
            rgrid: Grid::new(96.0),
            bounds: [-1.0, -1.0, 1.0, 1.0],
            podiums: ap.towers.iter().map(tower_podium).collect(),
        };
        let mut push_poly = |list: &mut Vec<Footprint>, grid: &mut Grid, pts: Vec<[f32; 2]>, h: f32| {
            if pts.len() < 3 {
                return;
            }
            let bb = bb_of(&pts);
            if (bb[2] - bb[0]) * (bb[3] - bb[1]) > 4.0e6 {
                return;
            }
            grid.insert(bb, list.len() as u32);
            list.push(Footprint { bb, pts, h });
        };
        let geo: Option<GeoData> = geo::load_geo(ap.icao);
        if let Some(g) = geo {
            for q in g.polys {
                match q.kind {
                    P_APRON => push_poly(&mut w.aprons, &mut w.agrid, q.pts, q.height),
                    P_TERMINAL => push_poly(&mut w.terminals, &mut w.tgrid, q.pts, q.height),
                    geo::P_BUILDING | geo::P_HANGAR if q.height >= 2.5 => push_poly(&mut w.buildings, &mut w.bgrid, q.pts, q.height),
                    _ => {}
                }
            }
            for l in &g.lines {
                if l.level != 0 {
                    continue;
                }
                let fast = matches!(l.kind, L_SERVICE | L_ROAD_MAJOR | L_ROAD_MINOR);
                for s in l.pts.windows(2) {
                    let seg = RoadSeg { a: s[0], b: s[1], hw: l.width * 0.5, fast };
                    let m = seg.hw + 2.0;
                    let bb = [s[0][0].min(s[1][0]) - m, s[0][1].min(s[1][1]) - m, s[0][0].max(s[1][0]) + m, s[0][1].max(s[1][1]) + m];
                    w.rgrid.insert(bb, w.roads.len() as u32);
                    w.roads.push(seg);
                }
            }
        } else {
            for tm in ap.terminals {
                let r = tm.yaw_deg.to_radians();
                let (u, n) = ([r.cos(), r.sin()], [-r.sin(), r.cos()]);
                let (hl, hd) = (tm.size[0] * 0.5, tm.size[2] * 0.5);
                let mut pts = Vec::new();
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    pts.push([tm.center[0] + u[0] * hl * a + n[0] * hd * b, tm.center[1] + u[1] * hl * a + n[1] * hd * b]);
                }
                push_poly(&mut w.buildings, &mut w.bgrid, pts, tm.size[1]);
            }
        }
        // roam area: every runway, taxi node, terminal and tower plus a margin
        let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let mut add = |p: [f32; 2], m: f32| {
            bb = [bb[0].min(p[0] - m), bb[1].min(p[1] - m), bb[2].max(p[0] + m), bb[3].max(p[1] + m)];
        };
        for r in ap.runways {
            let (a, b) = ap.runway_endpoints(r);
            add(a, 120.0);
            add(b, 120.0);
        }
        for n in ap.taxi_nodes {
            add(n.pos, 200.0);
        }
        for t in ap.terminals {
            add(t.center, 250.0);
        }
        for t in ap.towers {
            add([t.pos[0], t.pos[2]], 300.0);
        }
        w.bounds = bb;
        w
    }

    pub fn buildings_near(&self, p: [f32; 2], r: f32, out: &mut Vec<u32>) {
        self.bgrid.near(p, r, out)
    }

    /// Distance beyond which building footprints are ignored when testing a circle of radius `r` at `p`.
    pub fn building_hit(&self, p: [f32; 2], r: f32) -> Option<(f32, [f32; 2])> {
        let mut ids = Vec::new();
        self.bgrid.near(p, r + 1.0, &mut ids);
        let mut best: Option<(f32, [f32; 2])> = None;
        for id in ids {
            let f = &self.buildings[id as usize];
            if p[0] < f.bb[0] - r || p[0] > f.bb[2] + r || p[1] < f.bb[1] - r || p[1] > f.bb[3] + r {
                continue;
            }
            let (d, n) = poly_sdf(&f.pts, p);
            if d < r && best.map_or(true, |b| d < b.0) {
                best = Some((d, n));
            }
        }
        for s in &self.podiums {
            let (d, n) = s.sdf(p);
            if d < r && best.map_or(true, |b| d < b.0) {
                best = Some((d, n));
            }
        }
        best
    }

    /// True when `p` lies inside a terminal footprint.
    pub fn in_terminal(&self, p: [f32; 2]) -> bool {
        if self.podiums.iter().any(|pod| match pod {
            Shape::Obb { c, .. } => (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) < PLAZA_R * PLAZA_R,
            _ => false,
        }) {
            return false;
        }
        let mut ids = Vec::new();
        self.tgrid.near(p, 0.5, &mut ids);
        ids.iter().any(|&i| {
            let f = &self.terminals[i as usize];
            p[0] >= f.bb[0] && p[0] <= f.bb[2] && p[1] >= f.bb[1] && p[1] <= f.bb[3] && point_in_poly(p, &f.pts)
        })
    }

    pub fn on_apron(&self, p: [f32; 2]) -> bool {
        let mut ids = Vec::new();
        self.agrid.near(p, 0.5, &mut ids);
        ids.iter().any(|&i| {
            let f = &self.aprons[i as usize];
            p[0] >= f.bb[0] && p[0] <= f.bb[2] && p[1] >= f.bb[1] && p[1] <= f.bb[3] && point_in_poly(p, &f.pts)
        })
    }

    /// Nearest road / taxiway line covering `p`: Some(fast) when `p` lies on a mapped line.
    fn on_line(&self, p: [f32; 2]) -> Option<bool> {
        let mut ids = Vec::new();
        self.rgrid.near(p, 0.5, &mut ids);
        let mut res: Option<bool> = None;
        for id in ids {
            let s = &self.roads[id as usize];
            let q = closest_on_seg(s.a, s.b, p);
            if len2([p[0] - q[0], p[1] - q[1]]) <= s.hw + 1.5 {
                res = Some(res.unwrap_or(false) || s.fast);
            }
        }
        res
    }

    pub fn is_paved(&self, p: [f32; 2]) -> bool {
        self.on_apron(p) || self.on_line(p).is_some()
    }

    /// Buggy speed limit at `p` in m/s: 40 km/h on service roads, 25 km/h on taxiways / apron, a crawl on grass.
    pub fn speed_cap(&self, p: [f32; 2]) -> f32 {
        match self.on_line(p) {
            Some(true) => 11.1,
            Some(false) => 7.0,
            None => {
                if self.on_apron(p) {
                    7.0
                } else {
                    4.2
                }
            }
        }
    }

    pub fn clamp_to_bounds(&self, p: [f32; 2]) -> [f32; 2] {
        [p[0].clamp(self.bounds[0], self.bounds[2]), p[1].clamp(self.bounds[1], self.bounds[3])]
    }
}

pub fn static_world(ap: &AirportDef) -> Arc<StaticWorld> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, Arc<StaticWorld>>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(w) = m.lock().unwrap().get(ap.icao) {
        return w.clone();
    }
    let w = Arc::new(StaticWorld::build(ap));
    m.lock().unwrap().insert(ap.icao, w.clone());
    w
}

// ---------------------------------------------------------------------------------------------------------------------
//  terminal walk-map index
// ---------------------------------------------------------------------------------------------------------------------
pub struct WalkIndex {
    walls: Grid,
    boxes: Grid,
    room_bb: Vec<Vec<[f32; 4]>>,
    /// jetbridge door pockets: (pos, outward dir, floor y)
    pub pockets: Vec<([f32; 2], [f32; 2], f32)>,
}

pub const POCKET_LEN: f32 = 6.0;
pub const POCKET_HALF_W: f32 = 1.2;

fn walk_index(map: &'static TerminalWalkMap) -> &'static WalkIndex {
    static IDX: OnceLock<WalkIndex> = OnceLock::new();
    IDX.get_or_init(|| {
        let mut walls = Grid::new(16.0);
        for (i, w) in map.walls.iter().enumerate() {
            let m = w.thickness * 0.5 + 0.6;
            walls.insert([w.a[0].min(w.b[0]) - m, w.a[1].min(w.b[1]) - m, w.a[0].max(w.b[0]) + m, w.a[1].max(w.b[1]) + m], i as u32);
        }
        let mut boxes = Grid::new(16.0);
        for (i, b) in map.boxes.iter().enumerate() {
            let m = b.half[0].max(b.half[1]) * 1.45 + 0.6;
            boxes.insert([b.c[0] - m, b.c[1] - m, b.c[0] + m, b.c[1] + m], i as u32);
        }
        let room_bb = map.rooms.iter().map(|r| r.polys.iter().map(|p| bb_of(p)).collect()).collect();
        let pockets = map.doors.iter().filter(|d| d.kind == "jetbridge").map(|d| (d.pos, d.dir, d.floor_y)).collect();
        WalkIndex { walls, boxes, room_bb, pockets }
    })
}

/// Terminal walk map + index handle for an airport.
#[derive(Clone, Copy)]
pub struct Walk {
    pub map: &'static TerminalWalkMap,
    idx: &'static WalkIndex,
}

pub fn walk_for(ap: &AirportDef) -> Walk {
    let map = terminal_walk_map(ap);
    Walk { map, idx: walk_index(map) }
}

impl Walk {
    pub fn boxes_near(&self, p: [f32; 2], r: f32, out: &mut Vec<u32>) {
        self.idx.boxes.near(p, r, out)
    }

    pub fn pocket_floor(&self, p: [f32; 2]) -> Option<f32> {
        for (pos, dir, fy) in &self.idx.pockets {
            let d = [p[0] - pos[0], p[1] - pos[1]];
            let s = d[0] * dir[0] + d[1] * dir[1];
            let l = (d[0] * dir[1] - d[1] * dir[0]).abs();
            if s > -0.3 && s < POCKET_LEN && l < POCKET_HALF_W {
                return Some(*fy);
            }
        }
        None
    }

    /// Walkable floor height at `p` for a body whose feet are at `y_ref` (None = open ground / not walkable room).
    pub fn floor_ref(&self, p: [f32; 2], y_ref: f32) -> Option<f32> {
        let m = self.map;
        for r in &m.ramps {
            let (dx, dz) = (r.b[0] - r.a[0], r.b[1] - r.a[1]);
            let l2 = dx * dx + dz * dz;
            if l2 < 1e-6 {
                continue;
            }
            let u = ((p[0] - r.a[0]) * dx + (p[1] - r.a[1]) * dz) / l2;
            let l = l2.sqrt();
            let across = ((p[0] - r.a[0]) * dz - (p[1] - r.a[1]) * dx) / l;
            if (0.0..=1.0).contains(&u) && across.abs() <= r.width * 0.5 {
                let y = r.y_a + (r.y_b - r.y_a) * u;
                if (y - y_ref).abs() < 0.9 {
                    return Some(y);
                }
            }
        }
        let mut best: Option<f32> = None;
        for (ri, r) in m.rooms.iter().enumerate() {
            let bbs = &self.idx.room_bb[ri];
            let hit = r.polys.iter().zip(bbs.iter()).any(|(poly, bb)| p[0] >= bb[0] && p[0] <= bb[2] && p[1] >= bb[1] && p[1] <= bb[3] && point_in_poly(p, poly));
            if hit && (r.floor_y - y_ref).abs() <= ROOM_REACH && best.map_or(true, |b| (r.floor_y - y_ref).abs() < (b - y_ref).abs()) {
                best = Some(r.floor_y);
            }
        }
        if best.is_none() && y_ref > 1.0 {
            return self.pocket_floor(p);
        }
        best
    }

    /// Id of the room containing `p` closest in height to `y_ref`.
    pub fn room_id(&self, p: [f32; 2], y_ref: f32) -> Option<u32> {
        let mut best: Option<(u32, f32)> = None;
        for (ri, r) in self.map.rooms.iter().enumerate() {
            let bbs = &self.idx.room_bb[ri];
            let hit = r.polys.iter().zip(bbs.iter()).any(|(poly, bb)| p[0] >= bb[0] && p[0] <= bb[2] && p[1] >= bb[1] && p[1] <= bb[3] && point_in_poly(p, poly));
            if hit && (r.floor_y - y_ref).abs() <= ROOM_REACH && best.map_or(true, |b| (r.floor_y - y_ref).abs() < (b.1 - y_ref).abs()) {
                best = Some((r.id, r.floor_y));
            }
        }
        best.map(|b| b.0)
    }

    /// Depenetrate a circle (radius `r`, feet at `y`, `h` tall) from walls and furniture; returns the corrected position.
    pub fn resolve(&self, mut p: [f32; 2], r: f32, y: f32, h: f32) -> [f32; 2] {
        let mut ids = Vec::new();
        for _ in 0..3 {
            self.idx.walls.near(p, r + 0.3, &mut ids);
            let mut moved = false;
            for &i in &ids {
                let w = &self.map.walls[i as usize];
                if !(w.y0 < y + h && w.y1 > y + 0.3) {
                    continue;
                }
                let q = closest_on_seg(w.a, w.b, p);
                let d = [p[0] - q[0], p[1] - q[1]];
                let l = len2(d);
                let lim = r + w.thickness * 0.5;
                if l < lim {
                    let n = if l < 1e-5 {
                        let (sx, sz) = (w.b[0] - w.a[0], w.b[1] - w.a[1]);
                        let sl = len2([sx, sz]).max(1e-4);
                        [-sz / sl, sx / sl]
                    } else {
                        [d[0] / l, d[1] / l]
                    };
                    p = [p[0] + n[0] * (lim - l), p[1] + n[1] * (lim - l)];
                    moved = true;
                }
            }
            self.idx.boxes.near(p, r + 0.3, &mut ids);
            for &i in &ids {
                let b = &self.map.boxes[i as usize];
                if !(b.y0 < y + h && b.y1 > y + 0.3) {
                    continue;
                }
                let (s, c) = b.yaw_deg.to_radians().sin_cos();
                let shape = Shape::Obb { c: b.c, rt: [c, s], fw: [s, -c], half: b.half };
                let (d, n) = shape.sdf(p);
                if d < r {
                    p = [p[0] + n[0] * (r - d), p[1] + n[1] * (r - d)];
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        p
    }

    /// Smallest clearance of a circle against walls / furniture (negative = overlapping), ignoring heights.
    pub fn clearance(&self, p: [f32; 2], r: f32, y: f32, h: f32) -> f32 {
        let mut ids = Vec::new();
        let mut best = f32::MAX;
        self.idx.walls.near(p, r + 0.5, &mut ids);
        for &i in &ids {
            let w = &self.map.walls[i as usize];
            if !(w.y0 < y + h && w.y1 > y + 0.3) {
                continue;
            }
            let q = closest_on_seg(w.a, w.b, p);
            best = best.min(len2([p[0] - q[0], p[1] - q[1]]) - w.thickness * 0.5 - r);
        }
        self.idx.boxes.near(p, r + 0.5, &mut ids);
        for &i in &ids {
            let b = &self.map.boxes[i as usize];
            if !(b.y0 < y + h && b.y1 > y + 0.3) {
                continue;
            }
            let (s, c) = b.yaw_deg.to_radians().sin_cos();
            best = best.min(Shape::Obb { c: b.c, rt: [c, s], fw: [s, -c], half: b.half }.sdf(p).0 - r);
        }
        best
    }

    /// Footstep surface in a room.
    pub fn surface_in(&self, room: u32) -> Surface {
        match self.map.room(room) {
            Some(r) if r.floor_y > 1.0 && r.name.starts_with("concourse") => Surface::Terrazzo,
            Some(r) if r.name.starts_with("departures") => Surface::Terrazzo,
            Some(_) => Surface::Carpet,
            None => Surface::Asphalt,
        }
    }
}
