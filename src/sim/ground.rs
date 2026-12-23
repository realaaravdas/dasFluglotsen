use crate::data::airports::{AirportDef, TaxiNodeKind};
use crate::sim::aircraft::{dist2d, heading_to, lerp_angle_deg, Aircraft, FlightPhase};
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroundVehicleKind {
    PushbackTug,
    StairTruck,
    PaxBus,
    BaggageTractor,
    FuelTruck,
    CargoLoader,
    ToiletTruck,
    DeIceTruck,
    FireTruck,
    Ambulance,
    AirportShuttle,
    CrewBuggy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VehJob {
    #[default]
    Idle,
    Going,
    Working,
    Coupling,
    Pushing,
    Releasing,
    Returning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BaggageState {
    Patrolling,
    StoppedForDroppedBag,
    WorkerRetrieving,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroundVehicle {
    pub id: u32,
    pub kind: GroundVehicleKind,
    pub pos: [f32; 3],
    pub heading_deg: f32,
    pub speed_mps: f32,
    pub target_pos: [f32; 2],
    pub home_pos: [f32; 2],
    pub assigned_aircraft_id: Option<u32>,
    pub lift_height_m: f32,
    pub beacon_on: bool,
    pub active_spray: bool,
    pub baggage_state: BaggageState,
    pub dropped_bag_pos: Option<[f32; 3]>,
    pub state_timer_s: f32,
    pub patrol_idx: usize,
    pub job: VehJob,
    pub route: Vec<[f32; 2]>,
    pub work_pos: [f32; 2],
    pub work_hdg: f32,
    pub bags: u32,
    /// Trailing baggage carts: [x, z, heading]
    pub carts: [[f32; 3]; 3],
    /// Seconds spent docked at the work spot (drives the fuelling / connect choreography).
    #[serde(default)]
    pub dwell_s: f32,
    /// Baggage tractor: carts are being unloaded (arrival bags) rather than loaded (departure bags).
    #[serde(default)]
    pub unloading: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Jetbridge {
    pub gate_id: String,
    pub base_pos: [f32; 2],
    pub heading_deg: f32,
    pub extension: f32, // 0.0 (retracted) .. 1.0 (docked)
    pub target_extension: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonRole {
    Passenger,
    BaggageHandler,
    RampMarshal,
    ParkJogger,
    KiteFlyer,
    PushbackCrew,
    Fueler,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroundPerson {
    pub id: u32,
    pub role: PersonRole,
    pub pos: [f32; 3],
    pub target: [f32; 2],
    pub heading_deg: f32,
    pub walk_phase: f32,
    pub shirt_rgb: [f32; 3],
    pub active: bool,
    pub owner: u32,
    pub carrying: bool,
    pub slot: u8,
    /// Current walking speed (m/s) and a pause at the end of a leg (people stop, look around, then move on).
    #[serde(default)]
    pub speed: f32,
    #[serde(default)]
    pub pause_s: f32,
}

#[derive(Debug, Clone, Default)]
pub struct GroundOps {
    pub vehicles: Vec<GroundVehicle>,
    pub jetbridges: Vec<Jetbridge>,
    pub people: Vec<GroundPerson>,
    pub pending_bag_captions: Vec<String>,
    pub bags_rescued_delta: u32,
    pub pushback_done: std::collections::HashSet<u32>,
}

impl GroundOps {
    pub fn init_for_airport<R: Rng>(&mut self, ap: &AirportDef, rng: &mut R) {
        self.vehicles.clear();
        self.jetbridges.clear();
        self.people.clear();
        self.pending_bag_captions.clear();
        self.bags_rescued_delta = 0;
        self.pushback_done.clear();

        let mut vid = 1u32;
        let gates: Vec<_> = ap.gate_nodes().collect();

        for g in &gates {
            if g.kind == TaxiNodeKind::Gate {
                self.jetbridges.push(Jetbridge {
                    gate_id: g.id.to_string(),
                    base_pos: [
                        g.pos[0] + (g.heading_deg.to_radians().cos() * 24.0),
                        g.pos[1] + (g.heading_deg.to_radians().sin() * 24.0),
                    ],
                    heading_deg: (g.heading_deg + 270.0) % 360.0,
                    extension: 0.0,
                    target_extension: 0.0,
                });
            }
        }

        let n_gates = gates.len().max(1);
        let scale = |div: usize, lo: usize, hi: usize| (n_gates / div).clamp(lo, hi);
        let mut fleet: Vec<GroundVehicleKind> = Vec::new();
        for _ in 0..scale(8, 2, 8) { fleet.push(GroundVehicleKind::PushbackTug); }
        for _ in 0..scale(6, 2, 10) { fleet.push(GroundVehicleKind::BaggageTractor); fleet.push(GroundVehicleKind::CargoLoader); }
        for _ in 0..scale(10, 1, 5) { fleet.push(GroundVehicleKind::FuelTruck); }
        fleet.extend([GroundVehicleKind::ToiletTruck, GroundVehicleKind::ToiletTruck, GroundVehicleKind::StairTruck, GroundVehicleKind::PaxBus, GroundVehicleKind::PaxBus]);
        for _ in 0..scale(10, 2, 6) { fleet.push(GroundVehicleKind::CrewBuggy); }
        fleet.extend([GroundVehicleKind::DeIceTruck, GroundVehicleKind::FireTruck, GroundVehicleKind::Ambulance]);

        let mut pid = 1u32;
        let mut hand_slots: Vec<(u32, usize)> = Vec::new();
        for (i, kind) in fleet.iter().enumerate() {
            // depots are spread over the apron: each vehicle parks behind a different stand
            let g = gates.get((i * 7 + i / 3) * n_gates / (fleet.len() * 7 / 2 + 1) % n_gates).copied();
            let (gp, gh) = g.map(|g| (g.pos, g.heading_deg)).unwrap_or(([0.0, 0.0], 0.0));
            let hr = gh.to_radians();
            let slot = (i % 5) as f32 - 2.0;
            let hp = [
                gp[0] - hr.sin() * 62.0 + hr.cos() * slot * 5.5,
                gp[1] + hr.cos() * 62.0 + hr.sin() * slot * 5.5,
            ];
            self.vehicles.push(GroundVehicle {
                id: vid,
                kind: *kind,
                pos: [hp[0], 0.0, hp[1]],
                heading_deg: (gh + 180.0 + rng.gen_range(-6.0..6.0)) % 360.0,
                speed_mps: 0.0,
                target_pos: hp,
                home_pos: hp,
                assigned_aircraft_id: None,
                lift_height_m: 0.0,
                beacon_on: false,
                active_spray: false,
                baggage_state: BaggageState::Patrolling,
                dropped_bag_pos: None,
                state_timer_s: rng.gen_range(2.0..9.0),
                patrol_idx: i % n_gates,
                job: VehJob::Idle,
                route: Vec::new(),
                work_pos: hp,
                work_hdg: 0.0,
                bags: 0,
                carts: [[hp[0], hp[1], 0.0]; 3],
                dwell_s: 0.0,
                unloading: false,
            });
            if *kind == GroundVehicleKind::BaggageTractor {
                hand_slots.push((vid, 2));
            }
            if *kind == GroundVehicleKind::PushbackTug {
                hand_slots.push((vid, 1));
            }
            vid += 1;
        }
        for (owner, n) in hand_slots {
            let is_tug = self.vehicles.iter().find(|v| v.id == owner).map(|v| v.kind == GroundVehicleKind::PushbackTug).unwrap_or(false);
            for k in 0..n {
                self.people.push(GroundPerson {
                    id: pid,
                    role: if is_tug { PersonRole::PushbackCrew } else { PersonRole::BaggageHandler },
                    pos: [0.0, 0.0, 0.0],
                    target: [0.0, 0.0],
                    heading_deg: 0.0,
                    walk_phase: k as f32 * 3.5,
                    shirt_rgb: if is_tug { [0.95, 0.45, 0.08] } else { [0.96, 0.82, 0.12] },
                    active: false,
                    owner,
                    carrying: false,
                    slot: k as u8,
                    speed: 0.0,
                    pause_s: 0.0,
                });
                pid += 1;
            }
        }

        // Airport Ramp Marshals & Passengers
        for (i, g) in gates.iter().enumerate() {
            self.people.push(GroundPerson {
                id: pid,
                role: PersonRole::RampMarshal,
                pos: [g.pos[0] + 18.0, 0.0, g.pos[1] - 12.0],
                target: [g.pos[0] + 22.0, g.pos[1] + 12.0],
                heading_deg: g.heading_deg,
                walk_phase: i as f32 * 0.9,
                shirt_rgb: [0.95, 0.85, 0.10],
                active: false,
                owner: i as u32 + 1,
                carrying: false,
                slot: 0,
                speed: 0.0,
                pause_s: 0.0,
            });
            pid += 1;

            if g.kind == TaxiNodeKind::RemoteStand {
                for j in 0..4 {
                    self.people.push(GroundPerson {
                        id: pid,
                        role: PersonRole::Passenger,
                        pos: [g.pos[0] - 25.0 + j as f32 * 4.0, 0.0, g.pos[1] + 22.0],
                        target: [g.pos[0] - 10.0, g.pos[1] + 6.0],
                        heading_deg: 0.0,
                        walk_phase: j as f32,
                        shirt_rgb: [0.22 + (j as f32 * 0.15), 0.35, 0.72],
                        active: false,
                        owner: 0,
                        carrying: false,
                        slot: 0,
                        speed: 0.0,
                        pause_s: 0.0,
                    });
                    pid += 1;
                }
            }
        }

        // Berlin Tempelhof abandoned park joggers & kite flyers on the runways (spread along both of them)
        if ap.icao == "EDDI" {
            let f = park_field(ap);
            for i in 0..8 {
                let rw = &ap.runways[i % ap.runways.len().max(1)];
                let v = (rw.center[0] - f.c[0]) * f.across[0] + (rw.center[1] - f.c[1]) * f.across[1];
                let [rx, rz] = f.at(-0.8 * f.half_len + i as f32 * (1.6 * f.half_len / 7.0), v);
                let tgt = f.at(-0.8 * f.half_len + i as f32 * (1.6 * f.half_len / 7.0) + 180.0, v + if i % 2 == 0 { 30.0 } else { -30.0 });
                let role = if i % 3 == 0 {
                    PersonRole::KiteFlyer
                } else {
                    PersonRole::ParkJogger
                };
                self.people.push(GroundPerson {
                    id: pid,
                    role,
                    pos: [rx, 0.0, rz],
                    target: tgt,
                    heading_deg: rw.heading_deg,
                    walk_phase: i as f32,
                    shirt_rgb: [0.92, 0.32, 0.24],
                    active: true,
                    owner: 0,
                    carrying: false,
                    slot: 0,
                    speed: 0.0,
                    pause_s: 0.0,
                });
                pid += 1;
            }
        }
    }

    pub fn tick<R: Rng>(
        &mut self,
        ap: &AirportDef,
        aircraft: &[Aircraft],
        emergency_active: bool,
        crash_target: Option<([f32; 2], bool)>,
        deice_speed_mult: f32,
        crew_speed_mult: f32,
        dt: f32,
        rng: &mut R,
    ) {
        let gates: Vec<_> = ap.gate_nodes().collect();

        // Update Jetbridges based on aircraft parked at gates
        for jb in &mut self.jetbridges {
            let occupied = aircraft.iter().any(|ac| {
                ac.assigned_gate_id == jb.gate_id
                    && matches!(ac.phase, FlightPhase::AtGateTurnaround)
                    && ac.turnaround_timer_s > 2.0
            });
            jb.target_extension = if occupied { 1.0 } else { 0.0 };
            let rate = 0.45 * crew_speed_mult * dt;
            if jb.extension < jb.target_extension {
                jb.extension = (jb.extension + rate).min(jb.target_extension);
            } else if jb.extension > jb.target_extension {
                jb.extension = (jb.extension - rate).max(jb.target_extension);
            }
        }

        // Find parked or pushing or deicing aircraft
        let parked_ac: Vec<&Aircraft> = aircraft
            .iter()
            .filter(|a| matches!(a.phase, FlightPhase::AtGateTurnaround))
            .collect();
        let deicing_ac: Vec<&Aircraft> = aircraft
            .iter()
            .filter(|a| matches!(a.phase, FlightPhase::DeIcing))
            .collect();
        let emergency_ac: Option<&Aircraft> = aircraft
            .iter()
            .find(|a| a.emergency != crate::sim::aircraft::EmergencyKind::None && a.pos[1] < 60.0);

        // ---- Dispatch: release crews of departed aircraft, assign idle vehicles to parked aircraft ----
        let crew_v = 9.0 * crew_speed_mult;
        for v in &mut self.vehicles {
            if let Some(id) = v.assigned_aircraft_id {
                let ac = aircraft.iter().find(|a| a.id == id);
                let keep = match (v.kind, ac) {
                    (_, None) => false,
                    (GroundVehicleKind::PushbackTug, Some(a)) => {
                        matches!(a.phase, FlightPhase::Pushback) || (matches!(a.phase, FlightPhase::AtGateTurnaround) && a.turnaround_timer_s < 34.0)
                    }
                    (GroundVehicleKind::FuelTruck, Some(a)) => matches!(a.phase, FlightPhase::AtGateTurnaround) && a.turnaround_timer_s > FUEL_RELEASE_T,
                    (_, Some(a)) => matches!(a.phase, FlightPhase::AtGateTurnaround),
                };
                let tug_busy = matches!(v.job, VehJob::Coupling | VehJob::Pushing | VehJob::Releasing);
                if !keep && !tug_busy {
                    v.assigned_aircraft_id = None;
                    v.job = VehJob::Returning;
                    v.route = plan_route(ap, [v.pos[0], v.pos[2]], v.home_pos);
                    v.bags = 0;
                }
            }
        }
        for ac in aircraft {
            let at_gate = matches!(ac.phase, FlightPhase::AtGateTurnaround);
            let pushing = matches!(ac.phase, FlightPhase::Pushback);
            if !at_gate && !pushing {
                continue;
            }
            let remote = ap.taxi_nodes.iter().any(|n| n.id == ac.assigned_gate_id && n.kind == TaxiNodeKind::RemoteStand);
            let mut needs: Vec<GroundVehicleKind> = Vec::new();
            if at_gate {
                needs.extend([GroundVehicleKind::BaggageTractor, GroundVehicleKind::CargoLoader]);
                if ac.turnaround_timer_s > FUEL_RELEASE_T + 6.0 {
                    needs.push(GroundVehicleKind::FuelTruck);
                }
                if ac.turnaround_timer_s > 14.0 {
                    needs.push(GroundVehicleKind::ToiletTruck);
                }
                if remote {
                    needs.extend([GroundVehicleKind::StairTruck, GroundVehicleKind::PaxBus]);
                }
            }
            if pushing || (at_gate && ac.turnaround_timer_s < 30.0) {
                needs.push(GroundVehicleKind::PushbackTug);
            }
            for kind in needs {
                if self.vehicles.iter().any(|v| v.kind == kind && v.assigned_aircraft_id == Some(ac.id)) {
                    continue;
                }
                let (spot, hdg) = work_spot(ac, kind);
                let best = self
                    .vehicles
                    .iter_mut()
                    .filter(|v| v.kind == kind && v.assigned_aircraft_id.is_none() && matches!(v.job, VehJob::Idle | VehJob::Returning))
                    .min_by(|a, b| dist2d([a.pos[0], a.pos[2]], spot).partial_cmp(&dist2d([b.pos[0], b.pos[2]], spot)).unwrap_or(std::cmp::Ordering::Equal));
                if let Some(v) = best {
                    v.assigned_aircraft_id = Some(ac.id);
                    v.work_pos = spot;
                    v.work_hdg = hdg;
                    v.route = plan_route(ap, [v.pos[0], v.pos[2]], spot);
                    v.job = VehJob::Going;
                    v.beacon_on = true;
                    v.state_timer_s = 0.0;
                    v.dwell_s = 0.0;
                    if kind == GroundVehicleKind::BaggageTractor {
                        v.unloading = unloading(ac.turnaround_timer_s);
                        v.bags = if v.unloading { 0 } else { bag_cap(ac) };
                    }
                }
            }
        }
        self.pushback_done.retain(|id| aircraft.iter().any(|a| a.id == *id));

        for v in &mut self.vehicles {
            v.active_spray = false;
            let asg = v.assigned_aircraft_id.and_then(|id| aircraft.iter().find(|a| a.id == id));
            match v.kind {
                GroundVehicleKind::DeIceTruck => {
                    if let Some(ac) = deicing_ac.first() {
                        v.target_pos = [ac.pos[0] + 18.0, ac.pos[2] + 12.0];
                        v.beacon_on = true;
                        drive_vehicle_towards(v, 11.0 * deice_speed_mult, dt);
                        if dist2d([v.pos[0], v.pos[2]], v.target_pos) < 28.0 {
                            v.active_spray = true;
                            v.lift_height_m = (v.lift_height_m + 3.0 * dt).min(8.5);
                        }
                    } else {
                        v.lift_height_m = (v.lift_height_m - 3.0 * dt).max(0.0);
                        v.target_pos = v.home_pos;
                        drive_vehicle_towards(v, 8.0, dt);
                    }
                }
                GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance => {
                    if let (Some((c, spray)), GroundVehicleKind::FireTruck) = (crash_target, v.kind) {
                        // ARFF at a wreck: drive up, park upwind-ish ~28 m out and spray
                        v.beacon_on = true;
                        let k = (v.id % 4) as f32;
                        let ang = k * 1.1 + 0.6;
                        v.target_pos = [c[0] + ang.cos() * 30.0, c[1] + ang.sin() * 30.0];
                        let d = dist2d([v.pos[0], v.pos[2]], v.target_pos);
                        drive_vehicle_towards(v, if d > 60.0 { 24.0 } else { (d * 0.4).clamp(0.0, 24.0) }, dt);
                        v.active_spray = spray && d < 12.0;
                        if v.active_spray {
                            v.heading_deg = (c[0] - v.pos[0]).atan2(-(c[1] - v.pos[2])).to_degrees();
                        }
                    } else if let (Some((c, _)), GroundVehicleKind::Ambulance) = (crash_target, v.kind) {
                        v.beacon_on = true;
                        v.target_pos = [c[0] - 24.0, c[1] + 20.0];
                        drive_vehicle_towards(v, 22.0, dt);
                    } else if emergency_active || emergency_ac.is_some() {
                        v.beacon_on = true;
                        if let Some(ac) = emergency_ac {
                            v.target_pos = [ac.pos[0] + 35.0, ac.pos[2] + 35.0];
                        } else if let Some(rw) = ap.runways.first() {
                            v.target_pos = [rw.center[0] + 50.0, rw.center[1] + 50.0];
                        }
                        drive_vehicle_towards(v, 22.0, dt);
                    } else {
                        v.beacon_on = false;
                        v.target_pos = v.home_pos;
                        drive_vehicle_towards(v, 10.0, dt);
                    }
                }
                GroundVehicleKind::AirportShuttle => {}
                GroundVehicleKind::CrewBuggy => {
                    match v.job {
                        VehJob::Idle | VehJob::Returning => {
                            v.state_timer_s -= dt;
                            v.speed_mps = 0.0;
                            if v.state_timer_s <= 0.0 && !gates.is_empty() {
                                let g = gates[rng.gen_range(0..gates.len())];
                                let hr = g.heading_deg.to_radians();
                                let tgt = [g.pos[0] - hr.sin() * 26.0 + hr.cos() * 9.0, g.pos[1] + hr.cos() * 26.0 + hr.sin() * 9.0];
                                v.route = plan_route(ap, [v.pos[0], v.pos[2]], tgt);
                                v.work_pos = tgt;
                                v.job = VehJob::Going;
                                v.beacon_on = false;
                            }
                        }
                        VehJob::Going => {
                            if follow_route(v, 6.5 * crew_speed_mult, dt) {
                                v.job = VehJob::Working;
                                v.state_timer_s = rng.gen_range(5.0..13.0);
                            }
                        }
                        _ => {
                            v.speed_mps = 0.0;
                            v.state_timer_s -= dt;
                            if v.state_timer_s <= 0.0 {
                                v.job = VehJob::Idle;
                                v.state_timer_s = rng.gen_range(0.5..4.0);
                            }
                        }
                    }
                }
                GroundVehicleKind::PushbackTug => {
                    let nose_of = |a: &Aircraft| {
                        let f = unit_fwd(a.heading_deg);
                        let d = a.aircraft_type.length_m() * 0.5 + 3.6;
                        [a.pos[0] + f[0] * d, a.pos[2] + f[1] * d]
                    };
                    match (v.job, asg) {
                        (VehJob::Going, Some(a)) => {
                            v.work_pos = nose_of(a);
                            v.work_hdg = (a.heading_deg + 180.0) % 360.0;
                            if follow_route(v, crew_v, dt) {
                                v.job = VehJob::Working;
                            }
                        }
                        (VehJob::Working, Some(a)) => {
                            v.heading_deg = lerp_angle_deg(v.heading_deg, v.work_hdg, dt * 3.0);
                            v.speed_mps = 0.0;
                            if matches!(a.phase, FlightPhase::Pushback) && dist2d([v.pos[0], v.pos[2]], nose_of(a)) < 5.0 {
                                v.job = VehJob::Coupling;
                                v.state_timer_s = 4.0;
                            }
                        }
                        (VehJob::Coupling, Some(a)) => {
                            // creep up to the nose gear and connect the tow bar
                            let n = nose_of(a);
                            v.pos[0] += (n[0] - v.pos[0]) * (dt * 1.5).min(1.0);
                            v.pos[2] += (n[1] - v.pos[2]) * (dt * 1.5).min(1.0);
                            v.heading_deg = lerp_angle_deg(v.heading_deg, (a.heading_deg + 180.0) % 360.0, dt * 4.0);
                            v.state_timer_s -= dt * crew_speed_mult;
                            if v.state_timer_s <= 0.0 {
                                v.job = VehJob::Pushing;
                                v.work_pos = [a.pos[0], a.pos[2]];
                            }
                        }
                        (VehJob::Pushing, Some(a)) => {
                            let n = nose_of(a);
                            v.pos[0] = n[0];
                            v.pos[2] = n[1];
                            v.heading_deg = (a.heading_deg + 180.0) % 360.0;
                            let d = dist2d([a.pos[0], a.pos[2]], v.work_pos);
                            v.speed_mps = push_speed(d);
                            if d >= PUSH_DISTANCE_M {
                                v.job = VehJob::Releasing;
                                v.state_timer_s = 3.5;
                                v.speed_mps = 0.0;
                            }
                        }
                        (VehJob::Releasing, _) => {
                            v.speed_mps = 0.0;
                            v.state_timer_s -= dt * crew_speed_mult;
                            if v.state_timer_s <= 0.0 {
                                if let Some(id) = v.assigned_aircraft_id {
                                    self.pushback_done.insert(id);
                                }
                                v.assigned_aircraft_id = None;
                                v.job = VehJob::Returning;
                                v.route = plan_route(ap, [v.pos[0], v.pos[2]], v.home_pos);
                            }
                        }
                        (VehJob::Returning, _) => {
                            if follow_route(v, 8.5, dt) {
                                v.job = VehJob::Idle;
                                v.beacon_on = false;
                            }
                        }
                        (VehJob::Going | VehJob::Working | VehJob::Coupling | VehJob::Pushing, None) => {
                            v.job = VehJob::Returning;
                            v.assigned_aircraft_id = None;
                            v.route = plan_route(ap, [v.pos[0], v.pos[2]], v.home_pos);
                        }
                        _ => {
                            v.speed_mps = 0.0;
                        }
                    }
                }
                // Ramp service fleet: drive the real taxi graph to the aircraft, dock, work, then drive home
                _ => {
                    match v.job {
                        VehJob::Going => {
                            if follow_route(v, crew_v, dt) {
                                v.job = VehJob::Working;
                                v.dwell_s = 0.0;
                            }
                        }
                        VehJob::Working => {
                            v.speed_mps = 0.0;
                            v.dwell_s += dt * crew_speed_mult;
                            if v.kind == GroundVehicleKind::BaggageTractor {
                                if let Some(a) = asg {
                                    if v.unloading && !unloading(a.turnaround_timer_s) {
                                        // arrival bags are gone: the outbound bags have been brought out
                                        v.unloading = false;
                                        v.bags = bag_cap(a);
                                    }
                                }
                            }
                            v.heading_deg = lerp_angle_deg(v.heading_deg, v.work_hdg, dt * 2.5);
                            if matches!(v.kind, GroundVehicleKind::CargoLoader | GroundVehicleKind::StairTruck) {
                                let max = if v.kind == GroundVehicleKind::CargoLoader { 2.9 } else { 3.2 };
                                v.lift_height_m = (v.lift_height_m + 1.4 * dt).min(max);
                            }
                            if v.kind == GroundVehicleKind::BaggageTractor && v.bags == 0 && !v.unloading {
                                v.state_timer_s += dt;
                            }
                        }
                        VehJob::Returning => {
                            v.lift_height_m = (v.lift_height_m - 1.6 * dt).max(0.0);
                            if follow_route(v, 7.5, dt) {
                                v.job = VehJob::Idle;
                                v.beacon_on = false;
                            }
                        }
                        _ => {
                            v.speed_mps = 0.0;
                            v.lift_height_m = (v.lift_height_m - 1.6 * dt).max(0.0);
                        }
                    }
                    if v.kind == GroundVehicleKind::BaggageTractor {
                        // trailing carts articulate behind the tractor
                        let mut lead = [v.pos[0], v.pos[2]];
                        for c in v.carts.iter_mut() {
                            let dx = lead[0] - c[0];
                            let dz = lead[1] - c[1];
                            let d = (dx * dx + dz * dz).sqrt().max(0.001);
                            let hitch = 3.9;
                            c[0] = lead[0] - dx / d * hitch;
                            c[1] = lead[1] - dz / d * hitch;
                            c[2] = dx.atan2(-dz).to_degrees();
                            lead = [c[0], c[1]];
                        }
                    }
                }
            }
        }

        // Baggage handlers shuttle suitcases from the cart train onto the loader belt; pushback crew walk beside the tug
        let snapshot: Vec<GroundVehicle> = self.vehicles.clone();
        for p in &mut self.people {
            match p.role {
                PersonRole::BaggageHandler => {
                    let Some(tr) = snapshot.iter().find(|v| v.id == p.owner) else { continue };
                    let loader = tr
                        .assigned_aircraft_id
                        .and_then(|id| snapshot.iter().find(|v| v.kind == GroundVehicleKind::CargoLoader && v.assigned_aircraft_id == Some(id) && v.job == VehJob::Working));
                    let ac = tr.assigned_aircraft_id.and_then(|id| aircraft.iter().find(|a| a.id == id));
                    let unl = tr.unloading;
                    let cap = ac.map(bag_cap).unwrap_or(22);
                    let working = tr.job == VehJob::Working && loader.is_some() && if unl { tr.bags < cap } else { tr.bags > 0 };
                    p.active = working;
                    if !working {
                        p.carrying = false;
                        continue;
                    }
                    let l = loader.unwrap();
                    p.walk_phase += dt * crew_speed_mult;
                    let u = bag_u(p.walk_phase, p.slot);
                    let foot = bag_foot(l);
                    let cart = &tr.carts[0];
                    let cart_pt = [cart[0] + (unit_rgt(tr.heading_deg)[0]) * -1.6, cart[1] + unit_rgt(tr.heading_deg)[1] * -1.6];
                    // loading: cart -> belt foot; unloading: belt foot -> cart
                    let (a, b) = if unl { (foot, cart_pt) } else { (cart_pt, foot) };
                    let (stage, sub) = bag_stage(u);
                    let (from, to, s) = match stage {
                        BagStage::Pick => (a, a, 0.0),
                        BagStage::Carry => (a, b, sub),
                        BagStage::Place => (b, b, 1.0),
                        BagStage::Return => (b, a, sub),
                    };
                    let se = s * s * (3.0 - 2.0 * s);
                    p.pos[0] = from[0] + (to[0] - from[0]) * se;
                    p.pos[2] = from[1] + (to[1] - from[1]) * se;
                    p.carrying = bag_carrying(u);
                    let moving = matches!(stage, BagStage::Carry | BagStage::Return);
                    if moving {
                        p.heading_deg = heading_to([from[0], from[1]], [to[0], to[1]]);
                    } else {
                        // face the thing being handled: the belt while placing, the pick-up spot otherwise
                        let face = if matches!(stage, BagStage::Place) { b } else { a };
                        let tgt = if (face[0] - foot[0]).abs() < 0.01 && (face[1] - foot[1]).abs() < 0.01 { [l.pos[0], l.pos[2]] } else { [tr.carts[0][0], tr.carts[0][1]] };
                        p.heading_deg = heading_to([p.pos[0], p.pos[2]], tgt);
                    }
                    p.target = to;
                    // the bag changes hands exactly once per cycle, right after the Place stage starts
                    if u > 0.58 && u < 0.58 + dt * crew_speed_mult / BAG_CYCLE_S * 1.5 + 0.0001 {
                        if let Some(tv) = self.vehicles.iter_mut().find(|v| v.id == p.owner) {
                            tv.bags = if unl { (tv.bags + 1).min(cap) } else { tv.bags.saturating_sub(1) };
                        }
                    }
                }
                PersonRole::PushbackCrew => {
                    let Some(tug) = snapshot.iter().find(|v| v.id == p.owner) else { continue };
                    let on = matches!(tug.job, VehJob::Coupling | VehJob::Pushing | VehJob::Releasing);
                    p.active = on;
                    if on {
                        let r = unit_rgt(tug.heading_deg);
                        let f = unit_fwd(tug.heading_deg);
                        p.pos[0] = tug.pos[0] + r[0] * 3.4 + f[0] * 1.5;
                        p.pos[2] = tug.pos[2] + r[1] * 3.4 + f[1] * 1.5;
                        p.heading_deg = tug.heading_deg;
                        p.walk_phase += tug.speed_mps.max(0.3) * dt * 2.8;
                    }
                }
                _ => {}
            }
        }

        // Update ground people (passengers at remote stands, marshals, Tempelhof joggers!)
        let remote_busy = parked_ac.iter().any(|ac| {
            ap.taxi_nodes
                .iter()
                .any(|n| n.id == ac.assigned_gate_id && n.kind == TaxiNodeKind::RemoteStand)
        });
        for p in &mut self.people {
            match p.role {
                PersonRole::Passenger => {
                    p.active = remote_busy;
                    if p.active {
                        step_person(p, 1.35, dt, rng);
                    }
                }
                PersonRole::RampMarshal => {
                    let gid = gates.get((p.owner as usize).saturating_sub(1)).map(|g| g.id);
                    p.active = gid.map(|id| parked_ac.iter().any(|a| a.assigned_gate_id == id)).unwrap_or(false);
                    p.walk_phase += dt * 4.5;
                }
                PersonRole::ParkJogger | PersonRole::KiteFlyer => {
                    // Scatter if any aircraft approaches on the runway!
                    let danger = aircraft.iter().any(|ac| {
                        dist2d([ac.pos[0], ac.pos[2]], [p.pos[0], p.pos[2]]) < 380.0
                            && ac.pos[1] < 80.0
                    });
                    let speed = if danger { 6.5 } else if p.role == PersonRole::ParkJogger { 3.2 } else { 1.1 };
                    if danger {
                        p.target = park_scatter_target(ap, [p.pos[0], p.pos[2]]);
                        p.pause_s = 0.0;
                    }
                    step_person(p, speed, dt, rng);
                    if dist2d([p.pos[0], p.pos[2]], p.target) < 8.0 {
                        let f = park_field(ap);
                        p.target = f.at(rng.gen_range(-f.half_len..f.half_len), rng.gen_range(-f.half_w..f.half_w));
                    }
                }
                _ => {}
            }
        }
    }
}

/// The park the Tempelhof joggers and kite flyers roam: a box along the runways (centre between them, axis along runway
/// 0) covering both runways.
pub struct ParkField {
    pub c: [f32; 2],
    pub dir: [f32; 2],
    pub across: [f32; 2],
    pub half_len: f32,
    pub half_w: f32,
}

impl ParkField {
    pub fn at(&self, u: f32, v: f32) -> [f32; 2] {
        [self.c[0] + self.dir[0] * u + self.across[0] * v, self.c[1] + self.dir[1] * u + self.across[1] * v]
    }
}

pub fn park_field(ap: &AirportDef) -> ParkField {
    let n = ap.runways.len().max(1) as f32;
    let c = ap.runways.iter().fold([0.0f32, 0.0], |s, r| [s[0] + r.center[0] / n, s[1] + r.center[1] / n]);
    let h = ap.runways.first().map(|r| r.heading_deg).unwrap_or(90.0).to_radians();
    let dir = [h.sin(), -h.cos()];
    let across = [-dir[1], dir[0]];
    let half_len = ap.runways.iter().map(|r| r.length_m).fold(800.0f32, f32::max) * 0.42;
    let half_w = ap.runways.iter().map(|r| ((r.center[0] - c[0]) * across[0] + (r.center[1] - c[1]) * across[1]).abs()).fold(0.0f32, f32::max) + 70.0;
    ParkField { c, dir, across, half_len, half_w }
}

/// Where a park visitor runs to when an aircraft comes: straight off the runways, to the near side of the field.
pub fn park_scatter_target(ap: &AirportDef, pos: [f32; 2]) -> [f32; 2] {
    let f = park_field(ap);
    let u = (pos[0] - f.c[0]) * f.dir[0] + (pos[1] - f.c[1]) * f.dir[1];
    let v = (pos[0] - f.c[0]) * f.across[0] + (pos[1] - f.c[1]) * f.across[1];
    f.at(u, if v >= 0.0 { f.half_w + 240.0 } else { -(f.half_w + 240.0) })
}

fn drive_vehicle_towards(v: &mut GroundVehicle, max_speed: f32, dt: f32) {
    let cur = [v.pos[0], v.pos[2]];
    let d = dist2d(cur, v.target_pos);
    if d < 1.5 {
        v.speed_mps = 0.0;
        return;
    }
    let desired_hdg = heading_to(cur, v.target_pos);
    v.heading_deg = lerp_angle_deg(v.heading_deg, desired_hdg, dt * 4.5);
    let spd = max_speed.min(d * 1.5);
    v.speed_mps = spd;
    let rad = v.heading_deg.to_radians();
    v.pos[0] += rad.sin() * spd * dt;
    v.pos[2] -= rad.cos() * spd * dt;
}

fn step_person<R: Rng>(p: &mut GroundPerson, max_speed: f32, dt: f32, rng: &mut R) {
    // pause at the end of a leg: slow to a stop, look around, then pick the next spot
    if p.pause_s > 0.0 {
        p.pause_s -= dt;
        p.speed = (p.speed - 2.0 * dt).max(0.0);
        let rad = p.heading_deg.to_radians();
        p.pos[0] += rad.sin() * p.speed * dt;
        p.pos[2] -= rad.cos() * p.speed * dt;
        p.walk_phase += p.speed * dt * std::f32::consts::TAU / (2.0 * (0.95 + 0.42 * p.speed));
        return;
    }
    let cur = [p.pos[0], p.pos[2]];
    let d = dist2d(cur, p.target);
    if d < 1.2 {
        p.target = [p.target[0] + rng.gen_range(-12.0..12.0), p.target[1] + rng.gen_range(-12.0..12.0)];
        if max_speed < 2.5 {
            p.pause_s = rng.gen_range(1.5..5.0);
        }
        return;
    }
    let desired = heading_to(cur, p.target);
    let err = ((desired - p.heading_deg + 540.0).rem_euclid(360.0) - 180.0).abs();
    // turn at a human rate (faster when nearly standing), slow down for a sharp turn, ease into the stop
    let turn = if p.speed < 0.4 { 260.0 } else { 160.0 } * dt;
    let dh = ((desired - p.heading_deg + 540.0).rem_euclid(360.0) - 180.0).clamp(-turn, turn);
    p.heading_deg = (p.heading_deg + dh).rem_euclid(360.0);
    let turn_k = 1.0 - 0.6 * ((err - 30.0) / 90.0).clamp(0.0, 1.0);
    let target_v = (max_speed * turn_k).min((2.0 * 1.2 * d).sqrt());
    let acc = if target_v > p.speed { 1.3 } else { 2.2 };
    p.speed += (target_v - p.speed).clamp(-acc * dt, acc * dt);
    let rad = p.heading_deg.to_radians();
    p.pos[0] += rad.sin() * p.speed * dt;
    p.pos[2] -= rad.cos() * p.speed * dt;
    // the renderer animates with `Rig::walk(walk_phase * 2)`: one gait cycle per 0.95 + 0.42·v metres
    p.walk_phase += p.speed * dt * std::f32::consts::TAU / (2.0 * (0.95 + 0.42 * p.speed));
}

// ---------------------------------------------------------------------------------------------------------------
//  Turnaround choreography (pure functions of sim clocks; the renderer animates workers from these)
// ---------------------------------------------------------------------------------------------------------------

/// Seconds of turnaround left at which the fuel truck is released.
pub const FUEL_RELEASE_T: f32 = 9.0;
/// Handler cycle length (seconds) and the turnaround time left at which arrival bags are out and loading begins.
pub const BAG_CYCLE_S: f32 = 8.0;
pub const BAG_SWITCH_T: f32 = 40.0;

/// Arrival bags come off the aircraft while more than `BAG_SWITCH_T` seconds of turnaround remain.
pub fn unloading(t_left: f32) -> bool {
    t_left > BAG_SWITCH_T
}

pub fn bag_cap(ac: &Aircraft) -> u32 {
    if ac.aircraft_type.length_m() > 55.0 {
        36
    } else {
        22
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BagStage {
    Pick,
    Carry,
    Place,
    Return,
}

/// Position in the handler cycle (0..1) from the person's accumulated phase and slot.
pub fn bag_u(walk_phase: f32, slot: u8) -> f32 {
    ((walk_phase / BAG_CYCLE_S) + slot as f32 * 0.5).fract()
}

/// Stage of the handler cycle and progress (0..1) within it.
pub fn bag_stage(u: f32) -> (BagStage, f32) {
    if u < 0.12 {
        (BagStage::Pick, u / 0.12)
    } else if u < 0.52 {
        (BagStage::Carry, (u - 0.12) / 0.40)
    } else if u < 0.62 {
        (BagStage::Place, (u - 0.52) / 0.10)
    } else {
        (BagStage::Return, (u - 0.62) / 0.38)
    }
}

pub fn bag_carrying(u: f32) -> bool {
    (0.12..0.58).contains(&u)
}

/// Where handlers hand bags to / take bags from the belt's low end (world x/z): beside the loader, level with the belt hinge.
pub fn bag_foot(loader: &GroundVehicle) -> [f32; 2] {
    bag_foot_at([loader.pos[0], loader.pos[2]], loader.heading_deg)
}

pub fn bag_foot_at(pos: [f32; 2], heading_deg: f32) -> [f32; 2] {
    let f = unit_fwd(heading_deg);
    let r = unit_rgt(heading_deg);
    [pos[0] + f[0] * 2.0 + r[0] * 1.9, pos[1] + f[1] * 2.0 + r[1] * 1.9]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuelStage {
    /// truck parked, driver still in the cab
    Waiting,
    Dismount,
    BondWalk,
    BondClip,
    BondBack,
    HoseWalk,
    Connect,
    /// hose attached, fuel flowing, fueler watching the gauge
    Monitor,
    DisWalk,
    Disconnect,
    HoseBack,
    BondOff,
    Remount,
    /// all stowed, driver back in the cab
    Done,
}

#[derive(Debug, Clone, Copy)]
pub struct FuelPhase {
    pub stage: FuelStage,
    /// progress inside the stage, 0..1
    pub u: f32,
    /// 0 = bonding cable stowed, 1 = clipped to the aircraft
    pub bond: f32,
    /// 0 = hose coupling off the wing, 1 = locked into the fuel port
    pub link: f32,
}

const FUEL_SEQ: [(FuelStage, f32); 7] = [
    (FuelStage::Dismount, 1.5),
    (FuelStage::BondWalk, 2.5),
    (FuelStage::BondClip, 1.2),
    (FuelStage::BondBack, 2.5),
    (FuelStage::HoseWalk, 4.5),
    (FuelStage::Connect, 2.0),
    (FuelStage::Monitor, 0.0),
];
const FUEL_END_SEQ: [(FuelStage, f32); 6] = [
    (FuelStage::DisWalk, 3.0),
    (FuelStage::Disconnect, 2.0),
    (FuelStage::HoseBack, 4.5),
    (FuelStage::BondOff, 6.0),
    (FuelStage::Remount, 1.5),
    (FuelStage::Done, 0.0),
];
/// Turnaround time left at which the fueler starts to disconnect (sequence lasts 17.5 s, truck leaves at `FUEL_RELEASE_T`).
pub const FUEL_DISCONNECT_T: f32 = FUEL_RELEASE_T + 17.5 + 1.0;

/// Fuelling choreography. `dwell_s` = seconds the truck has been docked, `t_left` = turnaround seconds remaining.
pub fn fuel_phase(dwell_s: f32, t_left: f32) -> FuelPhase {
    let waiting = FuelPhase { stage: FuelStage::Waiting, u: 0.0, bond: 0.0, link: 0.0 };
    let done = FuelPhase { stage: FuelStage::Done, u: 0.0, bond: 0.0, link: 0.0 };
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let dwell = dwell_s - 1.0; // a moment of settling after the brake is set
    let connect_total: f32 = FUEL_SEQ.iter().map(|s| s.1).sum();
    if t_left <= FUEL_DISCONNECT_T {
        // disconnect side (only if the connect sequence actually completed)
        if dwell < connect_total {
            return if t_left <= FUEL_RELEASE_T { done } else { waiting };
        }
        let mut t = FUEL_DISCONNECT_T - t_left;
        for (st, d) in FUEL_END_SEQ {
            if t < d || d == 0.0 {
                let u = if d > 0.0 { t / d } else { 0.0 };
                let (link, bond) = match st {
                    FuelStage::DisWalk => (1.0, 1.0),
                    FuelStage::Disconnect => (1.0 - ease(u * 1.6 - 0.3), 1.0),
                    FuelStage::HoseBack => (0.0, 1.0),
                    FuelStage::BondOff => (0.0, 1.0 - ease(u * 2.0 - 0.8)),
                    _ => (0.0, 0.0),
                };
                return FuelPhase { stage: st, u, bond, link };
            }
            t -= d;
        }
        return done;
    }
    if dwell < 0.0 {
        return waiting;
    }
    let mut t = dwell;
    for (st, d) in FUEL_SEQ {
        if t < d || d == 0.0 {
            let u = if d > 0.0 { t / d } else { 0.0 };
            let (link, bond) = match st {
                FuelStage::BondClip => (0.0, ease(u * 2.0 - 0.6)),
                FuelStage::BondBack | FuelStage::HoseWalk => (0.0, 1.0),
                FuelStage::Connect => (ease(u * 1.6 - 0.5), 1.0),
                FuelStage::Monitor => (1.0, 1.0),
                _ => (0.0, 0.0),
            };
            return FuelPhase { stage: st, u, bond, link };
        }
        t -= d;
    }
    FuelPhase { stage: FuelStage::Monitor, u: 0.0, bond: 1.0, link: 1.0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChockStage {
    Idle,
    /// walking out to the main gear
    Walk,
    /// kneeling, placing / removing the chock
    Work,
    /// walking back to the stand-by spot
    Away,
}

/// Chock crew timeline for a parked aircraft. Returns (stage, progress, chocks_on_wheels, placing?).
/// `placing` = false means the crew is taking the chocks off again.
pub fn chock_phase(t_left: f32) -> (ChockStage, f32, bool, bool) {
    // placing: 69..61 walk, 61..58 work, 58..54 away; removal: 22..14 walk, 14..11 work, 11..7 away
    let seg = |a: f32, b: f32| ((a - t_left) / (a - b)).clamp(0.0, 1.0);
    if t_left > 69.0 {
        (ChockStage::Idle, 0.0, false, true)
    } else if t_left > 61.0 {
        (ChockStage::Walk, seg(69.0, 61.0), false, true)
    } else if t_left > 58.0 {
        (ChockStage::Work, seg(61.0, 58.0), seg(61.0, 58.0) > 0.5, true)
    } else if t_left > 54.0 {
        (ChockStage::Away, seg(58.0, 54.0), true, true)
    } else if t_left > 22.0 {
        (ChockStage::Idle, 0.0, true, false)
    } else if t_left > 14.0 {
        (ChockStage::Walk, seg(22.0, 14.0), true, false)
    } else if t_left > 11.0 {
        (ChockStage::Work, seg(14.0, 11.0), seg(14.0, 11.0) < 0.5, false)
    } else if t_left > 7.0 {
        (ChockStage::Away, seg(11.0, 7.0), false, false)
    } else {
        (ChockStage::Idle, 0.0, false, false)
    }
}

pub const PUSH_DISTANCE_M: f32 = 30.0;

pub fn push_speed(d: f32) -> f32 {
    (0.45 + d * 0.32).min((PUSH_DISTANCE_M - d) * 0.6 + 0.35).clamp(0.35, 2.7)
}

pub fn unit_fwd(h: f32) -> [f32; 2] {
    let r = h.to_radians();
    [r.sin(), -r.cos()]
}

pub fn unit_rgt(h: f32) -> [f32; 2] {
    let r = h.to_radians();
    [r.cos(), r.sin()]
}

/// Distance of the fuel truck's centre line from the aircraft axis.
pub fn fuel_truck_side(span: f32) -> f32 {
    (span * 0.27 + 4.2).max(13.5)
}

/// Where a service vehicle parks relative to a stationary aircraft (world x/z + heading).
fn work_spot(ac: &Aircraft, kind: GroundVehicleKind) -> ([f32; 2], f32) {
    let f = unit_fwd(ac.heading_deg);
    let r = unit_rgt(ac.heading_deg);
    let l = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let h = ac.heading_deg;
    let at = |along: f32, side: f32| [ac.pos[0] + f[0] * along + r[0] * side, ac.pos[2] + f[1] * along + r[1] * side];
    match kind {
        GroundVehicleKind::CargoLoader => (at(-l * 0.16, l * 0.048 + 5.4), (h + 270.0) % 360.0),
        GroundVehicleKind::BaggageTractor => (at(-l * 0.16 + 9.5, l * 0.048 + 16.5), h),
        GroundVehicleKind::FuelTruck => (at(-l * 0.02, fuel_truck_side(span)), (h + 180.0) % 360.0),
        GroundVehicleKind::ToiletTruck => (at(-l * 0.36, -(l * 0.05 + 4.8)), (h + 90.0) % 360.0),
        GroundVehicleKind::StairTruck => (at(l * 0.2, -(l * 0.048 + 3.6)), (h + 90.0) % 360.0),
        GroundVehicleKind::PaxBus => (at(l * 0.04, -(l * 0.05 + 12.0)), h),
        _ => (at(l * 0.5 + 3.6, 0.0), (h + 180.0) % 360.0),
    }
}

/// Route along the real taxi graph from `from` to `to`, finishing with a straight leg to the exact spot.
pub fn plan_route(ap: &AirportDef, from: [f32; 2], to: [f32; 2]) -> Vec<[f32; 2]> {
    use crate::sim::aircraft::{find_taxi_path, nearest_node_id};
    if dist2d(from, to) < 60.0 {
        return vec![to];
    }
    let a = nearest_node_id(ap, from, None);
    let b = nearest_node_id(ap, to, None);
    let path = find_taxi_path(ap, &a, &b);
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(path.len() + 1);
    for id in &path {
        if let Some(n) = ap.taxi_nodes.iter().find(|n| n.id == id.as_str()) {
            let p = n.pos;
            if out.last().map(|l| dist2d(*l, p) > 10.0).unwrap_or(true) {
                out.push(p);
            }
        }
    }
    // never double back to a node behind the start
    while out.len() > 1 && dist2d(from, out[1]) < dist2d(out[0], out[1]) {
        out.remove(0);
    }
    if out.len() > 80 {
        out.drain(..out.len() - 80);
    }
    out.push(to);
    out
}

/// Advance along the planned route; returns true on arrival at the final point.
fn follow_route(v: &mut GroundVehicle, max_speed: f32, dt: f32) -> bool {
    let cur = [v.pos[0], v.pos[2]];
    let Some(&wp) = v.route.first() else {
        v.speed_mps = 0.0;
        return true;
    };
    let last = v.route.len() == 1;
    let d = dist2d(cur, wp);
    if (last && d < 0.8) || (!last && d < 7.0) {
        if last {
            v.route.clear();
            v.speed_mps = 0.0;
            return true;
        }
        v.route.remove(0);
        return false;
    }
    let desired = heading_to(cur, wp);
    let diff = ((desired - v.heading_deg + 540.0) % 360.0 - 180.0).abs();
    v.heading_deg = lerp_angle_deg(v.heading_deg, desired, dt * 3.2);
    let mut spd = max_speed;
    if last {
        spd = spd.min(0.8 + d * 0.9);
    }
    spd *= (1.0 - diff / 140.0).clamp(0.25, 1.0);
    v.speed_mps = spd;
    let r = v.heading_deg.to_radians();
    v.pos[0] += r.sin() * spd * dt;
    v.pos[2] -= r.cos() * spd * dt;
    false
}

#[cfg(test)]
mod crew_tests {
    use super::*;

    #[test]
    fn fuel_sequence_connects_monitors_and_stows() {
        // arrives with plenty of turnaround left: runs the whole connect sequence in order
        let mut seen = Vec::new();
        let mut t = 0.0;
        while t < 56.0 {
            let ph = fuel_phase(t, 62.0 - t);
            if seen.last() != Some(&ph.stage) {
                seen.push(ph.stage);
            }
            assert!((0.0..=1.0).contains(&ph.link) && (0.0..=1.0).contains(&ph.bond));
            t += 0.1;
        }
        use FuelStage::*;
        assert_eq!(seen, vec![Waiting, Dismount, BondWalk, BondClip, BondBack, HoseWalk, Connect, Monitor, DisWalk, Disconnect, HoseBack, BondOff, Remount, Done]);
        // while monitoring the hose is locked in and bonded
        let m = fuel_phase(25.0, 50.0);
        assert_eq!((m.stage, m.link, m.bond), (Monitor, 1.0, 1.0));
        // nothing left connected when the truck is released
        let d = fuel_phase(60.0, FUEL_RELEASE_T);
        assert_eq!((d.stage, d.link, d.bond), (Done, 0.0, 0.0));
        // a truck that arrives too late never connects
        let late = fuel_phase(3.0, 20.0);
        assert_eq!((late.stage, late.link), (Waiting, 0.0));
    }

    #[test]
    fn chocks_go_on_then_off() {
        assert!(!chock_phase(70.0).2);
        assert!(chock_phase(57.0).2, "chocks should be on after placement");
        assert!(chock_phase(40.0).2 && chock_phase(25.0).2);
        assert!(!chock_phase(12.0).2, "chocks removed before the tug pushes");
        assert!(!chock_phase(2.0).2);
        assert_eq!(chock_phase(65.0).0, ChockStage::Walk);
        assert_eq!(chock_phase(18.0).0, ChockStage::Walk);
    }

    #[test]
    fn baggage_cycle_covers_all_stages_and_unload_flips() {
        let mut seen = std::collections::HashSet::new();
        for i in 0..100 {
            seen.insert(bag_stage(i as f32 / 100.0).0 as u8);
        }
        assert_eq!(seen.len(), 4);
        assert!(unloading(60.0) && !unloading(30.0));
        assert!(bag_carrying(0.3) && !bag_carrying(0.05) && !bag_carrying(0.8));
        assert!((bag_u(BAG_CYCLE_S * 1.25, 0) - 0.25).abs() < 1e-4);
    }
}
