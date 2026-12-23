use crate::data::airlines::{airlines_for_region, AircraftType, AirlineDef};
use crate::data::airports::{AirportDef, RunwayDef, TaxiNodeDef, TaxiNodeKind};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{BinaryHeap, HashMap};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlightPhase {
    InboundApproach,
    FinalApproach,
    LandingRollout,
    TaxiToGate,
    AtGateTurnaround,
    Pushback,
    TaxiToDeIce,
    DeIcing,
    TaxiToRunway,
    HoldShort,
    LineUpAndWait,
    TakeoffRoll,
    Climbout,
    GoAround,
    Departed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmergencyKind {
    None,
    EngineFire,
    GearMalfunction,
    MedicalEmergency,
    RadioBlackout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Aircraft {
    pub id: u32,
    pub callsign: String,
    pub radio_callsign: String,
    pub airline_icao: String,
    pub airline_name: String,
    pub aircraft_type: AircraftType,
    pub is_cargo: bool,
    pub primary_rgb: [f32; 3],
    pub secondary_rgb: [f32; 3],
    pub tail_rgb: [f32; 3],

    pub phase: FlightPhase,
    pub pos: [f32; 3],      // [x_east, y_up, z_south]
    pub heading_deg: f32,    // 0=N (-z), 90=E (+x)
    pub pitch_deg: f32,
    pub bank_deg: f32,
    pub speed_kts: f32,
    pub target_altitude_m: f32,

    pub assigned_runway: usize,
    pub runway_dir_b: bool, // false = land/takeoff toward A->B (heading_deg), true = B->A
    pub assigned_gate_id: String,
    pub current_taxiway: String,
    pub taxi_route: Vec<String>,
    pub taxi_step: usize,

    pub cleared_to_land: bool,
    pub cleared_for_takeoff: bool,
    pub cleared_line_up: bool,
    pub hold_short: bool,
    pub deiced: bool,
    pub needs_deice: bool,

    pub turnaround_timer_s: f32,
    #[serde(default)]
    pub taxi_cleared: bool,
    #[serde(default)]
    pub pushback_cleared: bool,
    #[serde(default)]
    pub wait_s: f32,
    #[serde(default)]
    pub nag_s: f32,
    #[serde(default)]
    pub go_arounds: u32,
    #[serde(default)]
    pub route_final: bool,
    #[serde(default)]
    pub player_route: bool,
    #[serde(default)]
    pub cross_cleared: bool,
    #[serde(default)]
    pub hold_short_node: Option<String>,
    #[serde(default)]
    pub hold_msg: String,
    /// Seconds this aircraft has been held by ground separation (another aircraft ahead); drives the right-of-way
    /// timeout in `step_aircraft` so two aircraft can never wait on each other for ever.
    #[serde(default)]
    pub sep_wait_s: f32,
    /// Minimum-fuel arrival: seconds of fuel reserve left before it must divert (None = normal fuel).
    #[serde(default)]
    pub fuel_s: Option<f32>,
    /// ATC speed control on approach: slowing to final approach speed for spacing.
    #[serde(default)]
    pub speed_restrict: bool,
    /// Seconds left of a 360 (right-hand orbit) for spacing; 0 = none.
    #[serde(default)]
    pub orbit_s: f32,
    /// The controller acted on a spacing conflict (speed / 360): if it now lands without a go-around, sequencing bonus.
    #[serde(default)]
    pub spacing_fix: bool,
    /// Current spacing conflict with the arrival ahead: (gap s, needed s, leader callsign); refreshed every tick.
    #[serde(skip)]
    pub spacing: Option<(f32, f32, String)>,
    #[serde(default)]
    pub spacing_warned: bool,
    /// Departure slot (CTOT): seconds until the calculated takeoff time (None = no slot).
    #[serde(default)]
    pub ctot_s: Option<f32>,
    #[serde(default)]
    pub slot_misses: u32,
    pub turnaround_total_s: f32,
    pub emergency: EmergencyKind,
    pub squawk: u16,
    pub beacon_flash: f32,
    pub landing_lights: bool,
    pub gear_down: bool,
    pub smoke_timer: f32,
    /// Seconds the current emergency has been running unresolved (engine fire that is not landed in time crashes).
    #[serde(default)]
    pub emergency_s: f32,
    /// Seconds the emergency has lasted on the ground (fire / medical waiting for the emergency services).
    #[serde(default)]
    pub ground_emg_s: f32,
    /// Seconds a fire tender (engine fire) / ambulance (medical) has been working at the aircraft.
    #[serde(default)]
    pub arff_s: f32,
}

#[derive(Clone, PartialEq)]
struct AStarNode {
    cost: f32,
    est_total: f32,
    id: String,
}

impl Eq for AStarNode {}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .est_total
            .partial_cmp(&self.est_total)
            .unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn find_taxi_path(ap: &AirportDef, start_id: &str, goal_id: &str) -> Vec<String> {
    if start_id == goal_id {
        return vec![start_id.to_string()];
    }
    let nodes: HashMap<&str, &TaxiNodeDef> = ap.taxi_nodes.iter().map(|n| (n.id, n)).collect();
    let (Some(start_node), Some(goal_node)) = (nodes.get(start_id), nodes.get(goal_id)) else {
        return Vec::new();
    };

    let mut adj: HashMap<&str, Vec<(&str, f32)>> = HashMap::new();
    for e in ap.taxi_edges {
        if let (Some(a), Some(b)) = (nodes.get(e.from), nodes.get(e.to)) {
            let d = dist2d(a.pos, b.pos);
            adj.entry(e.from).or_default().push((e.to, d));
            adj.entry(e.to).or_default().push((e.from, d));
        }
    }

    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<String, f32> = HashMap::new();
    let mut came_from: HashMap<String, String> = HashMap::new();

    g_score.insert(start_id.to_string(), 0.0);
    open.push(AStarNode {
        cost: 0.0,
        est_total: dist2d(start_node.pos, goal_node.pos),
        id: start_id.to_string(),
    });

    while let Some(cur) = open.pop() {
        if cur.id == goal_id {
            let mut path = vec![goal_id.to_string()];
            let mut c = goal_id.to_string();
            while let Some(prev) = came_from.get(&c) {
                path.push(prev.clone());
                c = prev.clone();
            }
            path.reverse();
            return path;
        }
        if let Some(&best) = g_score.get(&cur.id) {
            if cur.cost > best + 0.01 {
                continue;
            }
        }
        if let Some(nbrs) = adj.get(cur.id.as_str()) {
            for &(nxt, edge_len) in nbrs {
                let tent_g = cur.cost + edge_len;
                let prev_best = g_score.get(nxt).copied().unwrap_or(f32::INFINITY);
                if tent_g < prev_best {
                    g_score.insert(nxt.to_string(), tent_g);
                    came_from.insert(nxt.to_string(), cur.id.clone());
                    let h = nodes
                        .get(nxt)
                        .map(|n| dist2d(n.pos, goal_node.pos))
                        .unwrap_or(0.0);
                    open.push(AStarNode {
                        cost: tent_g,
                        est_total: tent_g + h,
                        id: nxt.to_string(),
                    });
                }
            }
        }
    }
    Vec::new()
}

pub fn taxiway_label_between(ap: &AirportDef, a: &str, b: &str) -> &'static str {
    for e in ap.taxi_edges {
        if (e.from == a && e.to == b) || (e.from == b && e.to == a) {
            return e.taxiway;
        }
    }
    "APRON"
}

pub fn dist2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dz = b[1] - a[1];
    (dx * dx + dz * dz).sqrt()
}

pub fn heading_to(from: [f32; 2], to: [f32; 2]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[1] - from[1];
    let deg = dx.atan2(-dz).to_degrees();
    (deg + 360.0) % 360.0
}

pub fn lerp_angle_deg(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a + 540.0) % 360.0 - 180.0;
    diff *= t.clamp(0.0, 1.0);
    (a + diff + 360.0) % 360.0
}

pub fn spawn_aircraft<R: Rng>(
    rng: &mut R,
    id: u32,
    ap: &AirportDef,
    inbound: bool,
    runway_idx: usize,
    gate_id: String,
) -> Aircraft {
    let pool = airlines_for_region(ap.region);
    let airline: &AirlineDef = if ap.icao == "EDDI" && rng.gen_bool(0.5) {
        crate::data::airlines::find_airline("NGA").unwrap_or(pool[0])
    } else {
        pool[rng.gen_range(0..pool.len())]
    };

    let ac_type = airline.fleet[rng.gen_range(0..airline.fleet.len())];
    // park only what physically fits the stand (buildings + neighbouring wings)
    let ac_type = if ap.icao.is_empty() { ac_type } else { crate::data::airports::fit_type(ap, &gate_id, ac_type, airline.fleet) };
    let flight_num: u16 = rng.gen_range(101..2999);
    let callsign = format!("{}{}", airline.icao, flight_num);
    let heavy_suffix = if ac_type.is_super() {
        " Super"
    } else if ac_type.is_heavy() {
        " Heavy"
    } else {
        ""
    };
    let radio_callsign = format!("{} {}{}", airline.callsign, flight_num, heavy_suffix);

    let rw: &RunwayDef = &ap.runways[runway_idx % ap.runways.len()];
    let (a_pt, _b_pt) = ap.runway_endpoints(rw);
    let squawk: u16 = (rng.gen_range(1..=6) * 1000)
        + (rng.gen_range(0..=7) * 100)
        + (rng.gen_range(0..=7) * 10)
        + rng.gen_range(0..=7);

    if inbound {
        let hdg = rw.heading_deg;
        let rad = hdg.to_radians();
        // Start 3.2–4.6 km back on final so traffic is clearly visible approaching in the 3D sky
        let dist_m = 3200.0 + rng.gen_range(0.0..1400.0);
        let approach_hdg = if rw.curved_approach {
            // Kai Tak IGS 13: approach from northwest/west (heading ~89 deg) before 47 deg right turn!
            (hdg - 47.0 + 360.0) % 360.0
        } else {
            hdg
        };
        let app_rad = approach_hdg.to_radians();
        let px = a_pt[0] - app_rad.sin() * dist_m;
        let pz = a_pt[1] + app_rad.cos() * dist_m;
        let glide_rad = rw.steep_approach_deg.to_radians();
        let py = (dist_m * glide_rad.tan()).max(160.0);
        let _ = rad;

        Aircraft {
            id,
            callsign,
            radio_callsign,
            airline_icao: airline.icao.to_string(),
            airline_name: airline.name.to_string(),
            aircraft_type: ac_type,
            is_cargo: airline.is_cargo,
            primary_rgb: airline.primary_rgb,
            secondary_rgb: airline.secondary_rgb,
            tail_rgb: airline.tail_rgb,
            phase: FlightPhase::InboundApproach,
            pos: [px, py, pz],
            heading_deg: approach_hdg,
            pitch_deg: -rw.steep_approach_deg,
            bank_deg: 0.0,
            speed_kts: ac_type.approach_speed_kts() + 35.0,
            target_altitude_m: py,
            assigned_runway: runway_idx % ap.runways.len(),
            runway_dir_b: false,
            assigned_gate_id: gate_id,
            current_taxiway: "APP".to_string(),
            taxi_route: Vec::new(),
            taxi_step: 0,
            cleared_to_land: false,
            cleared_for_takeoff: false,
            cleared_line_up: false,
            hold_short: false,
            deiced: false,
            needs_deice: false,
            turnaround_timer_s: 0.0,
            taxi_cleared: false,
            pushback_cleared: false,
            wait_s: 0.0,
            nag_s: 0.0,
            go_arounds: 0,
            route_final: true,
            player_route: false,
            cross_cleared: false,
            hold_short_node: None,
            hold_msg: String::new(),
            sep_wait_s: 0.0,
            fuel_s: None,
            speed_restrict: false,
            orbit_s: 0.0,
            spacing_fix: false,
            spacing: None,
            spacing_warned: false,
            ctot_s: None,
            slot_misses: 0,
            turnaround_total_s: 28.0,
            emergency: EmergencyKind::None,
            squawk,
            beacon_flash: 0.0,
            landing_lights: true,
            gear_down: true,
            smoke_timer: 0.0,
            emergency_s: 0.0,
            ground_emg_s: 0.0,
            arff_s: 0.0,
        }
    } else {
        let gate_node = ap
            .taxi_nodes
            .iter()
            .find(|n| n.id == gate_id)
            .unwrap_or(&ap.taxi_nodes[0]);
        Aircraft {
            id,
            callsign,
            radio_callsign,
            airline_icao: airline.icao.to_string(),
            airline_name: airline.name.to_string(),
            aircraft_type: ac_type,
            is_cargo: airline.is_cargo,
            primary_rgb: airline.primary_rgb,
            secondary_rgb: airline.secondary_rgb,
            tail_rgb: airline.tail_rgb,
            phase: FlightPhase::AtGateTurnaround,
            pos: {
                let fw = crate::sim::ground::unit_fwd(gate_node.heading_deg);
                let back = ac_type.length_m() * 0.34;
                [gate_node.pos[0] - fw[0] * back, 0.0, gate_node.pos[1] - fw[1] * back]
            },
            heading_deg: gate_node.heading_deg,
            pitch_deg: 0.0,
            bank_deg: 0.0,
            speed_kts: 0.0,
            target_altitude_m: 0.0,
            assigned_runway: runway_idx % ap.runways.len(),
            runway_dir_b: false,
            assigned_gate_id: gate_id,
            current_taxiway: "GATE".to_string(),
            taxi_route: Vec::new(),
            taxi_step: 0,
            cleared_to_land: false,
            cleared_for_takeoff: false,
            cleared_line_up: false,
            hold_short: false,
            deiced: false,
            needs_deice: false,
            turnaround_timer_s: rng.gen_range(8.0..18.0),
            taxi_cleared: false,
            pushback_cleared: false,
            wait_s: 0.0,
            nag_s: 0.0,
            go_arounds: 0,
            route_final: true,
            player_route: false,
            cross_cleared: false,
            hold_short_node: None,
            hold_msg: String::new(),
            sep_wait_s: 0.0,
            fuel_s: None,
            speed_restrict: false,
            orbit_s: 0.0,
            spacing_fix: false,
            spacing: None,
            spacing_warned: false,
            ctot_s: None,
            slot_misses: 0,
            turnaround_total_s: 24.0,
            emergency: EmergencyKind::None,
            squawk,
            beacon_flash: 0.0,
            landing_lights: false,
            gear_down: true,
            smoke_timer: 0.0,
            emergency_s: 0.0,
            ground_emg_s: 0.0,
            arff_s: 0.0,
        }
    }
}

pub fn nearest_node_id(ap: &AirportDef, pos: [f32; 2], kind_filter: Option<TaxiNodeKind>) -> String {
    let mut best_id = ap.taxi_nodes[0].id;
    let mut best_d = f32::INFINITY;
    for n in ap.taxi_nodes {
        if let Some(k) = kind_filter {
            if n.kind != k {
                continue;
            }
        }
        let d = dist2d(pos, n.pos);
        if d < best_d {
            best_d = d;
            best_id = n.id;
        }
    }
    best_id.to_string()
}
