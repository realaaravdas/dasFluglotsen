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
    all_airports().into_iter().find(|a| a.icao.eq_ignore_ascii_case(icao))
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
