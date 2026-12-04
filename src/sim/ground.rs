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
}

#[derive(Debug, Clone, Default)]
pub struct GroundOps {
    pub vehicles: Vec<GroundVehicle>,
    pub jetbridges: Vec<Jetbridge>,
    pub people: Vec<GroundPerson>,
    pub pending_bag_captions: Vec<String>,
    pub bags_rescued_delta: u32,
}

impl GroundOps {
    pub fn init_for_airport<R: Rng>(&mut self, ap: &AirportDef, rng: &mut R) {
        self.vehicles.clear();
        self.jetbridges.clear();
        self.people.clear();
        self.pending_bag_captions.clear();
        self.bags_rescued_delta = 0;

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

        let base = gates.first().map(|g| g.pos).unwrap_or([0.0, 0.0]);
        let kinds = [
            GroundVehicleKind::PushbackTug,
            GroundVehicleKind::PushbackTug,
            GroundVehicleKind::BaggageTractor,
            GroundVehicleKind::BaggageTractor,
            GroundVehicleKind::FuelTruck,
            GroundVehicleKind::CargoLoader,
            GroundVehicleKind::ToiletTruck,
            GroundVehicleKind::StairTruck,
            GroundVehicleKind::PaxBus,
            GroundVehicleKind::DeIceTruck,
            GroundVehicleKind::FireTruck,
            GroundVehicleKind::Ambulance,
        ];

        for (i, kind) in kinds.iter().enumerate() {
            let offset_x = ((i as f32 % 4.0) - 1.5) * 42.0;
            let offset_z = ((i as f32 / 4.0).floor() - 1.0) * 38.0;
            let hp = [base[0] + offset_x, base[1] + offset_z];
            self.vehicles.push(GroundVehicle {
                id: vid,
                kind: *kind,
                pos: [hp[0], 0.0, hp[1]],
                heading_deg: rng.gen_range(0.0..360.0),
                speed_mps: 0.0,
                target_pos: hp,
                home_pos: hp,
                assigned_aircraft_id: None,
                lift_height_m: 0.0,
                beacon_on: matches!(kind, GroundVehicleKind::BaggageTractor | GroundVehicleKind::DeIceTruck),
                active_spray: false,
                baggage_state: BaggageState::Patrolling,
                dropped_bag_pos: None,
                state_timer_s: rng.gen_range(4.0..18.0),
                patrol_idx: i % gates.len().max(1),
            });
            vid += 1;
        }

        // Airport Ramp Marshals & Passengers
        let mut pid = 1u32;
        for (i, g) in gates.iter().enumerate() {
            self.people.push(GroundPerson {
                id: pid,
                role: PersonRole::RampMarshal,
                pos: [g.pos[0] + 18.0, 0.0, g.pos[1] - 12.0],
                target: [g.pos[0] + 22.0, g.pos[1] + 12.0],
                heading_deg: g.heading_deg,
                walk_phase: i as f32 * 0.9,
                shirt_rgb: [0.95, 0.85, 0.10],
                active: true,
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
                    });
                    pid += 1;
                }
            }
        }

        // Berlin Tempelhof abandoned park joggers & kite flyers on the runway!
        if ap.icao == "EDDI" {
            for i in 0..8 {
                let rx = -650.0 + i as f32 * 180.0;
                let rz = if i % 2 == 0 { -80.0 } else { 120.0 };
                let role = if i % 3 == 0 {
                    PersonRole::KiteFlyer
                } else {
                    PersonRole::ParkJogger
                };
                self.people.push(GroundPerson {
                    id: pid,
                    role,
                    pos: [rx, 0.0, rz],
                    target: [rx + 180.0, rz + if i % 2 == 0 { 30.0 } else { -30.0 }],
                    heading_deg: 90.0,
                    walk_phase: i as f32,
                    shirt_rgb: [0.92, 0.32, 0.24],
                    active: true,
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
        let pushing_ac: Vec<&Aircraft> = aircraft
            .iter()
            .filter(|a| matches!(a.phase, FlightPhase::Pushback))
            .collect();
        let deicing_ac: Vec<&Aircraft> = aircraft
            .iter()
            .filter(|a| matches!(a.phase, FlightPhase::DeIcing))
            .collect();
        let emergency_ac: Option<&Aircraft> = aircraft
            .iter()
            .find(|a| a.emergency != crate::sim::aircraft::EmergencyKind::None && a.pos[1] < 60.0);

        for v in &mut self.vehicles {
            v.active_spray = false;
            match v.kind {
                GroundVehicleKind::PushbackTug => {
                    if let Some(ac) = pushing_ac.first() {
                        let rad = ac.heading_deg.to_radians();
                        let nose = [ac.pos[0] + rad.sin() * 19.0, ac.pos[2] - rad.cos() * 19.0];
                        v.target_pos = nose;
                        v.beacon_on = true;
                        drive_vehicle_towards(v, 9.5 * crew_speed_mult, dt);
                    } else {
                        v.target_pos = v.home_pos;
                        v.beacon_on = false;
                        drive_vehicle_towards(v, 7.0, dt);
                    }
                }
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
                    if emergency_active || emergency_ac.is_some() {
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
                GroundVehicleKind::BaggageTractor => {
                    match v.baggage_state {
                        BaggageState::Patrolling => {
                            if !gates.is_empty() {
                                let tgt = gates[v.patrol_idx % gates.len()].pos;
                                v.target_pos = [tgt[0] - 20.0, tgt[1] + 16.0];
                                drive_vehicle_towards(v, 9.0 * crew_speed_mult, dt);
                                if dist2d([v.pos[0], v.pos[2]], v.target_pos) < 8.0 {
                                    v.patrol_idx = (v.patrol_idx + 1) % gates.len();
                                }
                            }
                            v.state_timer_s -= dt;
                            if v.state_timer_s <= 0.0 {
                                if rng.gen_bool(0.38) {
                                    // Drop a suitcase behind the cart!
                                    let rad = v.heading_deg.to_radians();
                                    v.dropped_bag_pos = Some([
                                        v.pos[0] - rad.sin() * 9.5,
                                        0.35,
                                        v.pos[2] + rad.cos() * 9.5,
                                    ]);
                                    v.baggage_state = BaggageState::StoppedForDroppedBag;
                                    v.state_timer_s = 2.0;
                                    self.pending_bag_captions.push(
                                        "Ramp Baggage #2: Whoa, hold up! Suitcase bounced off the cart — hopping out to grab it!".to_string(),
                                    );
                                } else {
                                    v.state_timer_s = rng.gen_range(12.0..24.0);
                                }
                            }
                        }
                        BaggageState::StoppedForDroppedBag => {
                            v.speed_mps = 0.0;
                            v.state_timer_s -= dt;
                            if v.state_timer_s <= 0.0 {
                                v.baggage_state = BaggageState::WorkerRetrieving;
                                v.state_timer_s = 4.2;
                            }
                        }
                        BaggageState::WorkerRetrieving => {
                            v.speed_mps = 0.0;
                            v.state_timer_s -= dt;
                            if v.state_timer_s <= 0.0 {
                                v.dropped_bag_pos = None;
                                v.baggage_state = BaggageState::Patrolling;
                                v.state_timer_s = rng.gen_range(18.0..32.0);
                                self.bags_rescued_delta += 1;
                                self.pending_bag_captions.push(
                                    "Ramp Baggage #2: Dropped bag secured back on the cart! Rolling again.".to_string(),
                                );
                            }
                        }
                    }
                }
                GroundVehicleKind::FuelTruck
                | GroundVehicleKind::CargoLoader
                | GroundVehicleKind::ToiletTruck
                | GroundVehicleKind::StairTruck
                | GroundVehicleKind::PaxBus => {
                    if let Some(ac) = parked_ac.first() {
                        let offset = match v.kind {
                            GroundVehicleKind::FuelTruck => [-18.0, -14.0],
                            GroundVehicleKind::CargoLoader => [16.0, 14.0],
                            GroundVehicleKind::ToiletTruck => [-12.0, 22.0],
                            GroundVehicleKind::StairTruck => [-14.0, -4.0],
                            GroundVehicleKind::PaxBus => [-28.0, 6.0],
                            _ => [15.0, 15.0],
                        };
                        v.target_pos = [ac.pos[0] + offset[0], ac.pos[2] + offset[1]];
                        drive_vehicle_towards(v, 9.5 * crew_speed_mult, dt);
                        if matches!(v.kind, GroundVehicleKind::CargoLoader | GroundVehicleKind::StairTruck)
                            && dist2d([v.pos[0], v.pos[2]], v.target_pos) < 8.0
                        {
                            v.lift_height_m = (v.lift_height_m + 1.8 * dt).min(3.8);
                        }
                    } else {
                        v.lift_height_m = (v.lift_height_m - 2.0 * dt).max(0.0);
                        v.target_pos = v.home_pos;
                        drive_vehicle_towards(v, 7.5, dt);
                    }
                }
                GroundVehicleKind::AirportShuttle => {}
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
                        step_person(p, 2.2, dt, rng);
                    }
                }
                PersonRole::RampMarshal => {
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
                        p.target = [p.pos[0], if p.pos[2] >= 0.0 { 420.0 } else { -420.0 }];
                    }
                    step_person(p, speed, dt, rng);
                    if dist2d([p.pos[0], p.pos[2]], p.target) < 8.0 {
                        p.target = [
                            rng.gen_range(-850.0..850.0),
                            rng.gen_range(-160.0..180.0),
                        ];
                    }
                }
                PersonRole::BaggageHandler => {}
            }
        }
    }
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

fn step_person<R: Rng>(p: &mut GroundPerson, speed: f32, dt: f32, rng: &mut R) {
    let cur = [p.pos[0], p.pos[2]];
    let d = dist2d(cur, p.target);
    if d < 2.0 {
        p.target = [
            p.target[0] + rng.gen_range(-24.0..24.0),
            p.target[1] + rng.gen_range(-24.0..24.0),
        ];
        return;
    }
    let desired = heading_to(cur, p.target);
    p.heading_deg = lerp_angle_deg(p.heading_deg, desired, dt * 5.0);
    let rad = p.heading_deg.to_radians();
    p.pos[0] += rad.sin() * speed * dt;
    p.pos[2] -= rad.cos() * speed * dt;
    p.walk_phase += dt * speed * 2.8;
}
