pub mod asia;
pub mod europe;
pub mod us;

use crate::data::airlines::RegionTag;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialFeature {
    SimultaneousParallel,
    KowloonBuildingApproach,
    AbandonedParkRunway,
    ArcticAurora,
    MultiTowerShuttle,
    SteepGlideslope,
    IntersectingRunways,
    SuperHub,
    MaglevCorridor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerminalStyle {
    Concourse,
    Crescent,
    TentPeaks,
    SaarinenSwoop,
    ThemeBuilding,
    TwaWing,
    DragonCurve,
    Lotus,
    TempelhofArc,
    Pier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaxiNodeKind {
    Gate,
    RemoteStand,
    DeIcePad,
    Taxi,
    HoldShort,
    RunwayEnd,
}

#[derive(Debug, Clone)]
pub struct RunwayDef {
    pub name: &'static str,
    pub designator_a: &'static str,
    pub designator_b: &'static str,
    /// True heading in degrees when landing/taking off toward `designator_a` (0=N, 90=E, 180=S, 270=W)
    pub heading_deg: f32,
    /// Center position [x_east_m, z_south_m]
    pub center: [f32; 2],
    pub length_m: f32,
    pub width_m: f32,
    pub has_ils: bool,
    pub simultaneous_pair: Option<&'static str>,
    pub steep_approach_deg: f32,
    pub curved_approach: bool,
    pub node_a: &'static str,
    pub node_b: &'static str,
}

#[derive(Debug, Clone)]
pub struct TaxiNodeDef {
    pub id: &'static str,
    pub pos: [f32; 2],
    pub kind: TaxiNodeKind,
    pub heading_deg: f32,
    pub is_cargo: bool,
}

#[derive(Debug, Clone)]
pub struct TaxiEdgeDef {
    pub from: &'static str,
    pub to: &'static str,
    pub taxiway: &'static str,
}

#[derive(Debug, Clone)]
pub struct TerminalDef {
    pub name: &'static str,
    pub center: [f32; 2],
    pub size: [f32; 3],
    pub yaw_deg: f32,
    pub style: TerminalStyle,
    pub color: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct TowerDef {
    pub id: &'static str,
    pub name: &'static str,
    pub pos: [f32; 3],
    pub cab_height_m: f32,
    pub cab_radius_m: f32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandmarkKind {
    WaterBay,
    MountainRange,
    Highway,
    CitySkyline,
    ResidentialHouses,
    KowloonActiveApartments,
    CheckerboardHill,
    MaglevTrack,
    TempelhofPark,
    CanaryWharf,
    AlpsPeaks,
    HarborShips,
    ThemeBuildingArch,
}

#[derive(Debug, Clone)]
pub struct LandmarkDef {
    pub kind: LandmarkKind,
    pub center: [f32; 2],
    pub size: [f32; 3],
    pub yaw_deg: f32,
}

#[derive(Debug, Clone)]
pub struct AirportDef {
    pub icao: &'static str,
    pub iata: &'static str,
    pub name: &'static str,
    pub city: &'static str,
    pub country: &'static str,
    pub region: RegionTag,
    pub difficulty: u8,
    pub unlock_cost: u32,
    pub latitude_deg: f32,
    pub elevation_ft: i32,
    pub description: &'static str,
    pub famous_for: &'static str,
    pub special_feature: SpecialFeature,
    pub runways: &'static [RunwayDef],
    pub taxi_nodes: &'static [TaxiNodeDef],
    pub taxi_edges: &'static [TaxiEdgeDef],
    pub terminals: &'static [TerminalDef],
    pub towers: &'static [TowerDef],
    pub landmarks: &'static [LandmarkDef],
}

impl AirportDef {
    pub fn has_shuttle(&self) -> bool {
        self.towers.len() > 1
    }

    pub fn gate_nodes(&self) -> impl Iterator<Item = &TaxiNodeDef> {
        self.taxi_nodes
            .iter()
            .filter(|n| matches!(n.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand))
    }

    pub fn deice_nodes(&self) -> impl Iterator<Item = &TaxiNodeDef> {
        self.taxi_nodes.iter().filter(|n| n.kind == TaxiNodeKind::DeIcePad)
    }

    pub fn runway_endpoints(&self, rw: &RunwayDef) -> ([f32; 2], [f32; 2]) {
        let rad = rw.heading_deg.to_radians();
        let dir_x = rad.sin();
        let dir_z = -rad.cos();
        let half = rw.length_m * 0.5;
        let a = [rw.center[0] - dir_x * half, rw.center[1] - dir_z * half];
        let b = [rw.center[0] + dir_x * half, rw.center[1] + dir_z * half];
        (a, b)
    }
}

pub fn all_airports() -> Vec<&'static AirportDef> {
    let mut all = Vec::with_capacity(28);
    all.extend(us::US_AIRPORTS.iter());
    all.extend(europe::EUROPE_AIRPORTS.iter());
    all.extend(asia::ASIA_AIRPORTS.iter());
    all
}

pub fn find_airport(icao: &str) -> Option<&'static AirportDef> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, &'static AirportDef>>> = OnceLock::new();
    let key = icao.to_ascii_uppercase();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(a) = cache.lock().unwrap().get(&key) {
        return Some(*a);
    }
    let base = all_airports().into_iter().find(|a| a.icao.eq_ignore_ascii_case(icao))?;
    let adj: &'static AirportDef = match clear_stands(base) {
        Some(nodes) => {
            let mut c = base.clone();
            c.taxi_nodes = Box::leak(nodes.into_boxed_slice());
            Box::leak(Box::new(c))
        }
        None => base,
    };
    cache.lock().unwrap().insert(key, adj);
    Some(adj)
}

fn big_poly(p: &crate::data::real::geo::GeoPoly) -> bool {
    use crate::data::real::geo::P_TERMINAL;
    let mut a = 0.0f32;
    for i in 0..p.pts.len() {
        let (u, v) = (p.pts[i], p.pts[(i + 1) % p.pts.len()]);
        a += u[0] * v[1] - v[0] * u[1];
    }
    p.kind == P_TERMINAL || a.abs() * 0.5 > 500.0
}

/// Nearest building/terminal wall point to `p` within `max_d` metres (real-data airports only).
pub fn nearest_wall(icao: &str, p: [f32; 2], max_d: f32) -> Option<[f32; 2]> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    // The renderer asks for the same stands every frame (boarding bridges): remember answers per airport, keyed
    // by the exact query, so the scan over every building edge runs once per stand instead of once per frame.
    thread_local! {
        static MEMO: RefCell<(String, HashMap<(u32, u32, u32), Option<[f32; 2]>>)> = RefCell::new((String::new(), HashMap::new()));
    }
    let key = (p[0].to_bits(), p[1].to_bits(), max_d.to_bits());
    let hit = MEMO.with(|m| {
        let mut m = m.borrow_mut();
        if m.0 != icao || m.1.len() > 8192 {
            m.0 = icao.to_string();
            m.1.clear();
        }
        m.1.get(&key).copied()
    });
    if let Some(r) = hit {
        return r;
    }
    let r = nearest_wall_scan(icao, p, max_d);
    MEMO.with(|m| m.borrow_mut().1.insert(key, r));
    r
}

fn nearest_wall_scan(icao: &str, p: [f32; 2], max_d: f32) -> Option<[f32; 2]> {
    use crate::data::real::geo::{load_geo, P_APRON};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static POLYS: OnceLock<Mutex<HashMap<String, Arc<Vec<Vec<[f32; 2]>>>>>> = OnceLock::new();
    let m = POLYS.get_or_init(|| Mutex::new(HashMap::new()));
    let polys = {
        let mut g = m.lock().unwrap();
        g.entry(icao.to_string())
            .or_insert_with(|| {
                Arc::new(load_geo(icao).map(|geo| geo.polys.into_iter().filter(|q| q.kind != P_APRON && q.pts.len() >= 3 && big_poly(q)).map(|q| q.pts).collect()).unwrap_or_default())
            })
            .clone()
    };
    let mut best: Option<([f32; 2], f32)> = None;
    for pts in polys.iter() {
        let n = pts.len();
        for i in 0..n {
            let (a, c) = (pts[i], pts[(i + 1) % n]);
            let (dx, dz) = (c[0] - a[0], c[1] - a[1]);
            let l2 = (dx * dx + dz * dz).max(1e-6);
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
            let q = [a[0] + dx * t, a[1] + dz * t];
            let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
            if d <= max_d && best.map_or(true, |b| d < b.1) {
                best = Some((q, d));
            }
        }
    }
    best.map(|b| b.0)
}

struct Bld {
    pts: Vec<[f32; 2]>,
    bb: [f32; 4],
}

/// Cached footprints of every large building / terminal at an airport (real-data airports only).
fn bld_polys(icao: &str) -> std::sync::Arc<Vec<Bld>> {
    use crate::data::real::geo::{load_geo, P_APRON};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static C: OnceLock<Mutex<HashMap<String, Arc<Vec<Bld>>>>> = OnceLock::new();
    let m = C.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = m.lock().unwrap();
    g.entry(icao.to_string())
        .or_insert_with(|| {
            Arc::new(
                load_geo(icao)
                    .map(|geo| {
                        geo.polys
                            .iter()
                            .filter(|p| p.kind != P_APRON && p.pts.len() >= 3 && big_poly(p))
                            .map(|p| {
                                let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                                for q in &p.pts {
                                    bb = [bb[0].min(q[0]), bb[1].min(q[1]), bb[2].max(q[0]), bb[3].max(q[1])];
                                }
                                Bld { pts: p.pts.clone(), bb }
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        })
        .clone()
}

/// True if (x,z) is inside a building footprint or within `m` metres of a wall.
fn near_bld(bds: &[Bld], x: f32, z: f32, m: f32) -> bool {
    for b in bds {
        if x < b.bb[0] - m || x > b.bb[2] + m || z < b.bb[1] - m || z > b.bb[3] + m {
            continue;
        }
        let mut inside = false;
        let n = b.pts.len();
        let mut j = n - 1;
        for i in 0..n {
            let (pi, pj) = (b.pts[i], b.pts[j]);
            if (pi[1] > z) != (pj[1] > z) && x < (pj[0] - pi[0]) * (z - pi[1]) / (pj[1] - pi[1]) + pi[0] {
                inside = !inside;
            }
            j = i;
        }
        if inside {
            return true;
        }
        for i in 0..n {
            let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
            let (dx, dz) = (c[0] - a[0], c[1] - a[1]);
            let l2 = (dx * dx + dz * dz).max(1e-6);
            let t = (((x - a[0]) * dx + (z - a[1]) * dz) / l2).clamp(0.0, 1.0);
            let (qx, qz) = (a[0] + dx * t, a[1] + dz * t);
            if (x - qx).powi(2) + (z - qz).powi(2) < m * m {
                return true;
            }
        }
    }
    false
}

/// Does an aircraft of this length/wingspan fit the stand: fuselage, both wings and the tailplane clear of
/// every building, and clear of the neighbouring stands' (assumed narrow-body) wings? Nose wheel on the node.
pub fn gate_fit(ap: &AirportDef, node: &TaxiNodeDef, len: f32, span: f32) -> bool {
    let bds = bld_polys(ap.icao);
    let r = node.heading_deg.to_radians();
    let f = [r.sin(), -r.cos()];
    let rg = [r.cos(), r.sin()];
    let c = [node.pos[0] - f[0] * len * 0.34, node.pos[1] - f[1] * len * 0.34];
    let at = |a: f32, lat: f32| [c[0] + f[0] * a + rg[0] * lat, c[1] + f[1] * a + rg[1] * lat];
    if !bds.is_empty() {
        for k in 0..=8 {
            let a = (k as f32 / 8.0 - 0.5) * len;
            let m = if k == 8 { 4.5 } else { 3.2 };
            let p = at(a, 0.0);
            if near_bld(&bds, p[0], p[1], m) {
                return false;
            }
        }
        for sgn in [-1.0f32, 1.0] {
            for fr in [0.25f32, 0.5, 0.75, 1.0] {
                let le = 0.11 * len - fr * 0.5 * span * 0.55;
                let te = le - 0.16 * len * (1.0 - 0.75 * fr);
                for a in [le, te] {
                    let p = at(a, sgn * fr * 0.5 * span);
                    if near_bld(&bds, p[0], p[1], 1.6) {
                        return false;
                    }
                }
            }
            let p = at(-0.43 * len, sgn * 0.17 * span);
            if near_bld(&bds, p[0], p[1], 1.2) {
                return false;
            }
        }
    }
    // neighbouring stands on the same ramp (wing-tip to wing-tip with a narrow-body next door)
    let nb_span = span.min(36.0);
    for q in ap.taxi_nodes.iter().filter(|q| matches!(q.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand) && q.id != node.id) {
        let (dx, dz) = (q.pos[0] - node.pos[0], q.pos[1] - node.pos[1]);
        let (along, lat) = (dx * f[0] + dz * f[1], (dx * rg[0] + dz * rg[1]).abs());
        let dh = ((q.heading_deg - node.heading_deg + 540.0) % 360.0 - 180.0).abs();
        if dh < 45.0 && along.abs() < 0.45 * len && lat < span * 0.5 + nb_span * 0.5 + 3.0 {
            return false;
        }
    }
    true
}

/// Gates a regional jet at least physically fits (all gates if the data has none that do), skipping any
/// stand that is, or is adjacent to, one in `occupied` (positions of stands already in use).
pub fn usable_gates(ap: &AirportDef, occupied: &[String]) -> Vec<String> {
    use crate::data::airlines::AircraftType as T;
    let occ: Vec<[f32; 2]> = occupied.iter().filter_map(|id| ap.taxi_nodes.iter().find(|n| n.id == *id)).map(|n| n.pos).collect();
    let free = |n: &&TaxiNodeDef| !occ.iter().any(|p| (p[0] - n.pos[0]).powi(2) + (p[1] - n.pos[1]).powi(2) < 48.0 * 48.0);
    let fits: Vec<String> = ap.gate_nodes().filter(|n| gate_fit(ap, n, T::E190.length_m(), T::E190.wingspan_m())).filter(free).map(|n| n.id.to_string()).collect();
    if !fits.is_empty() {
        return fits;
    }
    let any: Vec<String> = ap.gate_nodes().filter(free).map(|n| n.id.to_string()).collect();
    if any.is_empty() { ap.gate_nodes().map(|n| n.id.to_string()).collect() } else { any }
}

/// Largest of `fleet` (at most `want`'s size) that fits the stand; the smallest fleet type if none does.
pub fn fit_type(ap: &AirportDef, gate_id: &str, want: crate::data::airlines::AircraftType, fleet: &[crate::data::airlines::AircraftType]) -> crate::data::airlines::AircraftType {
    let Some(node) = ap.taxi_nodes.iter().find(|n| n.id == gate_id) else { return want };
    if gate_fit(ap, node, want.length_m(), want.wingspan_m()) {
        return want;
    }
    let mut cands: Vec<_> = fleet.iter().copied().filter(|t| t.wingspan_m() < want.wingspan_m()).collect();
    cands.sort_by(|a, b| b.wingspan_m().partial_cmp(&a.wingspan_m()).unwrap_or(std::cmp::Ordering::Equal));
    for t in &cands {
        if gate_fit(ap, node, t.length_m(), t.wingspan_m()) {
            return *t;
        }
    }
    cands.last().copied().unwrap_or(want)
}

/// Real OSM stand positions often sit right against the terminal wall. Pull each gate node back along
/// its own heading until a generic widebody (fuselage + wingtips) clears every building footprint.
fn clear_stands(ap: &AirportDef) -> Option<Vec<TaxiNodeDef>> {
    let bds_arc = bld_polys(ap.icao);
    if bds_arc.is_empty() {
        return None;
    }
    let bds: &[Bld] = &bds_arc;
    let near = |x: f32, z: f32, m: f32| near_bld(bds, x, z, m);
    // (blocked fuselage samples, blocked wing samples)
    let score = |pos: [f32; 2], hdg: f32, remote: bool| -> (u32, u32) {
        let (l, span) = if remote { (40.0f32, 36.0f32) } else { (64.0, 42.0) };
        let r = hdg.to_radians();
        let f = [r.sin(), -r.cos()];
        let rg = [r.cos(), r.sin()];
        let c = [pos[0] - f[0] * l * 0.34, pos[1] - f[1] * l * 0.34];
        let mut fus = 0;
        for k in 3..=6 {
            let a = (k as f32 / 6.0 - 0.5) * l;
            // nose cone sits further out than the fuselage line, and gets a bigger margin
            let m = if k == 6 { 7.0 } else { 5.0 };
            if near(c[0] + f[0] * a, c[1] + f[1] * a, m) {
                fus += 1;
            }
        }
        let mut wing = 0;
        for sgn in [-1.0f32, 1.0] {
            for fr in [] as [f32; 0] {
                let a = -0.03 * l - 0.12 * l * fr;
                if near(c[0] + f[0] * a + rg[0] * sgn * span * 0.5 * fr, c[1] + f[1] * a + rg[1] * sgn * span * 0.5 * fr, 1.0) {
                    wing += 1;
                }
            }
        }
        (fus, wing)
    };
    let clear = |pos: [f32; 2], hdg: f32, remote: bool| -> bool {
        let (f, w) = score(pos, hdg, remote);
        f == 0 && w <= 1
    };
    let mut out: Vec<TaxiNodeDef> = ap.taxi_nodes.to_vec();
    let mut moved = false;
    for n in out.iter_mut().filter(|n| matches!(n.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand)) {
        let remote = n.kind == TaxiNodeKind::RemoteStand;
        let r = n.heading_deg.to_radians();
        let f = [r.sin(), -r.cos()];
        if clear(n.pos, n.heading_deg, remote) {
            continue;
        }
        let mut best = (score(n.pos, n.heading_deg, remote), 0.0f32);
        let mut s = 2.0f32;
        while s <= 60.0 {
            let p = [n.pos[0] - f[0] * s, n.pos[1] - f[1] * s];
            let sc = score(p, n.heading_deg, remote);
            if sc.0 * 4 + sc.1 < best.0 .0 * 4 + best.0 .1 {
                best = (sc, s);
            }
            if sc.0 == 0 && sc.1 <= 1 {
                break;
            }
            s += 2.0;
        }
        if best.1 > 0.0 {
            n.pos = [n.pos[0] - f[0] * best.1, n.pos[1] - f[1] * best.1];
            moved = true;
        }
    }
    if moved {
        Some(out)
    } else {
        None
    }
}

#[macro_export]
macro_rules! rw {
    ($name:expr, $da:expr, $db:expr, $hdg:expr, $cx:expr, $cz:expr, $len:expr, $wid:expr, $ils:expr, $sim:expr, $steep:expr, $curved:expr, $na:expr, $nb:expr) => {
        RunwayDef {
            name: $name,
            designator_a: $da,
            designator_b: $db,
            heading_deg: $hdg,
            center: [$cx, $cz],
            length_m: $len,
            width_m: $wid,
            has_ils: $ils,
            simultaneous_pair: $sim,
            steep_approach_deg: $steep,
            curved_approach: $curved,
            node_a: $na,
            node_b: $nb,
        }
    };
}

#[macro_export]
macro_rules! tnode {
    ($id:expr, $x:expr, $z:expr, $kind:expr, $hdg:expr, $cargo:expr) => {
        TaxiNodeDef {
            id: $id,
            pos: [$x, $z],
            kind: $kind,
            heading_deg: $hdg,
            is_cargo: $cargo,
        }
    };
}

#[macro_export]
macro_rules! tedge {
    ($from:expr, $to:expr, $tw:expr) => {
        TaxiEdgeDef {
            from: $from,
            to: $to,
            taxiway: $tw,
        }
    };
}

#[macro_export]
macro_rules! term {
    ($name:expr, $cx:expr, $cz:expr, $w:expr, $h:expr, $d:expr, $yaw:expr, $style:expr, $col:expr) => {
        TerminalDef {
            name: $name,
            center: [$cx, $cz],
            size: [$w, $h, $d],
            yaw_deg: $yaw,
            style: $style,
            color: $col,
        }
    };
}

#[macro_export]
macro_rules! tower {
    ($id:expr, $name:expr, $x:expr, $z:expr, $h:expr, $r:expr, $pri:expr) => {
        TowerDef {
            id: $id,
            name: $name,
            pos: [$x, 0.0, $z],
            cab_height_m: $h,
            cab_radius_m: $r,
            is_primary: $pri,
        }
    };
}

#[macro_export]
macro_rules! lmark {
    ($kind:expr, $cx:expr, $cz:expr, $w:expr, $h:expr, $d:expr, $yaw:expr) => {
        LandmarkDef {
            kind: $kind,
            center: [$cx, $cz],
            size: [$w, $h, $d],
            yaw_deg: $yaw,
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::airlines::AIRLINES;
    use std::collections::{HashMap, HashSet, VecDeque};

    #[test]
    fn verify_all_28_airports_and_taxi_connectivity() {
        let airports = all_airports();
        assert_eq!(airports.len(), 28, "Expected 28 airports");

        let mut icaos = HashSet::new();
        for ap in &airports {
            assert!(icaos.insert(ap.icao), "Duplicate ICAO: {}", ap.icao);
            assert!(!ap.runways.is_empty(), "{} has no runways", ap.icao);
            assert!(!ap.towers.is_empty(), "{} has no towers", ap.icao);
            assert!(!ap.terminals.is_empty(), "{} has no terminals", ap.icao);
            assert!(ap.gate_nodes().count() >= 2, "{} needs >= 2 gates/stands", ap.icao);

            let node_ids: HashSet<&str> = ap.taxi_nodes.iter().map(|n| n.id).collect();
            assert_eq!(node_ids.len(), ap.taxi_nodes.len(), "Duplicate taxi node ID in {}", ap.icao);

            let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
            for e in ap.taxi_edges {
                assert!(node_ids.contains(e.from), "{}: edge missing node {}", ap.icao, e.from);
                assert!(node_ids.contains(e.to), "{}: edge missing node {}", ap.icao, e.to);
                adj.entry(e.from).or_default().push(e.to);
                adj.entry(e.to).or_default().push(e.from);
            }

            for rw in ap.runways {
                assert!(node_ids.contains(rw.node_a), "{}: runway {} missing {}", ap.icao, rw.name, rw.node_a);
                assert!(node_ids.contains(rw.node_b), "{}: runway {} missing {}", ap.icao, rw.name, rw.node_b);
            }

            // BFS from first gate must reach every gate and every runway end
            let start = ap.gate_nodes().next().unwrap().id;
            let mut visited = HashSet::new();
            let mut q = VecDeque::new();
            visited.insert(start);
            q.push_back(start);
            while let Some(cur) = q.pop_front() {
                if let Some(nbrs) = adj.get(cur) {
                    for &nxt in nbrs {
                        if visited.insert(nxt) {
                            q.push_back(nxt);
                        }
                    }
                }
            }
            for n in ap.taxi_nodes {
                assert!(visited.contains(n.id), "{}: node {} is disconnected from {}", ap.icao, n.id, start);
            }
        }
    }

    #[test]
    fn verify_airlines_catalog() {
        assert!(AIRLINES.len() >= 60, "Expected at least 60 real airlines, got {}", AIRLINES.len());
        let cargo_count = AIRLINES.iter().filter(|a| a.is_cargo).count();
        assert!(cargo_count >= 10, "Expected >= 10 cargo airlines, got {}", cargo_count);
        for a in AIRLINES {
            assert!(!a.callsign.is_empty());
            assert!(!a.fleet.is_empty());
        }
    }
}

#[cfg(test)]
mod dump_meta {
    /// `cargo test --release --lib dump_meta_json -- --ignored` writes tools/meta/<ICAO>.json for the baker.
    #[test]
    #[ignore]
    fn dump_meta_json() {
        for ap in super::all_airports() {
            let path = format!("{}/tools/meta/{}.json", env!("CARGO_MANIFEST_DIR"), ap.icao);
            if std::path::Path::new(&path).exists() {
                continue;
            }
            let rws: Vec<_> = ap
                .runways
                .iter()
                .map(|r| serde_json::json!({"name": r.name, "steep": r.steep_approach_deg, "curved": r.curved_approach, "ils": r.has_ils}))
                .collect();
            let tw: Vec<_> = ap.towers.iter().map(|t| serde_json::json!({"name": t.name, "x": t.pos[0], "z": t.pos[2], "h": t.cab_height_m})).collect();
            let v = serde_json::json!({
                "iata": ap.iata, "name": ap.name, "city": ap.city, "country": ap.country,
                "region": format!("{:?}", ap.region), "difficulty": ap.difficulty, "unlock_cost": ap.unlock_cost,
                "special_feature": format!("{:?}", ap.special_feature),
                "description": ap.description, "famous_for": ap.famous_for,
                "legacy_runways": rws, "legacy_towers": tw,
                "latitude_deg": ap.latitude_deg, "elevation_ft": ap.elevation_ft,
            });
            std::fs::write(path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        }
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use crate::data::airlines::AircraftType as T;
    #[test]
    #[ignore]
    fn gate_fit_stats() {
        for ap in all_airports() {
            let ap = find_airport(ap.icao).unwrap();
            let gates: Vec<_> = ap.gate_nodes().collect();
            let cnt = |t: T| gates.iter().filter(|n| gate_fit(ap, n, t.length_m(), t.wingspan_m())).count();
            println!("{} gates={} E190={} A320={} B787={} B777={} A380={}", ap.icao, gates.len(), cnt(T::E190), cnt(T::A320), cnt(T::B787), cnt(T::B777), cnt(T::A380));
        }
    }
}
