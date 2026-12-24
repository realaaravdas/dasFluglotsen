pub mod aircraft;
pub mod cctv;
pub mod colleague;
pub mod colwork;
pub mod disasters;
pub mod drone;
pub mod environment;
pub mod ground;
pub mod player;
pub mod taxinet;
pub mod tower;
pub mod walk;

use crate::data::airports::{find_airport, AirportDef};
use crate::state::captions::CaptionCategory;
use crate::state::chat_engine::{ExchangeCtx, HoldShort, Instr};
use crate::state::gamify::Feat;
use crate::state::story::WeatherType;
use crate::state::upgrades::UpgradeId;
use crate::state::{GameMode, GameState, LogKind};
use aircraft::{
    dist2d, find_taxi_path, heading_to, lerp_angle_deg, nearest_node_id, spawn_aircraft,
    taxiway_label_between, Aircraft, EmergencyKind, FlightPhase,
};
use disasters::{ActiveDisaster, DisasterKind};
use environment::{shift_from_hour, visibility_for_weather, EnvironmentSim};
use glam::{Mat4, Vec3, Vec4};
use ground::{GroundOps, GroundVehicleKind};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use tower::{CutsceneKind, InteractableId, LightGunColor, TowerSim};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action")]
pub enum AtcCommand {
    ClearLand { aircraft_id: u32, runway_idx: Option<usize> },
    ClearTakeoff { aircraft_id: u32 },
    LineUpAndWait { aircraft_id: u32 },
    HoldShort { aircraft_id: u32 },
    TaxiToRunway { aircraft_id: u32, runway_idx: usize },
    TaxiToGate { aircraft_id: u32 },
    /// Player-chosen taxi route: consecutive taxiway-network nodes, optional hold-short node.
    TaxiRoute { aircraft_id: u32, nodes: Vec<String>, hold_short: Option<String> },
    CrossRunway { aircraft_id: u32 },
    ContinueTaxi { aircraft_id: u32 },
    GoAround { aircraft_id: u32 },
    SendToDeIce { aircraft_id: u32 },
    GrantEmergencyPriority { aircraft_id: u32 },
    /// Send the ARFF fire brigade (fire tenders + ambulance) to an aircraft, or to the newest crash site when `None`.
    DispatchArff { aircraft_id: Option<u32> },
    ShooRunwayPark { },
    /// Approach speed control for spacing: slow to final approach speed (`slow`) or cancel it.
    SpeedControl { aircraft_id: u32, slow: bool },
    /// A right-hand 360 on the approach for spacing (about a minute).
    Orbit { aircraft_id: u32 },
}

#[derive(Debug, Clone, Serialize)]
pub struct AircraftSnapshot {
    pub id: u32,
    pub callsign: String,
    pub radio_callsign: String,
    pub airline_name: String,
    pub aircraft_type: String,
    pub is_cargo: bool,
    pub phase: FlightPhase,
    pub x: f32,
    pub y_ft: i32,
    pub z: f32,
    pub heading_deg: i32,
    pub speed_kts: i32,
    pub runway_name: String,
    pub gate_id: String,
    pub current_taxiway: String,
    pub cleared_to_land: bool,
    pub cleared_for_takeoff: bool,
    pub cleared_line_up: bool,
    pub hold_short: bool,
    pub needs_deice: bool,
    pub deiced: bool,
    pub squawk: u16,
    pub emergency: EmergencyKind,
    pub screen_pos: Option<[f32; 2]>,
    pub dist_m: f32,
    pub needs_action: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiSnapshot {
    pub mode: GameMode,
    pub airport_icao: String,
    pub airport_name: String,
    pub airport_city: String,
    pub airport_country: String,
    pub famous_for: String,
    pub has_shuttle: bool,
    pub current_tower_name: String,
    pub tower_count: usize,
    pub current_tower_idx: usize,
    pub time_of_day_hours: f32,
    pub time_str: String,
    pub shift_period: crate::state::story::ShiftPeriod,
    pub shift_movements: u32,
    pub shift_target: Option<u32>,
    pub story_chapter: u8,
    pub story_title: Option<String>,
    pub story_completed: bool,
    pub story_ending_triggered: bool,
    pub weather: WeatherType,
    pub wind_dir_deg: i32,
    pub wind_speed_kts: i32,
    pub visibility_m: i32,
    pub atis_letter: String,
    pub altimeter_inhg: f32,
    pub rank: String,
    pub xp: u32,
    pub budget: u32,
    pub reputation: f32,
    pub alertness: f32,
    pub unlocked_airports: Vec<String>,
    pub upgrades: Vec<(UpgradeId, u8)>,
    pub focused_prompt: Option<String>,
    pub focused_id: Option<InteractableId>,
    pub computer_open: bool,
    pub computer_zoom: f32,
    /// Where the player's STARS monitor glass is on screen (normalised `[x0, y0, x1, y1]`, y down) while the
    /// computer is open; the workstation UI is drawn inside it (F-UI-03).
    pub computer_screen: Option<[f32; 4]>,
    pub seated_in_chair: bool,
    pub binoculars_zoom: bool,
    pub light_gun_label: String,
    pub cutscene: CutsceneKind,
    pub cutscene_progress: f32,
    pub cutscene_fade: f32,
    pub cutscene_shot_idx: u8,
    pub cutscene_shot_tag: String,
    pub cutscene_title: String,
    pub cutscene_subtitle: String,
    pub cutscene_elapsed_s: f32,
    pub cutscene_total_s: f32,
    pub cutscene_shot_count: u8,
    pub cutscene_shot_k: f32,
    pub cutscene_shot_time_s: f32,
    pub cutscene_shot_dur_s: f32,
    pub cutscene_cuts: Vec<f32>,
    pub cutscene_lower_third: Vec<String>,
    pub cutscene_title_card: bool,
    pub cutscene_end_card: bool,
    pub cutscene_shimmer: f32,
    pub active_disaster: Option<String>,
    pub active_captions: Vec<crate::state::captions::CaptionEntry>,
    pub caption_history: Vec<crate::state::captions::CaptionEntry>,
    pub aircraft: Vec<AircraftSnapshot>,
    pub runways: Vec<(usize, String, f32, [f32; 2], f32)>,
    pub total_landings: u32,
    pub total_takeoffs: u32,
    pub total_emergencies_handled: u32,
    pub total_bags_rescued: u32,
    pub swearing_enabled: bool,
    pub backend_name: String,
}

/// A crashed aircraft: burning wreck (fire + smoke) that the ARFF trucks respond to.
#[derive(Debug, Clone)]
pub struct CrashSite {
    pub id: u32,
    pub callsign: String,
    /// world x / z of the wreck
    pub pos: [f32; 2],
    pub heading_deg: f32,
    pub age_s: f32,
    pub length_m: f32,
    pub span_m: f32,
    pub ty: crate::data::airlines::AircraftType,
    /// 1 = fully ablaze .. 0 = fire out (only smoke / embers left); falls while ARFF tenders are on scene
    pub fire: f32,
    /// seconds an ARFF tender has been within reach of the wreck
    pub fought_s: f32,
}

/// Where the airport fire brigade has been sent.
#[derive(Debug, Clone)]
pub struct ArffJob {
    /// aircraft being attended (tracked as it moves); None = a fixed spot (crash site / runway standby)
    pub aircraft_id: Option<u32>,
    pub pos: [f32; 2],
    pub age_s: f32,
}

/// Reserve a minimum-fuel arrival starts with (seconds): a straight-in approach takes about 45 s, a go-around and a
/// second approach about 2 minutes more.
pub const LOW_FUEL_MIN_S: f32 = 95.0;
pub const LOW_FUEL_MAX_S: f32 = 125.0;

/// Wake-turbulence departure gap behind a heavy / super on the same runway, seconds (scaled by difficulty).
/// Arrival spacing: the runway is busy for about this long after a landing (rollout + vacate), so the next arrival
/// needs at least this gap at the threshold; more behind a heavy / super (wake).
pub const SPACING_S: f32 = 45.0;
pub const SPACING_HEAVY_S: f32 = 15.0;
pub const SPACING_SUPER_S: f32 = 25.0;
/// Departure slots (CTOT): the takeoff window opens this long before the slot time and closes this long after it.
pub const SLOT_EARLY_S: f32 = 30.0;
pub const SLOT_LATE_S: f32 = 60.0;

/// Duration of a 360 on the approach, and how far out it may start (it must not end up inside final).
pub const ORBIT_S: f32 = 60.0;
pub const ORBIT_MIN_DIST_M: f32 = 2600.0;

/// Spacing an arrival needs behind the one landing ahead of it (s): more behind a heavy or a super.
pub fn spacing_need(lead: crate::data::airlines::AircraftType, ty: crate::data::airlines::AircraftType) -> f32 {
    SPACING_S
        + if lead.is_super() && !ty.is_super() {
            SPACING_SUPER_S
        } else if lead.is_heavy() && !ty.is_heavy() {
            SPACING_HEAVY_S
        } else {
            0.0
        }
}

/// Crosswind limits (kt, dry runway) for light, normal and heavy aircraft; tailwind limits dry / wet.
pub const WIND_XW_LIGHT_KT: f32 = 15.0;
pub const WIND_XW_KT: f32 = 25.0;
pub const WIND_XW_HEAVY_KT: f32 = 28.0;
pub const WIND_TW_DRY_KT: f32 = 10.0;
pub const WIND_TW_WET_KT: f32 = 5.0;

/// Mean wind speed (kt) for a weather type.
pub fn wind_speed_for(w: WeatherType) -> f32 {
    match w {
        WeatherType::Thunderstorm => 26.0,
        WeatherType::WindShear => 20.0,
        WeatherType::Rain => 17.0,
        WeatherType::Snow => 14.0,
        _ => 9.0,
    }
}

/// The wind an airport is laid out for: the length-weighted mean heading of its runways (in the direction the sim
/// operates them), so the default wind is a headwind on the runways in use.
pub fn prevailing_wind_deg(ap: &AirportDef) -> f32 {
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    for r in ap.runways {
        let h = r.heading_deg.to_radians();
        sx += h.sin() * r.length_m;
        sy += h.cos() * r.length_m;
    }
    (sx.atan2(sy).to_degrees() + 360.0) % 360.0
}

pub const WAKE_HEAVY_S: f32 = 60.0;
pub const WAKE_SUPER_S: f32 = 90.0;

/// A heavy (or super) has just lifted off: lighter traffic departing the same runway must wait for the wake to decay.
#[derive(Debug, Clone)]
pub struct WakeGap {
    pub runway: usize,
    pub left_s: f32,
    pub total_s: f32,
    pub leader: String,
    /// left by an A380: everything except another super must wait
    pub super_: bool,
}

pub struct Simulation {
    pub crash_sites: Vec<CrashSite>,
    pub arff: Option<ArffJob>,
    pub state: GameState,
    pub aircraft: Vec<Aircraft>,
    pub ground: GroundOps,
    pub env: EnvironmentSim,
    pub tower: TowerSim,
    pub active_disaster: Option<ActiveDisaster>,
    pub next_ac_id: u32,
    pub incursion_cd: f32,
    /// wake-turbulence gaps on the runways (departures)
    pub wake: Vec<WakeGap>,
    pub drone_cd: f32,
    pub taxinet: taxinet::TaxiNet,
    pub relief: colleague::ReliefState,
    pub player: player::PlayerWorld,
    pub ground_conflict_cd: f32,
    pub spawn_timer_s: f32,
    /// Approach control is holding the next arrival back for spacing (the rush-hour spawn cap does not cut the wait short).
    pub spawn_hold: bool,
    pub disaster_timer_s: f32,
    pub weather_cycle_s: f32,
    pub rng: StdRng,
    pub backend_name: String,
}

impl Simulation {
    pub fn new() -> Self {
        let mut sim = Self {
            crash_sites: Vec::new(),
            arff: None,
            state: GameState::default(),
            aircraft: Vec::new(),
            ground: GroundOps::default(),
            env: EnvironmentSim::default(),
            tower: TowerSim::default(),
            active_disaster: None,
            next_ac_id: 1,
            incursion_cd: 0.0,
            wake: Vec::new(),
            drone_cd: 0.0,
            taxinet: taxinet::TaxiNet::default(),
            relief: colleague::ReliefState::default(),
            player: player::PlayerWorld::new(),
            ground_conflict_cd: 0.0,
            spawn_timer_s: 2.0,
            spawn_hold: false,
            disaster_timer_s: 55.0,
            weather_cycle_s: 95.0,
            rng: StdRng::seed_from_u64(42_1337),
            backend_name: "WebGPU".to_string(),
        };
        sim.rebuild_for_current_airport();
        sim
    }

    pub fn current_airport(&self) -> &'static AirportDef {
        find_airport(&self.state.current_airport)
            .unwrap_or_else(|| find_airport("KSFO").unwrap())
    }

    pub fn rebuild_for_current_airport(&mut self) {
        let ap = self.current_airport();
        self.taxinet = taxinet::TaxiNet::build(ap);
        self.aircraft.clear();
        self.active_disaster = None;
        self.ground.init_for_airport(ap, &mut self.rng);
        self.env.init_for_airport(ap);
        self.env.wx.snap(self.state.weather);
        self.tower = TowerSim::default();
        self.tower.sync_to_airport(ap, self.state.current_tower_idx);
        self.reset_player_for_airport();

        // Populate initial lively traffic: 1 Close Final + 1 Mid Approach + 1 Active Taxiing + 1 Takeoff Hold/Roll + 3 Parked Jets
        let mut used_gates: Vec<String> = Vec::new();
        let take_gate = |ap: &AirportDef, used: &mut Vec<String>| -> String {
            let g = crate::data::airports::usable_gates(ap, used);
            let id = g[(used.len() * 7 + 1) % g.len()].clone();
            used.push(id.clone());
            id
        };

        // 1. Short Final Approach + Active Midfield Landing Rollout right in front of the cab window!
        {
            let gid = take_gate(ap, &mut used_gates);
            // not the runway the rollout below is on: a short final right behind it would start with a spacing conflict
            let rw_idx = match ap.runways.len() {
                0 | 1 => 0,
                2 => 1,
                _ => 2,
            };
            let rw = &ap.runways[rw_idx % ap.runways.len()];
            let (a_pt, _) = ap.runway_endpoints(rw);
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, rw_idx, gid);
            let app_hdg = if rw.curved_approach { (rw.heading_deg - 47.0 + 360.0) % 360.0 } else { rw.heading_deg };
            let app_rad = app_hdg.to_radians();
            let dist_m = 680.0_f32;
            ac.phase = FlightPhase::FinalApproach;
            ac.heading_deg = app_hdg;
            ac.pos[0] = a_pt[0] - app_rad.sin() * dist_m;
            ac.pos[2] = a_pt[1] + app_rad.cos() * dist_m;
            ac.pos[1] = (dist_m * rw.steep_approach_deg.to_radians().tan()).max(62.0);
            ac.target_altitude_m = ac.pos[1];
            ac.speed_kts = ac.aircraft_type.approach_speed_kts() + 6.0;
            ac.cleared_to_land = true;
            self.next_ac_id += 1;
            self.aircraft.push(ac);
        }

        // 1b. Active Landing Rollout along Primary Runway Center right in front of the Tower! (not at a single-runway
        // airport, where the short final above is already using the runway)
        if ap.runways.len() > 1 {
            let gid = take_gate(ap, &mut used_gates);
            let rw = &ap.runways[0];
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, 0, gid);
            let rad = rw.heading_deg.to_radians();
            ac.phase = FlightPhase::LandingRollout;
            ac.heading_deg = rw.heading_deg;
            ac.pos = [rw.center[0] - rad.sin() * 260.0, 0.0, rw.center[1] + rad.cos() * 260.0];
            ac.speed_kts = 88.0;
            ac.gear_down = true;
            self.next_ac_id += 1;
            self.aircraft.push(ac);
        }

        // 2. Mid Inbound Approach, fed by approach control onto a runway with room for it (none: no mid arrival)
        {
            let gid = take_gate(ap, &mut used_gates);
            let rw_idx = 1 % ap.runways.len();
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, rw_idx, gid.clone());
            let all: Vec<usize> = (0..ap.runways.len()).collect();
            if let Some((r, _)) = self.arrival_eta_s(&ac).and_then(|eta| self.arrival_feed_runway(&all, eta, ac.aircraft_type)) {
                if r != rw_idx {
                    ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, r, gid);
                }
            }
            if self.spacing_issue(&ac).is_none() {
                self.next_ac_id += 1;
                self.aircraft.push(ac);
            }
        }

        // 3. Active Taxiing Departure moving along visible apron/taxiway toward Runway 0
        {
            let gid = take_gate(ap, &mut used_gates);
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, false, 0, gid.clone());
            let rw = &ap.runways[0];
            let route = find_taxi_path(ap, &gid, rw.node_a);
            if route.len() >= 2 {
                ac.phase = FlightPhase::TaxiToRunway;
                ac.taxi_route = route;
                ac.taxi_step = 1;
                ac.speed_kts = 16.0;
                ac.cleared_for_takeoff = false;
                ac.taxi_cleared = true;
                ac.pushback_cleared = true;
                if let Some(n1) = ap.taxi_nodes.iter().find(|n| n.id == ac.taxi_route[1]) {
                    ac.heading_deg = heading_to([ac.pos[0], ac.pos[2]], n1.pos);
                    ac.current_taxiway = taxiway_label_between(ap, &ac.taxi_route[0], n1.id).to_string();
                }
            }
            self.next_ac_id += 1;
            self.aircraft.push(ac);
        }

        // 4. Departure Holding Short / Ready on Runway 1 for Immediate Departure Action!
        if ap.runways.len() > 1 {
            let gid = take_gate(ap, &mut used_gates);
            let rw_idx = 1 % ap.runways.len();
            let rw = &ap.runways[rw_idx];
            let (a_pt, _) = ap.runway_endpoints(rw);
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, false, rw_idx, gid);
            let rad = rw.heading_deg.to_radians();
            ac.phase = FlightPhase::LineUpAndWait;
            ac.pos = [a_pt[0] + rad.sin() * 45.0, 0.0, a_pt[1] - rad.cos() * 45.0];
            ac.heading_deg = rw.heading_deg;
            ac.speed_kts = 0.0;
            ac.cleared_for_takeoff = false;
            self.next_ac_id += 1;
            self.aircraft.push(ac);
        }

        // 5..7. Parked Airliners at Gates around the Terminal Concourses
        for i in 0..3 {
            let gid = take_gate(ap, &mut used_gates);
            let rw = i % ap.runways.len();
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, false, rw, gid);
            ac.turnaround_timer_s = 10.0 + i as f32 * 8.0;
            if self.state.weather == WeatherType::Snow {
                ac.needs_deice = !ap.deice_nodes().next().is_none();
            }
            self.next_ac_id += 1;
            self.aircraft.push(ac);
        }
        self.spawn_timer_s = 6.0;
        self.wake.clear();
        // the wind starts close to what the runways are built for
        self.state.wind_dir_deg = (prevailing_wind_deg(ap) + self.rng.gen_range(-20.0..20.0) + 360.0) % 360.0;
        self.state.wind_speed_kts = wind_speed_for(self.state.weather);
    }

    /// Head- and crosswind components (kt) on runway `ri` in its operating direction: head > 0 is a headwind,
    /// < 0 a tailwind; cross is unsigned.
    pub fn runway_wind(&self, ri: usize) -> (f32, f32) {
        let ap = self.current_airport();
        let rw = &ap.runways[ri % ap.runways.len()];
        let a = (self.state.wind_dir_deg - rw.heading_deg).to_radians();
        let ws = self.state.wind_speed_kts;
        (ws * a.cos(), (ws * a.sin()).abs())
    }

    /// (crosswind, tailwind) limits in knots for an aircraft type in the current weather: wet runways cut the
    /// crosswind limit by 3 kt and the tailwind limit to 5 kt; snow (contaminated) cuts the crosswind limit by 7 kt.
    pub fn wind_limits(&self, ty: crate::data::airlines::AircraftType) -> (f32, f32) {
        use crate::data::airlines::AircraftType as T;
        let mut xw = if ty == T::C172 { WIND_XW_LIGHT_KT } else if ty.is_heavy() { WIND_XW_HEAVY_KT } else { WIND_XW_KT };
        let w = self.state.weather;
        let wet = matches!(w, WeatherType::Rain | WeatherType::Thunderstorm | WeatherType::Snow | WeatherType::WindShear);
        if w == WeatherType::Snow {
            xw -= 7.0;
        } else if wet {
            xw -= 3.0;
        }
        (xw, if wet { WIND_TW_WET_KT } else { WIND_TW_DRY_KT })
    }

    /// Why runway `ri` is outside this type's wind limits ("tailwind 7 kt"), or None.
    fn wind_excess(&self, ty: crate::data::airlines::AircraftType, ri: usize) -> Option<String> {
        let (head, cross) = self.runway_wind(ri);
        let (xl, tl) = self.wind_limits(ty);
        if -head > tl {
            Some(format!("tailwind {:.0} kt", -head))
        } else if cross > xl {
            Some(format!("crosswind {:.0} kt", cross))
        } else {
            None
        }
    }

    /// When runway `ri` is outside the aircraft's wind limits AND another open runway is within them: the reason and
    /// the best alternative (most headwind). None when the runway is fine, or when nothing better exists (the crew
    /// then accepts what it gets, so the wind can never lock an airport up).
    pub fn wind_runway_issue(&self, a: &Aircraft, ri: usize) -> Option<(String, usize)> {
        if self.state.mode == GameMode::Landing {
            return None;
        }
        let n = self.current_airport().runways.len();
        let ri = ri % n;
        let why = self.wind_excess(a.aircraft_type, ri)?;
        let fod = self.fod_runway();
        let best = (0..n)
            .filter(|&r| r != ri && Some(r) != fod && self.wind_excess(a.aircraft_type, r).is_none())
            .max_by(|&x, &y| self.runway_wind(x).0.total_cmp(&self.runway_wind(y).0))?;
        Some((why, best))
    }

    /// After a wind change: arrivals whose runway is now outside their limits ask for another one, and departures
    /// still at the gate are re-planned onto a runway inside their limits (pre-departure clearance, no call needed).
    fn wind_shift_calls(&mut self, w: &WeatherType) {
        if self.state.mode == GameMode::Landing {
            return;
        }
        let ap = self.current_airport();
        let mut calls = Vec::new();
        let mut replan = Vec::new();
        for a in &self.aircraft {
            if let Some((why, alt)) = self.wind_runway_issue(a, a.assigned_runway) {
                match a.phase {
                    FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround if !a.cleared_to_land => {
                        calls.push((a.radio_callsign.clone(), ap.runways[a.assigned_runway % ap.runways.len()].designator_a, why, ap.runways[alt].designator_a));
                    }
                    FlightPhase::AtGateTurnaround if !a.pushback_cleared => replan.push((a.id, alt)),
                    _ => {}
                }
            }
        }
        for (id, alt) in replan {
            if let Some(a) = self.aircraft.iter_mut().find(|a| a.id == id) {
                a.assigned_runway = alt;
            }
        }
        if !calls.is_empty() {
            self.state.log_event(LogKind::Warning, ap.icao, &format!("Wind shift ({w:?}, {:03}/{:.0}): {} arrival(s) need another runway", self.state.wind_dir_deg as i32, self.state.wind_speed_kts, calls.len()));
        }
        for (cs, rw, why, alt) in calls {
            self.state.push_paced_caption(&cs, "APPROACH", CaptionCategory::Radio, format!("{cs}: Tower, with the new wind runway {rw} is {why}, outside our limits — request runway {alt}."), 5.0, true, false);
        }
    }

    /// Seconds until an airborne arrival reaches its threshold (orbit time included); None for anything else.
    pub fn arrival_eta_s(&self, a: &Aircraft) -> Option<f32> {
        if !matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach) {
            return None;
        }
        let ap = self.current_airport();
        let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
        let (ta, _) = ap.runway_endpoints(rw);
        let d = aircraft::dist2d([a.pos[0], a.pos[2]], ta);
        let v = (a.speed_kts * 0.5144).max(30.0);
        let v_app = a.aircraft_type.approach_speed_kts() * 0.5144;
        // outside final the aircraft keeps its speed (or slows under speed control), inside 2.4 km it slows to Vapp
        let v_out = if a.speed_restrict { v_app + (v - v_app) * 0.3 } else { v };
        let fin = 2400.0f32.min(d);
        let eta = (d - fin) / v_out.max(30.0) + fin / ((v.min(v_out) + v_app) * 0.5).max(30.0);
        Some(eta + a.orbit_s)
    }

    /// Spacing conflict of an arrival with the one landing ahead of it on the same runway:
    /// (gap s, needed s, leader callsign) when the gap is too small. A landing still rolling out counts as the leader.
    pub fn spacing_issue(&self, a: &Aircraft) -> Option<(f32, f32, String)> {
        if self.state.mode == GameMode::Landing {
            return None;
        }
        let eta = self.arrival_eta_s(a)?;
        let n = self.current_airport().runways.len();
        let rw = a.assigned_runway % n;
        let mut best: Option<(f32, &Aircraft)> = None;
        for b in &self.aircraft {
            if b.id == a.id || b.assigned_runway % n != rw {
                continue;
            }
            let be = match b.phase {
                FlightPhase::LandingRollout => 0.0,
                _ => match self.arrival_eta_s(b) {
                    Some(e) => e,
                    None => continue,
                },
            };
            // only the aircraft immediately ahead
            if be <= eta && best.map(|(e, _)| be > e).unwrap_or(true) {
                best = Some((be, b));
            }
        }
        let (be, lead) = best?;
        let gap = eta - be;
        let need = spacing_need(lead.aircraft_type, a.aircraft_type);
        (gap < need).then(|| (gap, need, lead.radio_callsign.clone()))
    }

    /// Approach control's feed: (runway, gap − needed spacing in s) for a new arrival with this ETA and type, on the
    /// candidate runway with the most room behind the last arrival already on it.
    fn arrival_feed_runway(&self, cands: &[usize], eta: f32, ty: crate::data::airlines::AircraftType) -> Option<(usize, f32)> {
        let n = self.current_airport().runways.len();
        let mut best: Option<(usize, f32)> = None;
        for &r in cands {
            let mut slack = f32::INFINITY;
            for b in self.aircraft.iter().filter(|b| b.assigned_runway % n == r) {
                let be = match b.phase {
                    FlightPhase::LandingRollout => 0.0,
                    _ => match self.arrival_eta_s(b) {
                        Some(e) => e,
                        None => continue,
                    },
                };
                slack = slack.min(eta - be - spacing_need(b.aircraft_type, ty));
            }
            if best.map(|(_, s)| slack > s).unwrap_or(true) {
                best = Some((r, slack));
            }
        }
        best
    }

    /// Refresh every arrival's spacing conflict; warn once when one appears.
    fn update_spacing(&mut self) {
        let found: Vec<(u32, Option<(f32, f32, String)>)> = self.aircraft.iter().map(|a| (a.id, self.spacing_issue(a))).collect();
        let ap = self.current_airport();
        let mut warn = Vec::new();
        for (id, sp) in found {
            if let Some(a) = self.aircraft.iter_mut().find(|a| a.id == id) {
                match &sp {
                    Some((gap, need, lead)) if !a.spacing_warned => {
                        a.spacing_warned = true;
                        warn.push((a.radio_callsign.clone(), ap.runways[a.assigned_runway % ap.runways.len()].designator_a, *gap, *need, lead.clone()));
                    }
                    None => a.spacing_warned = false,
                    _ => {}
                }
                a.spacing = sp;
            }
        }
        for (cs, rw, gap, need, lead) in warn {
            self.state.log_event(
                LogKind::Warning,
                &cs,
                format!("Spacing: {cs} is {:.0} s behind {lead} for runway {rw}, needs {:.0} s. Reduce its speed or give it a 360, or it will have to go around.", gap.max(0.0), need),
            );
        }
    }

    /// Dev / screenshot helper (`DFL_SPACING`): clear the traffic and put two arrivals 300 m apart on the approach to
    /// runway 0; returns the trailing arrival's id.
    pub fn dev_spacing_demo(&mut self) -> u32 {
        let ap = self.current_airport();
        self.aircraft.clear();
        self.state.wind_dir_deg = ap.runways[0].heading_deg;
        let r = &ap.runways[0];
        let (a, _) = ap.runway_endpoints(r);
        let h = r.heading_deg.to_radians();
        let mut last = 0;
        for (k, dist) in [3000.0f32, 3300.0].into_iter().enumerate() {
            let gate = crate::data::airports::usable_gates(ap, &[])[k * 3].clone();
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, 0, gate);
            self.next_ac_id += 1;
            ac.aircraft_type = crate::data::airlines::AircraftType::A320;
            ac.pos = [a[0] - h.sin() * dist, dist * r.steep_approach_deg.to_radians().tan(), a[1] + h.cos() * dist];
            ac.heading_deg = r.heading_deg;
            ac.speed_kts = ac.aircraft_type.approach_speed_kts() + 35.0;
            ac.fuel_s = None;
            last = ac.id;
            self.aircraft.push(ac);
        }
        self.spawn_timer_s = 1e9;
        self.update_spacing();
        last
    }

    /// Dev knob (`DFL_SLOT=1`): two departures holding short of runway 0 beside its threshold, one whose slot window
    /// opens in 2:00 and one inside its window; returns the id of the one inside its window (for the clearance bar).
    pub fn dev_slot_demo(&mut self) -> u32 {
        let ap = self.current_airport();
        self.aircraft.clear();
        self.state.wind_dir_deg = ap.runways[0].heading_deg;
        let r = &ap.runways[0];
        let (a, _) = ap.runway_endpoints(r);
        let h = r.heading_deg.to_radians();
        let (dir, side) = ([h.sin(), -h.cos()], [h.cos(), h.sin()]);
        let mut last = 0;
        for (k, ctot) in [150.0f32, 25.0].into_iter().enumerate() {
            let gate = crate::data::airports::usable_gates(ap, &[])[k * 3].clone();
            let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, false, 0, gate);
            self.next_ac_id += 1;
            ac.aircraft_type = crate::data::airlines::AircraftType::A320;
            let along = 60.0 + 70.0 * k as f32;
            ac.pos = [a[0] + dir[0] * along + side[0] * (r.width_m * 0.5 + 75.0), 0.0, a[1] + dir[1] * along + side[1] * (r.width_m * 0.5 + 75.0)];
            ac.heading_deg = (r.heading_deg + 270.0) % 360.0;
            ac.assigned_runway = 0;
            ac.phase = FlightPhase::HoldShort;
            ac.speed_kts = 0.0;
            ac.ctot_s = Some(ctot);
            last = ac.id;
            self.aircraft.push(ac);
        }
        self.spawn_timer_s = 1e9;
        last
    }

    /// The runway this aircraft should land on in the current wind: its assigned one, or the best alternative.
    pub fn wind_runway(&self, a: &Aircraft) -> usize {
        self.wind_runway_issue(a, a.assigned_runway).map(|(_, b)| b).unwrap_or(a.assigned_runway % self.current_airport().runways.len())
    }

    /// Seconds (and the leader's callsign) this aircraft still has to wait before departing behind a heavy / super's
    /// wake on its runway; None when it is free to go or not affected (a heavy behind a heavy is fine).
    pub fn wake_wait(&self, a: &Aircraft) -> Option<(f32, String)> {
        let ty = a.aircraft_type;
        self.wake
            .iter()
            .filter(|g| g.runway == a.assigned_runway && g.left_s > 0.0 && g.leader != a.radio_callsign)
            .filter(|g| if g.super_ { !ty.is_super() } else { !ty.is_heavy() })
            .map(|g| (g.left_s, g.leader.clone()))
            .fold(None, |acc: Option<(f32, String)>, g| match acc {
                Some(a) if a.0 >= g.0 => Some(a),
                _ => Some(g),
            })
    }

    /// Wipe the career (profile, story progress, log, stats) and begin chapter 1 with the entry cinematic.
    /// Difficulty is a setting, not progress, so it is kept.
    pub fn new_game(&mut self) {
        let diff = self.state.difficulty;
        let swear = self.state.profile.swearing_enabled;
        self.state = GameState::default();
        self.state.difficulty = diff;
        self.state.profile.swearing_enabled = swear;
        self.state.chat_engine.swearing_enabled = swear;
        self.relief = colleague::ReliefState::default();
        self.next_ac_id = 1;
        self.incursion_cd = 0.0;
        self.drone_cd = 0.0;
        self.ground_conflict_cd = 0.0;
        self.spawn_timer_s = 2.0;
        self.disaster_timer_s = 55.0;
        self.weather_cycle_s = 95.0;
        self.player = player::PlayerWorld::new();
        self.start_story();
    }

    pub fn start_story(&mut self) {
        let ch = self.state.profile.story_chapter.max(1);
        self.state.start_story_chapter(ch);
        self.rebuild_for_current_airport();
        self.brief_player();
        if !self.state.first_tower_entry_seen {
            self.state.first_tower_entry_seen = true;
            self.tower.start_tower_entry_cutscene();
        }
    }

    /// Reset the shift log and tell the player what the job actually is.
    fn brief_player(&mut self) {
        self.state.log.clear();
        self.state.stats = Default::default();
        self.state.reset_gamify();
        let ap = self.current_airport();
        self.state.log_event(LogKind::Info, "", format!("Shift started at {} — you are the tower.", ap.icao));
        self.state.log_event(LogKind::Info, "", "Nothing moves without you: clear arrivals to land, approve taxi & pushback, line up and clear departures.");
        self.state.log_event(LogKind::Info, "", "Open the ATC computer [Tab] → STARS Radar / Flight Strips to answer pilots. Ignored aircraft cost reputation.");
        self.state.push_paced_caption(
            "Watch Commander",
            "BRIEFING",
            CaptionCategory::System,
            "Your shift: answer every pilot call. Press [Tab] for the ATC computer — clear landings, taxi, pushback and takeoffs. Aircraft will not move on their own.".to_string(),
            9.0,
            false,
            false,
        );
    }

    pub fn toggle_swearing(&mut self) -> bool {
        let next = !self.state.profile.swearing_enabled;
        self.state.profile.swearing_enabled = next;
        self.state.chat_engine.swearing_enabled = next;
        self.state.push_caption(
            "ATC Settings",
            if next { "SWEAR ON" } else { "CLEAN" },
            CaptionCategory::System,
            if next {
                "Swearing: ON — pilots, ramp crew & cab staff will swear when things go bad."
            } else {
                "Swearing: OFF — strict clean ICAO radio phraseology enabled."
            },
            3.5,
        );
        next
    }

    pub fn start_freeform(&mut self, icao: &str, hour: Option<f32>, weather: Option<WeatherType>) {
        self.state.start_freeform(icao, hour, weather);
        self.rebuild_for_current_airport();
        self.brief_player();
        if !self.state.first_tower_entry_seen {
            self.state.first_tower_entry_seen = true;
            self.tower.start_tower_entry_cutscene();
        }
    }

    pub fn interact_focused(&mut self) {
        if self.tower.drone.active {
            return; // flying the drone: the cab is out of reach
        }
        if self.world_interact() {
            return;
        }
        if let Some(id) = self.tower.focused_interactable {
            self.interact_with(id);
        }
    }

    pub fn interact_with(&mut self, id: InteractableId) {
        let ap = self.current_airport();
        match id {
            InteractableId::AtcComputer => {
                if !self.try_open_computer() {
                    return;
                }
                if self.tower.computer_open {
                    self.state.push_caption(
                        "ATC Console",
                        "YOSEMITE",
                        CaptionCategory::System,
                        "Opened STARS+ / ASDE-X Workstation.",
                        2.8,
                    );
                }
            }
            InteractableId::OfficeChair => {
                self.tower.seated_in_chair = !self.tower.seated_in_chair;
                self.tower.chair_spin_deg = 0.0;
                {
                    // sit exactly where the chair model is (not 1.2 m behind it); stand back up at the usual spot
                    let ap = self.current_airport();
                    let tw = &ap.towers[self.state.current_tower_idx % ap.towers.len()];
                    let edge_r = (tw.cab_radius_m * 0.84).max(4.4);
                    self.tower.player_local_pos[2] = if self.tower.seated_in_chair { -(edge_r - 1.15) + 0.1 } else { -(edge_r - 2.35) };
                    self.tower.player_local_pos[0] = 0.0;
                }
                self.state.push_caption(
                    "Tower Cab",
                    "CHAIR",
                    CaptionCategory::System,
                    if self.tower.seated_in_chair {
                        "Seated in ergonomic controller chair (use A/D to spin!)."
                    } else {
                        "Stood up from controller chair."
                    },
                    3.0,
                );
            }
            InteractableId::CoffeeMachine => {
                self.tower.coffee_brewing_s = 3.2;
                self.state.game_feat(Feat::Coffee);
                self.player.push_audio(player::AudioEvent::Espresso);
                let boost = 24.0 + f32::from(self.state.profile.upgrade_level(UpgradeId::EspressoBar)) * 12.0;
                self.state.profile.alertness = (self.state.profile.alertness + boost).min(100.0);
                self.state.push_caption(
                    "Espresso Bar",
                    "COFFEE",
                    CaptionCategory::System,
                    format!("Brewed double espresso! Alertness restored to {:.0}%.", self.state.profile.alertness),
                    3.5,
                );
            }
            InteractableId::Binoculars => {
                self.tower.binoculars_zoom = !self.tower.binoculars_zoom;
                if self.tower.binoculars_zoom {
                    self.state.game_feat(Feat::Binoculars);
                }
                self.state.push_caption(
                    "Optics",
                    "BINOCS",
                    CaptionCategory::System,
                    if self.tower.binoculars_zoom {
                        "Binoculars raised (3.5x visual spotting)."
                    } else {
                        "Binoculars lowered."
                    },
                    2.5,
                );
            }
            InteractableId::LightGun => {
                self.tower.light_gun_flash_s = 1.6;
                self.state.game_feat(Feat::LightGun);
                let cur = self.tower.light_gun_color;
                self.tower.light_gun_color = cur.next();
                // If any NORDO aircraft is waiting, Green Light Gun clears it!
                let mut cleared_callsign = None;
                for ac in &mut self.aircraft {
                    if ac.emergency == EmergencyKind::RadioBlackout {
                        if cur == LightGunColor::Green {
                            if matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach) {
                                ac.cleared_to_land = true;
                            } else {
                                ac.cleared_for_takeoff = true;
                            }
                            ac.emergency = EmergencyKind::None;
                            cleared_callsign = Some(ac.radio_callsign.clone());
                            break;
                        }
                    }
                }
                if let Some(cs) = cleared_callsign {
                    self.state.profile.total_emergencies_handled += 1;
                    self.resolve_disaster(DisasterKind::RadioBlackout);
                    self.state.push_caption(
                        &cs,
                        "LIGHT GUN",
                        CaptionCategory::Radio,
                        format!("{} — {} acknowledged STEADY GREEN signal via wing-rock!", cur.label(), cs),
                        6.0,
                    );
                } else {
                    self.state.push_caption(
                        "Signal Light Gun",
                        "OPTICAL",
                        CaptionCategory::System,
                        format!("Flashed {} — switched next color to {:?}.", cur.label(), self.tower.light_gun_color),
                        4.0,
                    );
                }
            }
            InteractableId::WindowBlinds => {
                self.tower.blinds_tint = if self.tower.blinds_tint > 0.4 {
                    0.08
                } else {
                    self.tower.blinds_tint + 0.18
                };
                self.state.push_caption(
                    "Cab Glare Blinds",
                    "BLINDS",
                    CaptionCategory::System,
                    format!("Adjusted solar cab tint to {:.0}%.", self.tower.blinds_tint * 100.0),
                    2.5,
                );
            }
            InteractableId::EmergencyAlarm => {
                self.tower.alarm_flash_s = 5.0;
                // Physically dispatch ARFF fire trucks & ambulances in 3D toward emergency aircraft or active runway!
                let em_ac = self.aircraft.iter().find(|a| a.emergency != EmergencyKind::None).map(|a| (a.id, [a.pos[0], a.pos[2]]));
                if let Some((id, p)) = em_ac {
                    // the crash alarm is the cab's hard-wired fire-brigade call
                    self.arff = Some(ArffJob { aircraft_id: Some(id), pos: p, age_s: 0.0 });
                }
                let em_target = em_ac.map(|(_, p)| p).or_else(|| ap.runways.first().map(|r| r.center));
                if let Some(target_xz) = em_target {
                    for v in &mut self.ground.vehicles {
                        if matches!(v.kind, GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance) {
                            v.target_pos = target_xz;
                            v.beacon_on = true;
                            v.speed_mps = 24.0;
                        }
                    }
                }
                if let Some(d) = &self.active_disaster {
                    if d.kind == DisasterKind::TowerPowerOutage {
                        self.resolve_disaster(DisasterKind::TowerPowerOutage);
                        self.state.profile.total_emergencies_handled += 1;
                        self.state.push_caption(
                            "Facilities",
                            "BACKUP GEN",
                            CaptionCategory::Emergency,
                            "Backup diesel generators online! Tower lighting & radar fully restored.",
                            5.5,
                        );
                        return;
                    }
                }
                self.state.push_caption(
                    "ARFF Station",
                    "ALARM",
                    CaptionCategory::Emergency,
                    "Crash alarm sounded — ARFF fire tenders & ambulances rolling on alert!",
                    5.0,
                );
            }
            InteractableId::WallClock => {
                let h = self.state.time_of_day_hours as u32 % 24;
                let m = ((self.state.time_of_day_hours.fract()) * 60.0) as u32;
                self.state.push_caption(
                    "Zulu Clock",
                    "TIME",
                    CaptionCategory::System,
                    format!("Local Time {:02}:{:02} | {:?} Shift | {} movements logged.", h, m, self.state.shift_period, self.state.shift_movements),
                    4.0,
                );
            }
            InteractableId::DonutBox => {
                if self.tower.donuts_remaining > 0 {
                    self.tower.donuts_remaining -= 1;
                    self.state.profile.alertness = (self.state.profile.alertness + 8.0).min(100.0);
                    self.state.push_caption(
                        "Break Counter",
                        "DONUT",
                        CaptionCategory::Colleague,
                        format!("Enjoyed a glazed donut! ({} left in the pink box.)", self.tower.donuts_remaining),
                        3.5,
                    );
                } else {
                    self.tower.donuts_remaining = 6;
                    self.state.push_caption(
                        "Marcus",
                        "LOCAL",
                        CaptionCategory::Colleague,
                        "Box was empty — ordered a fresh half-dozen from the terminal bakery!",
                        3.5,
                    );
                }
            }
            InteractableId::StickyNotes => {
                self.state.push_caption(
                    "Sticky Note",
                    ap.icao,
                    CaptionCategory::System,
                    format!("Reminder for {}: {}", ap.icao, ap.famous_for),
                    5.5,
                );
            }
            InteractableId::ShuttleCall => {
                self.call_shuttle();
            }
            InteractableId::Stairwell => {
                self.tower.stair_menu_open = true;
                self.tower.computer_open = false;
                self.tower.seated_in_chair = false;
            }
            InteractableId::SecurityPc => {
                self.state.game_feat(Feat::Cctv);
                self.tower.cctv_open = true;
                self.tower.computer_open = false;
            }
        }
    }

    pub fn call_shuttle(&mut self) {
        let ap = self.current_airport();
        if ap.towers.len() <= 1 {
            self.state.push_caption(
                "Shuttle Dispatch",
                ap.icao,
                CaptionCategory::System,
                "This airport operates from a single central tower.",
                3.5,
            );
            return;
        }
        let next_idx = (self.state.current_tower_idx + 1) % ap.towers.len();
        let target_name = ap.towers[next_idx].name;
        self.tower
            .start_shuttle_cutscene(ap, self.state.current_tower_idx, next_idx);
        let speed_boost = self.state.profile.upgrade_level(UpgradeId::HighSpeedShuttle);
        if speed_boost > 0 {
            self.tower.cutscene_duration *= 0.5;
        }
        self.state.push_caption(
            "Airside Shuttle",
            "TRANSFER",
            CaptionCategory::System,
            format!("Taking the airside shuttle across the apron to {}!", target_name),
            5.5,
        );
    }

    pub fn trigger_disaster(&mut self, kind: DisasterKind) {
        let ap = self.current_airport();
        let mut target_id = None;
        match kind {
            DisasterKind::EngineFire | DisasterKind::GearMalfunction | DisasterKind::MedicalEmergency | DisasterKind::RadioBlackout => {
                if let Some(ac) = self.aircraft.iter_mut().find(|a| {
                    matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::TaxiToRunway)
                }) {
                    ac.emergency = match kind {
                        DisasterKind::EngineFire => EmergencyKind::EngineFire,
                        DisasterKind::GearMalfunction => EmergencyKind::GearMalfunction,
                        DisasterKind::MedicalEmergency => EmergencyKind::MedicalEmergency,
                        DisasterKind::RadioBlackout => EmergencyKind::RadioBlackout,
                        _ => EmergencyKind::None,
                    };
                    ac.squawk = if kind == DisasterKind::RadioBlackout { 7600 } else { 7700 };
                    target_id = Some(ac.id);
                    let key = match kind {
                        DisasterKind::EngineFire => "ENGINE_FIRE",
                        DisasterKind::GearMalfunction => "GEAR",
                        DisasterKind::MedicalEmergency => "MEDICAL",
                        _ => "NORDO",
                    };
                    let rw_des = ap.runways[ac.assigned_runway % ap.runways.len()].designator_a;
                    let cs = ac.radio_callsign.clone();
                    let msg = self.state.chat_engine.gen_emergency_callout(&mut self.rng, key, &cs, rw_des);
                    self.state.push_paced_caption(&cs, "MAYDAY", CaptionCategory::Emergency, msg, 8.0, true, false);
                }
            }
            DisasterKind::DroppedBagRunway => {
                let rw = &ap.runways[0];
                let pos = [rw.center[0] + 40.0, 0.4, rw.center[1]];
                self.active_disaster = Some(ActiveDisaster {
                    kind,
                    target_aircraft_id: None,
                    runway_fod_pos: Some(pos),
                    remaining_s: 28.0,
                    resolved: false,
                });
                let msg = self.state.chat_engine.gen_emergency_callout(&mut self.rng, "FOD", "Ops Patrol", rw.name);
                self.state.push_caption(
                    "Ops Patrol",
                    "RUNWAY FOD",
                    CaptionCategory::Emergency,
                    msg,
                    7.5,
                );
                return;
            }
            DisasterKind::TowerPowerOutage => {
                let msg = self.state.chat_engine.gen_emergency_callout(&mut self.rng, "POWER", "Tower", ap.runways[0].designator_a);
                self.state.push_caption(
                    "Tower Facilities",
                    "POWER OUT",
                    CaptionCategory::Emergency,
                    msg,
                    8.0,
                );
            }
            DisasterKind::Microburst => {
                self.state.weather = WeatherType::WindShear;
                self.state.wind_speed_kts = 34.0;
                self.wind_shift_calls(&WeatherType::WindShear);
                let msg = self.state.chat_engine.gen_emergency_callout(&mut self.rng, "MICROBURST", "ATIS", ap.runways[0].designator_a);
                self.state.push_caption(
                    "ATIS Weather",
                    "WINDSHEAR",
                    CaptionCategory::Emergency,
                    msg,
                    7.5,
                );
            }
        }
        self.active_disaster = Some(ActiveDisaster {
            kind,
            target_aircraft_id: target_id,
            runway_fod_pos: None,
            remaining_s: 36.0,
            resolved: false,
        });
    }

    /// An unresolved engine fire ends in a crash; wreck sites burn until the ARFF tenders put them out.
    fn step_crashes(&mut self, dt: f32) {
        // debug: DFL_CRASH=1 crashes the first aircraft that is on the ground (for screenshots)
        if self.crash_sites.is_empty() && std::env::var("DFL_CRASH").is_ok() {
            let n: usize = std::env::var("DFL_CRASH").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
            // prefer an aircraft out on the airfield (open ground around it) over one parked at a gate
            let on_field = self.aircraft.iter().position(|a| matches!(a.phase, FlightPhase::TaxiToRunway | FlightPhase::HoldShort | FlightPhase::LineUpAndWait | FlightPhase::TaxiToDeIce));
            let mut ids: Vec<u32> = self.aircraft.iter().map(|a| a.id).collect();
            ids.sort();
            let pick = on_field.or_else(|| ids.get(n).and_then(|id| self.aircraft.iter().position(|a| a.id == *id)));
            if let Some(i) = pick {
                self.crash_aircraft(i);
            }
        }
        let mut crash_idx = None;
        for (i, ac) in self.aircraft.iter_mut().enumerate() {
            if ac.emergency == EmergencyKind::EngineFire && ac.pos[1] > 1.0 {
                let before = ac.emergency_s;
                ac.emergency_s += dt;
                if before < 110.0 && ac.emergency_s >= 110.0 {
                    let cs = ac.radio_callsign.clone();
                    self.state.push_caption(&cs, "MAYDAY", CaptionCategory::Emergency, "The fire is spreading — we need to land NOW!".to_string(), 6.0);
                }
                if ac.emergency_s > 170.0 && crash_idx.is_none() {
                    crash_idx = Some(i);
                }
            } else if ac.emergency != EmergencyKind::EngineFire {
                ac.emergency_s = 0.0;
            }
        }
        if let Some(i) = crash_idx {
            self.crash_aircraft(i);
        }
        self.step_ground_emergencies(dt);
        // wreck sites: fire burns until tenders arrive, then dies down
        let trucks: Vec<[f32; 2]> = self
            .ground
            .vehicles
            .iter()
            .filter(|v| matches!(v.kind, GroundVehicleKind::FireTruck))
            .map(|v| [v.pos[0], v.pos[2]])
            .collect();
        for c in &mut self.crash_sites {
            c.age_s += dt;
            let near = trucks.iter().any(|t| dist2d(*t, c.pos) < 80.0);
            if near {
                c.fought_s += dt;
                c.fire = (c.fire - dt / 50.0).max(0.0);
            }
        }
        // smouldering wrecks are cleared away after a while
        self.crash_sites.retain(|c| c.age_s < 1200.0 && !(c.fire <= 0.0 && c.fought_s > 140.0));
    }

    /// Fire / medical emergencies on the ground: the aircraft waits for the emergency services; a fire tender (engine fire) or
    /// the ambulance (medical) working at it for 12 s resolves the emergency. Left alone for 150 s, a burning aircraft is
    /// evacuated down the slides (reputation -10, incident).
    fn step_ground_emergencies(&mut self, dt: f32) {
        // the brigade's target follows the aircraft it attends; a job ends once nothing needs it any more
        if let Some(job) = &mut self.arff {
            job.age_s += dt;
            if let Some(id) = job.aircraft_id {
                match self.aircraft.iter().find(|a| a.id == id) {
                    Some(a) if a.emergency != EmergencyKind::None => job.pos = [a.pos[0], a.pos[2]],
                    _ => {
                        if job.age_s > 5.0 {
                            self.arff = None;
                        }
                    }
                }
            } else if self.crash_sites.iter().all(|c| c.fire <= 0.0) && job.age_s > 5.0 {
                self.arff = None;
            }
        }
        let units: Vec<(GroundVehicleKind, [f32; 2])> = self
            .ground
            .vehicles
            .iter()
            .filter(|v| matches!(v.kind, GroundVehicleKind::FireTruck | GroundVehicleKind::Ambulance))
            .map(|v| (v.kind, [v.pos[0], v.pos[2]]))
            .collect();
        let mut resolved: Vec<(String, EmergencyKind)> = Vec::new();
        let mut evacuated: Vec<String> = Vec::new();
        for ac in &mut self.aircraft {
            if !matches!(ac.emergency, EmergencyKind::EngineFire | EmergencyKind::MedicalEmergency) || ac.pos[1] > 1.0 || ac.phase == FlightPhase::LandingRollout {
                ac.ground_emg_s = 0.0;
                ac.arff_s = 0.0;
                continue;
            }
            ac.ground_emg_s += dt;
            let need = if ac.emergency == EmergencyKind::EngineFire { GroundVehicleKind::FireTruck } else { GroundVehicleKind::Ambulance };
            let reach = ac.aircraft_type.length_m() * 0.5 + 45.0;
            let working = units.iter().any(|(k, p)| *k == need && dist2d(*p, [ac.pos[0], ac.pos[2]]) < reach);
            if working {
                ac.arff_s += dt;
            }
            if ac.arff_s > 12.0 {
                resolved.push((ac.radio_callsign.clone(), ac.emergency));
                ac.emergency = EmergencyKind::None;
                ac.squawk = 1200 + (ac.id % 7) as u16;
                ac.hold_msg.clear();
                ac.ground_emg_s = 0.0;
                ac.arff_s = 0.0;
            } else if ac.emergency == EmergencyKind::EngineFire && ac.ground_emg_s > 150.0 {
                evacuated.push(ac.radio_callsign.clone());
                ac.emergency = EmergencyKind::None;
                ac.hold_msg.clear();
                ac.ground_emg_s = 0.0;
            }
        }
        for (cs, k) in resolved {
            self.state.profile.total_emergencies_handled += 1;
            self.state.profile.reputation = (self.state.profile.reputation + 2.0).min(100.0);
            self.active_disaster = None;
            let msg = if k == EmergencyKind::EngineFire {
                format!("ARFF: fire on {} is out, engine cooled and secured. Crew can continue.", cs)
            } else {
                format!("Paramedics have the patient from {} — on the way to hospital. Aircraft free to continue.", cs)
            };
            self.state.log_event(LogKind::Score, &cs, "Emergency resolved by the emergency services (+2 reputation)");
            self.state.push_caption("ARFF Station", "RESOLVED", CaptionCategory::Emergency, msg, 6.0);
        }
        for cs in evacuated {
            self.state.stats.incidents += 1;
            self.state.lose_reputation(10.0);
            self.active_disaster = None;
            self.state.log_event(LogKind::Incident, &cs, "No fire services arrived — crew evacuated the burning aircraft down the slides (-10 reputation)");
            self.state.push_caption(&cs, "EVACUATE", CaptionCategory::Emergency, "No fire trucks! Evacuate, evacuate — everybody out via the slides!".to_string(), 7.0);
        }
    }

    /// Remove aircraft `i` from the sky / ground and leave a burning wreck.
    fn crash_aircraft(&mut self, i: usize) {
        let ac = self.aircraft.remove(i);
        let rad = ac.heading_deg.to_radians();
        // an airborne aircraft hits the ground a few hundred metres on, on a shallow descent
        let run = if ac.pos[1] > 1.0 { (ac.pos[1] / 0.12).min(1200.0) } else { 0.0 };
        let pos = [ac.pos[0] + rad.sin() * run, ac.pos[2] - rad.cos() * run];
        let cs = ac.radio_callsign.clone();
        self.crash_sites.push(CrashSite {
            id: ac.id,
            callsign: cs.clone(),
            pos,
            heading_deg: ac.heading_deg,
            age_s: 0.0,
            length_m: ac.aircraft_type.length_m(),
            span_m: ac.aircraft_type.wingspan_m(),
            ty: ac.aircraft_type,
            fire: 1.0,
            fought_s: 0.0,
        });
        if let Some(d) = &self.active_disaster {
            if d.target_aircraft_id == Some(ac.id) {
                self.active_disaster = None;
            }
        }
        if std::env::var("DFL_CRASH").is_ok() {
            eprintln!("CRASH {} at x={:.1} z={:.1} hdg={:.0}", cs, pos[0], pos[1], ac.heading_deg);
        }
        self.state.stats.incidents += 1;
        self.state.lose_reputation(25.0);
        self.state.log_event(LogKind::Incident, &cs, "AIRCRAFT ACCIDENT — crashed after an unresolved engine fire. ARFF responding. Reputation -25.");
        self.state.push_caption(&cs, "CRASH", CaptionCategory::Emergency, "Aircraft down! Crash alarm — all ARFF tenders and ambulances respond!".to_string(), 8.0);
        self.tower.alarm_flash_s = 8.0;
    }

    fn resolve_disaster(&mut self, kind: DisasterKind) {
        if let Some(d) = &self.active_disaster {
            if d.kind == kind {
                self.active_disaster = None;
            }
        }
    }

    pub fn issue_command(&mut self, cmd: AtcCommand) -> Result<String, String> {
        let r = self.issue_command_inner(cmd);
        match &r {
            Ok(msg) => {
                let cs = msg.split_whitespace().next().unwrap_or("").to_string();
                self.state.stats.clearances += 1;
                self.state.log_event(LogKind::Instruction, &cs, format!("TWR: {}", msg));
            }
            Err(e) => self.state.log_event(LogKind::Warning, "", format!("Command rejected: {}", e)),
        }
        r
    }

    /// Controller call (player's voice) followed by the pilot's readback, back to back on the radio.
    fn radio_exchange(&mut self, cs: &str, instr: Instr, ambient: bool) {
        let ap = self.current_airport();
        let ctx = ExchangeCtx {
            ap,
            callsign: cs,
            wind_dir_deg: self.state.wind_dir_deg,
            wind_kts: self.state.wind_speed_kts,
            altimeter: self.state.altimeter_inhg,
            atis: self.state.atis_letter,
            difficulty: self.state.difficulty.level,
        };
        let ex = self.state.chat_engine.gen_exchange(&mut self.rng, &ctx, &instr);
        let clock = self.state.sim_clock_min();
        let (prio, ttl) = if ambient { (crate::state::captions::TxPriority::Routine, 20.0) } else { (crate::state::captions::TxPriority::Instruction, 60.0) };
        self.state.captions.push_exchange_with(prio, ttl, ex.speaker, "ATC", ex.call, cs, &ex.badge, ex.readback, clock);
        if ex.wrong {
            self.state.log_event(LogKind::Warning, cs, "Check the readback: it did not match your instruction. Repeat the instruction to correct it.");
        }
    }

    /// Runway index closed by debris (dropped-bag FOD) until the ops jeep has cleared it.
    pub fn fod_runway(&self) -> Option<usize> {
        self.active_disaster.as_ref().filter(|d| d.kind == DisasterKind::DroppedBagRunway && d.remaining_s > 0.0).map(|_| 0)
    }

    fn issue_command_inner(&mut self, cmd: AtcCommand) -> Result<String, String> {
        let ap = self.current_airport();
        let fod = self.fod_runway();
        match cmd {
            AtcCommand::ClearLand { aircraft_id, runway_idx } => {
                if let (Some(f), Some(a)) = (fod, self.aircraft.iter().find(|a| a.id == aircraft_id)) {
                    if runway_idx.map(|ri| ri % ap.runways.len()).unwrap_or(a.assigned_runway) == f {
                        return Err(format!("Runway {} is closed: debris reported, the ops jeep is on it. Use another runway or send {} around.", ap.runways[f].name, a.radio_callsign));
                    }
                }
                if let Some(a) = self.aircraft.iter().find(|a| a.id == aircraft_id) {
                    let target = runway_idx.unwrap_or(a.assigned_runway) % ap.runways.len();
                    if let Some((why, alt)) = self.wind_runway_issue(a, target) {
                        return Err(format!(
                            "{}: unable runway {}, {why} — request runway {}",
                            a.radio_callsign, ap.runways[target].designator_a, ap.runways[alt].designator_a
                        ));
                    }
                    if target != a.assigned_runway % ap.runways.len() && a.phase == FlightPhase::FinalApproach && self.state.mode != GameMode::Landing {
                        return Err(format!(
                            "{} is on final for {} — too late to change runway. Send them around and clear the new runway on the next approach.",
                            a.radio_callsign, ap.runways[a.assigned_runway % ap.runways.len()].designator_a
                        ));
                    }
                }
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                if let Some(ri) = runway_idx {
                    ac.assigned_runway = ri % ap.runways.len();
                }
                ac.cleared_to_land = true;
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::ClearLand { rwy: rw_name.to_string() }, false);
                Ok(format!("{} cleared to land {}", cs, rw_name))
            }
            AtcCommand::SpeedControl { aircraft_id, slow } => {
                let issue = self.aircraft.iter().find(|a| a.id == aircraft_id).and_then(|a| a.spacing.clone());
                let ac = self.aircraft.iter_mut().find(|a| a.id == aircraft_id).ok_or_else(|| "Aircraft not found".to_string())?;
                if !matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach) {
                    return Err(format!("{} is not on the approach", ac.radio_callsign));
                }
                if ac.speed_restrict == slow {
                    return Err(format!("{} is already {}", ac.radio_callsign, if slow { "slowing to final approach speed" } else { "at normal approach speed" }));
                }
                ac.speed_restrict = slow;
                if slow && issue.is_some() {
                    ac.spacing_fix = true;
                }
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, if slow { Instr::ReduceSpeed } else { Instr::ResumeSpeed }, false);
                Ok(if slow { format!("{cs} reducing to final approach speed") } else { format!("{cs} speed control cancelled") })
            }
            AtcCommand::Orbit { aircraft_id } => {
                let issue = self.aircraft.iter().find(|a| a.id == aircraft_id).and_then(|a| a.spacing.clone());
                let ac = self.aircraft.iter_mut().find(|a| a.id == aircraft_id).ok_or_else(|| "Aircraft not found".to_string())?;
                let rw = &ap.runways[ac.assigned_runway % ap.runways.len()];
                let d = aircraft::dist2d([ac.pos[0], ac.pos[2]], ap.runway_endpoints(rw).0);
                if ac.phase != FlightPhase::InboundApproach || d < ORBIT_MIN_DIST_M {
                    return Err(format!("{} is too close in for a 360 — reduce its speed, or send it around", ac.radio_callsign));
                }
                if ac.orbit_s > 0.0 {
                    return Err(format!("{} is already in a 360", ac.radio_callsign));
                }
                if ac.emergency == EmergencyKind::EngineFire {
                    return Err(format!("{}: negative, we are MAYDAY and need to land now!", ac.radio_callsign));
                }
                ac.orbit_s = ORBIT_S;
                if issue.is_some() {
                    ac.spacing_fix = true;
                }
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::Orbit, false);
                Ok(format!("{cs} making a right 360 for spacing"))
            }
            AtcCommand::ClearTakeoff { aircraft_id } => {
                // below Senior Controller the crew protects you and refuses to roll into fresh wake
                if self.state.difficulty.level < 0.45 {
                    if let Some(a) = self.aircraft.iter().find(|a| a.id == aircraft_id) {
                        if let Some(c) = a.ctot_s.filter(|c| *c > SLOT_EARLY_S) {
                            let w = (c - SLOT_EARLY_S).ceil() as u32;
                            return Err(format!("{}: unable — our slot window opens in {}:{:02}, we'll hold", a.radio_callsign, w / 60, w % 60));
                        }
                        if let Some((s, leader)) = self.wake_wait(a) {
                            return Err(format!("{}: unable — wake turbulence behind {leader}, we need another {:.0} seconds", a.radio_callsign, s.ceil()));
                        }
                    }
                }
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                if matches!(ac.emergency, EmergencyKind::EngineFire | EmergencyKind::MedicalEmergency) {
                    return Err(format!("{} has an emergency on board — send the fire brigade, not a takeoff clearance", ac.radio_callsign));
                }
                if fod == Some(ac.assigned_runway) {
                    return Err(format!("Runway {} is closed: debris reported, the ops jeep is clearing it. Hold {} short.", ap.runways[ac.assigned_runway].name, ac.radio_callsign));
                }
                ac.cleared_for_takeoff = true;
                ac.hold_short = false;
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::ClearTakeoff { rwy: rw_name.to_string() }, false);
                Ok(format!("{} cleared for takeoff", cs))
            }
            AtcCommand::LineUpAndWait { aircraft_id } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                ac.cleared_line_up = true;
                ac.hold_short = false;
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::LineUp { rwy: rw_name.to_string() }, false);
                Ok(format!("{} lining up", cs))
            }
            AtcCommand::HoldShort { aircraft_id } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                ac.hold_short = true;
                ac.cleared_for_takeoff = false;
                ac.cleared_line_up = false;
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::HoldShort { rwy: rw_name.to_string() }, false);
                Ok(format!("{} holding short", cs))
            }
            AtcCommand::TaxiToRunway { .. } | AtcCommand::TaxiToGate { .. } if self.state.mode != GameMode::Landing && !self.state.difficulty.auto_taxi() => {
                Err("At this difficulty you must route the aircraft yourself: pick the taxiways on the radar (Taxi Route).".to_string())
            }
            AtcCommand::TaxiRoute { aircraft_id, nodes, hold_short } => {
                let net = &self.taxinet;
                net.validate_route(&nodes)?;
                let ac = self.aircraft.iter_mut().find(|a| a.id == aircraft_id).ok_or_else(|| "Aircraft not found".to_string())?;
                let arrival = matches!(ac.phase, FlightPhase::TaxiToGate) || (ac.phase == FlightPhase::LandingRollout);
                let at_gate_or_dep = matches!(ac.phase, FlightPhase::AtGateTurnaround | FlightPhase::Pushback | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::HoldShort);
                if !arrival && !at_gate_or_dep {
                    return Err("That aircraft cannot taxi right now".to_string());
                }
                // the route must start where the aircraft is (its nearest node, or the node it is stopped at)
                let here = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                let start = &nodes[0];
                let near_start = net.pos.get(start).map(|p| dist2d(*p, [ac.pos[0], ac.pos[2]]) < 90.0).unwrap_or(false);
                if *start != here && !near_start {
                    return Err(format!("Route must start at the aircraft's position ({})", here));
                }
                let dest = if arrival { ac.assigned_gate_id.clone() } else { ap.runways[ac.assigned_runway % ap.runways.len()].node_a.to_string() };
                let last = nodes.last().cloned().unwrap_or_default();
                ac.player_route = true;
                ac.route_final = last == dest || (arrival && last == ac.assigned_gate_id);
                ac.taxi_route = nodes.clone();
                ac.taxi_step = 1;
                ac.cross_cleared = false;
                ac.taxi_cleared = true;
                ac.pushback_cleared = true;
                ac.wait_s = 0.0;
                ac.hold_msg.clear();
                ac.hold_short_node = if self.state.difficulty.hold_short_required() { hold_short.clone() } else { None };
                if arrival {
                    ac.phase = FlightPhase::TaxiToGate;
                } else if !matches!(ac.phase, FlightPhase::AtGateTurnaround | FlightPhase::Pushback) {
                    ac.phase = FlightPhase::TaxiToRunway;
                }
                let via = net.taxiways_along(&nodes).join(", ");
                let cs = ac.radio_callsign.clone();
                let mut text = format!("{} taxi via {}", cs, if via.is_empty() { "the ramp".to_string() } else { via });
                if let Some(h) = &ac.hold_short_node {
                    text.push_str(&format!(", hold short at {}", h));
                }
                if ac.route_final {
                    text.push_str(if arrival { " to the gate" } else { " to the runway" });
                }
                let via_l: Vec<String> = net.taxiways_along(&nodes).into_iter().filter(|l| !net.runway_labels.contains(l)).collect();
                let hs = ac.hold_short_node.clone().map(|n| HoldShort { rwy: net.hold_short.get(&n).cloned(), node: n });
                let dest_rwy = if !arrival && ac.route_final { Some(ap.runways[ac.assigned_runway % ap.runways.len()].designator_a.to_string()) } else { None };
                let to_gate = if arrival && ac.route_final { Some(crate::sim::taxinet::TaxiNet::gate_name(&ac.assigned_gate_id).to_string()) } else { None };
                self.radio_exchange(&cs, Instr::Taxi { dest_rwy, to_gate, via: via_l, hold_short: hs }, false);
                Ok(text)
            }
            AtcCommand::CrossRunway { aircraft_id } => {
                let ac = self.aircraft.iter_mut().find(|a| a.id == aircraft_id).ok_or_else(|| "Aircraft not found".to_string())?;
                ac.cross_cleared = true;
                ac.wait_s = 0.0;
                ac.hold_msg.clear();
                let cs = ac.radio_callsign.clone();
                let net = &self.taxinet;
                let rwy = ac.taxi_route.windows(2).skip(ac.taxi_step.saturating_sub(1)).find(|w| net.is_runway_edge(&w[0], &w[1])).and_then(|w| net.label(&w[0], &w[1]).map(|l| l.to_string()));
                self.radio_exchange(&cs, Instr::CrossRunway { rwy }, false);
                Ok(format!("{} cleared to cross the runway", cs))
            }
            AtcCommand::ContinueTaxi { aircraft_id } => {
                let ac = self.aircraft.iter_mut().find(|a| a.id == aircraft_id).ok_or_else(|| "Aircraft not found".to_string())?;
                ac.hold_short_node = None;
                ac.wait_s = 0.0;
                ac.hold_msg.clear();
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::ContinueTaxi, false);
                Ok(format!("{} continuing taxi", cs))
            }
            AtcCommand::TaxiToRunway { aircraft_id, runway_idx } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                ac.assigned_runway = runway_idx % ap.runways.len();
                let target_node = ap.runways[ac.assigned_runway].node_a;
                let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                ac.taxi_route = find_taxi_path(ap, &start_node, target_node);
                ac.taxi_step = 0;
                ac.route_final = true;
                ac.player_route = false;
                ac.hold_short_node = None;
                ac.taxi_cleared = true;
                ac.pushback_cleared = true;
                ac.wait_s = 0.0;
                if !matches!(ac.phase, FlightPhase::AtGateTurnaround | FlightPhase::Pushback) {
                    ac.phase = FlightPhase::TaxiToRunway;
                }
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let route_str = if ac.taxi_route.is_empty() {
                    "Alpha".to_string()
                } else {
                    ac.taxi_route.join(" ")
                };
                let cs = ac.radio_callsign.clone();
                let _ = route_str;
                let via_l: Vec<String> = { let net = &self.taxinet; net.taxiways_along(&ac.taxi_route).into_iter().filter(|l| !net.runway_labels.contains(l)).collect() };
                self.radio_exchange(&cs, Instr::Taxi { dest_rwy: Some(rw_name.to_string()), to_gate: None, via: via_l, hold_short: None }, false);
                Ok(format!("{} taxiing to {}", cs, rw_name))
            }
            AtcCommand::TaxiToGate { aircraft_id } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                let gate_id = ac.assigned_gate_id.clone();
                ac.taxi_route = find_taxi_path(ap, &start_node, &gate_id);
                ac.taxi_step = 0;
                ac.route_final = true;
                ac.player_route = false;
                ac.hold_short_node = None;
                ac.taxi_cleared = true;
                ac.wait_s = 0.0;
                ac.phase = FlightPhase::TaxiToGate;
                let twy = if ac.taxi_route.is_empty() {
                    ac.current_taxiway.clone()
                } else {
                    ac.taxi_route.join(" ")
                };
                let cs = ac.radio_callsign.clone();
                let _ = twy;
                let via_l: Vec<String> = { let net = &self.taxinet; net.taxiways_along(&ac.taxi_route).into_iter().filter(|l| !net.runway_labels.contains(l)).collect() };
                let gate_nm = crate::sim::taxinet::TaxiNet::gate_name(&gate_id).to_string();
                self.radio_exchange(&cs, Instr::Taxi { dest_rwy: None, to_gate: Some(gate_nm), via: via_l, hold_short: None }, false);
                Ok(format!("{} taxiing to gate {}", cs, gate_id))
            }
            AtcCommand::GoAround { aircraft_id } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                ac.phase = FlightPhase::GoAround;
                ac.cleared_to_land = false;
                ac.spacing_fix = false;
                ac.speed_restrict = false;
                ac.orbit_s = 0.0;
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let cs = ac.radio_callsign.clone();
                self.radio_exchange(&cs, Instr::GoAround { rwy: rw_name.to_string() }, false);
                Ok(format!("{} executing go-around", cs))
            }
            AtcCommand::SendToDeIce { aircraft_id } => {
                let deice_id = ap
                    .deice_nodes()
                    .next()
                    .map(|n| n.id.to_string())
                    .ok_or_else(|| "No dedicated de-ice pad; spraying on ramp!".to_string());
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                let cs = ac.radio_callsign.clone();
                match deice_id {
                    Ok(did) => {
                        let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                        ac.taxi_route = find_taxi_path(ap, &start_node, &did);
                        ac.taxi_step = 0;
                        ac.phase = FlightPhase::TaxiToDeIce;
                        self.radio_exchange(&cs, Instr::DeIce { pad: crate::sim::taxinet::TaxiNet::gate_name(&did).to_string() }, false);
                    }
                    Err(_) => {
                        ac.phase = FlightPhase::DeIcing;
                        ac.turnaround_timer_s = 8.0;
                        self.state.push_caption(&cs, "DE-ICE", CaptionCategory::Radio, format!("Mobile de-ice trucks inbound to {}, {}.", cs, cs), 5.0);
                    }
                }
                Ok(format!("{} routed for de-icing", cs))
            }
            AtcCommand::GrantEmergencyPriority { aircraft_id } => {
                let ac = self
                    .aircraft
                    .iter_mut()
                    .find(|a| a.id == aircraft_id)
                    .ok_or_else(|| "Aircraft not found".to_string())?;
                let airborne = ac.pos[1] > 1.0 || matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround);
                if airborne {
                    ac.cleared_to_land = true;
                }
                let cs = ac.radio_callsign.clone();
                let acpos = [ac.pos[0], ac.pos[2]];
                self.tower.alarm_flash_s = 6.0;
                // priority always brings the fire brigade out: standing by at the runway for an arrival, at the aircraft on the ground
                self.arff = Some(ArffJob { aircraft_id: Some(aircraft_id), pos: acpos, age_s: 0.0 });
                let prio_rwy = ap.runways[ac.assigned_runway % ap.runways.len()].designator_a.to_string();
                self.radio_exchange(&cs, Instr::EmergencyPriority { rwy: prio_rwy }, false);
                let narr = format!("Emergency priority granted for {} — ARFF fire & medical crews rolling!", cs);
                self.state.captions.submit(crate::state::captions::TxRequest::new(&cs, "PRIORITY", CaptionCategory::Emergency, narr).min_duration(5.0).clock(self.state.sim_clock_min()).silent());
                Ok(format!("Priority granted to {}", cs))
            }
            AtcCommand::DispatchArff { aircraft_id } => {
                let (cs, pos) = match aircraft_id {
                    Some(id) => {
                        let ac = self.aircraft.iter().find(|a| a.id == id).ok_or_else(|| "Aircraft not found".to_string())?;
                        (ac.radio_callsign.clone(), [ac.pos[0], ac.pos[2]])
                    }
                    None => {
                        let c = self.crash_sites.last().ok_or_else(|| "No emergency to send the fire brigade to".to_string())?;
                        (c.callsign.clone(), c.pos)
                    }
                };
                self.arff = Some(ArffJob { aircraft_id, pos, age_s: 0.0 });
                self.tower.alarm_flash_s = 5.0;
                self.state.push_caption("ARFF Station", "FIRE BRIGADE", CaptionCategory::Emergency, format!("Fire tenders and ambulance rolling to {} — lights and sirens.", cs), 5.0);
                Ok(format!("Fire brigade dispatched to {}", cs))
            }
            AtcCommand::ShooRunwayPark {} => {
                let ap = self.current_airport();
                for p in &mut self.ground.people {
                    if matches!(p.role, ground::PersonRole::ParkJogger | ground::PersonRole::KiteFlyer) {
                        p.target = ground::park_scatter_target(ap, [p.pos[0], p.pos[2]]);
                    }
                }
                let rw = ap.runways.first().map(|r| r.designator_a).unwrap_or("27R");
                self.state.push_caption(
                    "Tower PA",
                    "EDDI",
                    CaptionCategory::Environment,
                    format!("\"Achtung! Clear runway {rw} — vintage flight inbound!\" Joggers & kites scattering!"),
                    5.5,
                );
                Ok("Park visitors cleared from runway".to_string())
            }
        }
    }

    pub fn tick(&mut self, raw_dt: f32) {
        let dt = raw_dt.clamp(0.0, 0.1);
        let ap = self.current_airport();

        // Update captions
        self.state.captions.tick(dt);
        for cs in self.state.chat_engine.tick_corrections(dt) {
            self.state.lose_reputation(0.5);
            self.state.log_event(LogKind::Warning, &cs, "Readback error never corrected (-0.5 reputation)");
        }
        self.aim_at_tracked();
        self.step_relief(dt);
        self.step_player(dt);
        if self.tower.cutscene == CutsceneKind::None {
            self.state.tick_gamify(dt);
            for k in std::mem::take(&mut self.state.gamify.sounds) {
                self.player.push_audio(player::AudioEvent::Chime { kind: k });
            }
        }

        // a cutscene freezes the shift: the clock, weather, emergencies and live traffic wait until it ends
        let frozen = self.tower.cutscene != CutsceneKind::None && self.state.mode != GameMode::Landing;
        // Advance daylight cycle & shifts when not on Landing screen
        if self.state.mode != GameMode::Landing && !frozen {
            let hours_per_sec = (1.0 / 45.0) * self.state.time_scale;
            let prev_shift = self.state.shift_period;
            self.state.time_of_day_hours += hours_per_sec * dt;
            if self.state.time_of_day_hours >= 24.0 {
                self.state.time_of_day_hours -= 24.0;
                self.state.day_count += 1;
            }
            self.state.shift_period = shift_from_hour(self.state.time_of_day_hours);
            if self.state.shift_period != prev_shift {
                self.state.advance_atis();
                let atis = self.state.atis_letter;
                let alt = self.state.altimeter_inhg;
                self.state.push_paced_caption(
                    "Shift Handoff",
                    "ROSTER",
                    CaptionCategory::System,
                    format!("{:?} Shift underway — Information {} current, altimeter {:.2}\" Hg.", self.state.shift_period, atis, alt),
                    6.0,
                    false,
                    false,
                );
            }

            // Alertness slowly drains during long shifts
            let drain_mult = 1.0 / (1.0 + f32::from(self.state.profile.upgrade_level(UpgradeId::EspressoBar)) * 0.4);
            self.state.profile.alertness = (self.state.profile.alertness - 0.18 * drain_mult * dt).max(15.0);

            // Dynamic Weather Cycle in Freeform
            if self.state.mode == GameMode::Freeform {
                self.weather_cycle_s -= dt;
                if self.weather_cycle_s <= 0.0 {
                    self.weather_cycle_s = self.rng.gen_range(90.0..150.0);
                    // weather evolves to a neighbouring state (clear skies cloud over before it rains, a storm
                    // decays to rain) instead of jumping across the table; the visuals then blend over ~1 minute
                    use WeatherType as W;
                    let options: &[WeatherType] = match self.state.weather {
                        W::Clear => &[W::Clear, W::Cloudy, W::Cloudy, W::Fog],
                        W::Cloudy => &[W::Clear, W::Clear, W::Rain, W::Fog, W::Snow, W::Cloudy],
                        W::Rain => &[W::Cloudy, W::Cloudy, W::Thunderstorm, W::Rain],
                        W::Thunderstorm => &[W::Rain, W::Rain, W::Cloudy],
                        W::Fog => &[W::Cloudy, W::Clear, W::Fog],
                        W::Snow => &[W::Cloudy, W::Snow],
                        W::WindShear => &[W::Cloudy, W::Rain],
                    };
                    let next_w = options[self.rng.gen_range(0..options.len())];
                    self.state.weather = next_w;
                    // the wind veers with the weather (staying within 60 degrees of what the airport is built for)
                    self.state.wind_dir_deg = (prevailing_wind_deg(ap) + self.rng.gen_range(-60.0..60.0) + 360.0) % 360.0;
                    self.wind_shift_calls(&next_w);
                    self.state.wind_speed_kts = wind_speed_for(next_w);
                    self.state.advance_atis();
                    let atis = self.state.atis_letter;
                    let alt = self.state.altimeter_inhg;
                    self.state.push_paced_caption(
                        "ATIS Update",
                        ap.icao,
                        CaptionCategory::Environment,
                        format!("Information {} — Weather {:?}, wind {:03}@{}kt, altimeter {:.2}\" Hg.", atis, next_w, self.state.wind_dir_deg as i32, self.state.wind_speed_kts as i32, alt),
                        5.5,
                        true,
                        false,
                    );
                }
            }
        }

        self.state.visibility_m = visibility_for_weather(self.state.weather);
        let power_outage = self
            .active_disaster
            .as_ref()
            .map(|d| d.kind == DisasterKind::TowerPowerOutage)
            .unwrap_or(false);
        // the season drifts with the shifts worked: day 203 (22 July) on the first day
        self.env.day_of_year = 203.0 + (self.state.day_count % 365) as f32;
        self.env.update_lighting_and_traffic(
            self.state.time_of_day_hours,
            ap.latitude_deg,
            self.state.weather,
            power_outage,
            dt,
        );

        // Tower & Cutscene tick
        let prev_cutscene = self.tower.cutscene;
        if prev_cutscene != CutsceneKind::None {
            let h = self.state.time_of_day_hours;
            self.tower.cutscene_env = tower::CutsceneEnv {
                local_time: format!("{:02}:{:02}", h as u32 % 24, (h.fract() * 60.0) as u32),
                weather: format!("{:?}", self.state.weather),
                wind_dir: self.state.wind_dir_deg as i32,
                wind_kts: self.state.wind_speed_kts as i32,
                vis_m: self.state.visibility_m as i32,
                atis: self.state.atis_letter.to_string(),
            };
        }
        self.tower.tick(ap, &mut self.state.current_tower_idx, dt);
        // cab / balcony footsteps go out through the player foley queue
        let (on_grating, n) = std::mem::take(&mut self.tower.steps_due);
        if n > 0 && !self.player.is_away() && !self.tower.drone.active {
            // the cab has a raised access floor of hard tiles: a dull, slightly hollow click, ringing steel outside
            let surface = if on_grating { walk::Surface::Metal } else { walk::Surface::Terrazzo };
            let sprint = self.tower.bob_amp > 1.2;
            self.player.push_audio(player::AudioEvent::Footstep { surface, vol: if on_grating { 0.95 } else { 0.85 }, sprint });
        }
        self.step_drone(dt);
        if self.tower.cutscene != CutsceneKind::None {
            let meta = self.tower.cutscene_meta(ap, self.state.current_tower_idx);
            if meta.shot_idx != self.tower.cutscene_last_shot {
                self.tower.cutscene_last_shot = meta.shot_idx;
                match (self.tower.cutscene, meta.shot_idx) {
                    (CutsceneKind::TowerEntry, 8) => {
                        self.state.push_caption(
                            "Chief Weber",
                            "WATCH SUP",
                            CaptionCategory::Colleague,
                            format!(
                                "Grab your headset — {} traffic is rolling onto active.",
                                ap.icao
                            ),
                            4.5,
                        );
                    }
                    (CutsceneKind::StoryEnding, 3) => {
                        self.state.push_caption(
                            "Heritage Lead 1",
                            "VHF 118.1",
                            CaptionCategory::Radio,
                            format!(
                                "{} Tower, Heritage Three-Ship passing abeam at 150 knots — cleared low pass, thank you for keeping our skies safe!",
                                ap.icao
                            ),
                            5.0,
                        );
                    }
                    _ => {}
                }
            }
        }
        if prev_cutscene == CutsceneKind::TowerShuttle && self.tower.cutscene == CutsceneKind::None {
            let tname = ap.towers[self.state.current_tower_idx % ap.towers.len()].name;
            self.state.push_caption(
                "Tower Shuttle",
                "ARRIVED",
                CaptionCategory::System,
                format!("Arrived at {}! Consoles ready.", tname),
                4.5,
            );
        }

        if frozen {
            return;
        }

        // Colleague ambient callouts
        for col in &mut self.tower.colleagues {
            col.callout_timer_s -= dt;
            if col.callout_timer_s <= 0.0 {
                col.callout_timer_s = self.rng.gen_range(22.0..38.0);
                if self.state.mode != GameMode::Landing && !self.aircraft.is_empty() {
                    let ac = &self.aircraft[self.rng.gen_range(0..self.aircraft.len())];
                    let lbl = ac.aircraft_type.label();
                    let is_heavy = ac.is_cargo || lbl.contains("747") || lbl.contains("380") || lbl.contains("777");
                    let weather = self.state.weather;
                    let shift = self.state.shift_period;
                    let vis_m = self.state.visibility_m as i32;
                    let alertness = self.state.profile.alertness;
                    let msg = self.state.chat_engine.gen_colleague_chatter(
                        &mut self.rng,
                        col.name,
                        col.role,
                        ap,
                        &ac.radio_callsign,
                        &ac.current_taxiway,
                        is_heavy,
                        weather,
                        shift,
                        vis_m,
                        alertness,
                    );
                    self.state.push_paced_caption(col.name, col.role, CaptionCategory::Colleague, msg, 5.2, false, false);
                }
            }
        }

        // Active disaster timer
        if let Some(d) = &mut self.active_disaster {
            d.remaining_s -= dt;
            if d.remaining_s <= 0.0 && d.kind == DisasterKind::DroppedBagRunway {
                self.state.profile.total_bags_rescued += 1;
                self.state.push_caption(
                    "Ops Patrol",
                    "CLEAR",
                    CaptionCategory::GroundCrew,
                    "Ops Jeep retrieved the runaway suitcase from the runway! Surface clear.",
                    5.0,
                );
                self.active_disaster = None;
            } else if d.remaining_s <= 0.0 && d.kind == DisasterKind::Microburst {
                self.state.weather = WeatherType::Rain;
                self.state.wind_speed_kts = 14.0;
                self.active_disaster = None;
            } else if d.kind == DisasterKind::TowerPowerOutage && d.remaining_s <= -84.0 {
                // nobody hit the alarm for two minutes: the generators start on their own timer, at a cost
                self.active_disaster = None;
                self.state.lose_reputation(4.0);
                self.state.log_event(LogKind::Warning, "TWR", "Power restored by the automatic generator transfer after 2 minutes (-4 reputation). Hit the alarm to switch over at once.");
                self.state.push_caption("Facilities", "BACKUP GEN", CaptionCategory::Emergency, "Automatic transfer switch — generators finally online. Radar and lighting back.", 5.5);
            } else if let Some(id) = d.target_aircraft_id {
                // the aircraft left the frequency (handed off, crashed elsewhere, despawned) or no longer squawks an
                // emergency: the event is over, so it can no longer block new ones
                let live = self.aircraft.iter().any(|a| a.id == id && a.emergency != EmergencyKind::None);
                if !live {
                    self.active_disaster = None;
                }
            } else if d.remaining_s <= 0.0 && d.kind != DisasterKind::TowerPowerOutage {
                // an aircraft emergency that found no aircraft to happen to
                self.active_disaster = None;
            }
        }

        // Periodic random disaster
        if self.state.mode != GameMode::Landing && self.active_disaster.is_none() {
            self.disaster_timer_s -= dt;
            if self.disaster_timer_s <= 0.0 {
                self.disaster_timer_s = self.rng.gen_range(70.0..125.0);
                let mut kinds = vec![
                    DisasterKind::DroppedBagRunway,
                    DisasterKind::MedicalEmergency,
                    DisasterKind::EngineFire,
                    DisasterKind::RadioBlackout,
                    DisasterKind::GearMalfunction,
                    DisasterKind::TowerPowerOutage,
                ];
                // wind shear only comes out of convective weather
                if matches!(self.state.weather, WeatherType::Rain | WeatherType::Thunderstorm) {
                    kinds.push(DisasterKind::Microburst);
                }
                let k = kinds[self.rng.gen_range(0..kinds.len())];
                self.trigger_disaster(k);
            }
        }

        // Spawn aircraft up to cap
        self.spawn_timer_s -= dt;
        let traffic = self.state.difficulty.traffic_mult();
        // a rush-hour bank (state/gamify.rs) doubles the spawn rate and raises the cap
        let rush = if self.state.mode == GameMode::Landing { None } else { self.state.gamify.bank.as_ref().map(|b| b.arrivals) };
        let max_ac = if self.state.mode == GameMode::Landing {
            5
        } else {
            ((7.0 * traffic).round() as usize + if rush.is_some() { 4 } else { 0 }).clamp(3, 17)
        };
        if rush.is_some() && !self.spawn_hold {
            self.spawn_timer_s = self.spawn_timer_s.min(5.0);
        }
        if self.spawn_timer_s <= 0.0 && self.aircraft.len() < max_ac {
            'spawn: {
                self.spawn_hold = false;
                self.spawn_timer_s = self.rng.gen_range(10.0..18.0) / if self.state.mode == GameMode::Landing { 1.0 } else { traffic } / if rush.is_some() { 2.2 } else { 1.0 };
                let used: Vec<String> = self.aircraft.iter().map(|a| a.assigned_gate_id.clone()).collect();
                let gates: Vec<_> = crate::data::airports::usable_gates(ap, &used);
                let gid = gates[self.rng.gen_range(0..gates.len())].clone();
                let mut rw = self.rng.gen_range(0..ap.runways.len());
                let inbound = self.rng.gen_bool(match rush {
                    Some(true) => 0.8,
                    Some(false) => 0.25,
                    None => 0.55,
                });
                let mut ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, inbound, rw, gid);
                // runway in use: the tower plans traffic onto runways inside the type's wind limits
                if self.state.mode != GameMode::Landing {
                    let ok: Vec<usize> = (0..ap.runways.len()).filter(|&r| self.wind_excess(ac.aircraft_type, r).is_none()).collect();
                    // approach control feeds each arrival onto the runway with the most room behind the last one, and holds
                    // it back when there is no room; only some arrive tight (more at higher difficulty and in a rush)
                    let feed = if inbound {
                        let cands: Vec<usize> = if ok.is_empty() { (0..ap.runways.len()).collect() } else { ok.clone() };
                        self.arrival_eta_s(&ac).and_then(|eta| self.arrival_feed_runway(&cands, eta, ac.aircraft_type))
                    } else {
                        None
                    };
                    if let Some((best, slack)) = feed {
                        // a held arrival is re-tried once there should be room, so keep the per-try chance low; and
                        // never hand over anything worse than 20 s short (speed control or one 360 still fixes that)
                        let tight = (0.06 + 0.16 * self.state.difficulty.level + if rush.is_some() { 0.08 } else { 0.0 }).clamp(0.0, 0.4);
                        if slack < 0.0 && (slack < -20.0 || !self.rng.gen_bool(tight as f64)) {
                            self.spawn_timer_s = (-slack).clamp(3.0, 20.0);
                            self.spawn_hold = true;
                            break 'spawn;
                        }
                        if best != rw {
                            rw = best;
                            let gate = ac.assigned_gate_id.clone();
                            ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, rw, gate);
                        }
                    } else if !ok.is_empty() && !ok.contains(&rw) {
                        rw = ok[self.rng.gen_range(0..ok.len())];
                        if inbound {
                            // a fresh arrival on the new runway's approach (the approach geometry depends on the runway)
                            let gate = ac.assigned_gate_id.clone();
                            ac = spawn_aircraft(&mut self.rng, self.next_ac_id, ap, true, rw, gate);
                        } else {
                            ac.assigned_runway = rw;
                        }
                    }
                }
                if self.state.weather == WeatherType::Snow && !inbound {
                    ac.needs_deice = true;
                }
                // flow-controlled departures get a takeoff slot (CTOT): turnaround + pushback + an estimate of the taxi
                // time to the runway + some slack
                let slot_chance = 0.25 + 0.30 * self.state.difficulty.level + if rush.is_some() { 0.10 } else { 0.0 };
                if !inbound && self.state.mode != GameMode::Landing && self.rng.gen_bool(slot_chance.clamp(0.0, 0.9) as f64) {
                    let r = &ap.runways[ac.assigned_runway % ap.runways.len()];
                    let to = ap.taxi_nodes.iter().find(|n| n.id == r.node_a).map(|n| n.pos).unwrap_or(r.center);
                    let taxi_s = aircraft::dist2d([ac.pos[0], ac.pos[2]], to) * 1.4 / 7.0;
                    ac.ctot_s = Some(ac.turnaround_timer_s + 45.0 + taxi_s + self.rng.gen_range(25.0..85.0) + if ac.needs_deice { 60.0 } else { 0.0 });
                }
                // minimum-fuel arrivals: enough reserve for one straight-in approach, not for a go-around
                let fuel_chance = 0.05 + 0.10 * self.state.difficulty.level + if rush.is_some() { 0.05 } else { 0.0 };
                if inbound && self.state.mode != GameMode::Landing && ac.emergency == EmergencyKind::None && self.rng.gen_bool(fuel_chance as f64) {
                    ac.fuel_s = Some(self.rng.gen_range(LOW_FUEL_MIN_S..LOW_FUEL_MAX_S));
                }
                let low_fuel = ac.fuel_s.is_some();
                self.next_ac_id += 1;
                let cs = ac.radio_callsign.clone();
                let rw_name = ap.runways[ac.assigned_runway].designator_a;
                let atis = self.state.atis_letter;
                let alt = self.state.altimeter_inhg;
                let weather = self.state.weather;
                let sqk = ac.squawk;
                let needs_deice = ac.needs_deice;
                let gate_id = ac.assigned_gate_id.clone();
                if self.state.mode != GameMode::Landing {
                    let do_interrupt = false;
                    if low_fuel {
                        let msg = format!("Tower, {cs}, declaring minimum fuel. Request priority landing runway {rw_name}, we cannot accept a go-around.");
                        self.state.push_paced_caption(&cs, "MIN FUEL", CaptionCategory::Radio, msg, 6.0, true, do_interrupt);
                        self.state.log_event(LogKind::Warning, &cs, "Minimum fuel declared: clear it to land before anything else");
                    } else if inbound {
                        let msg = self.state.chat_engine.gen_inbound_checkin(&mut self.rng, ap, &cs, rw_name, atis, alt, weather, sqk);
                        self.state.push_paced_caption(&cs, "APPROACH", CaptionCategory::Radio, msg, 5.5, false, do_interrupt);
                    } else {
                        let msg = self.state.chat_engine.gen_ramp_ready(&mut self.rng, ap, &cs, &gate_id, atis, needs_deice);
                        self.state.push_paced_caption(&cs, "RAMP", CaptionCategory::Radio, msg, 5.0, false, do_interrupt);
                    }
                }
                self.aircraft.push(ac);
            }
        }

        // Step aircraft simulation
        self.step_aircraft(ap, dt);
        self.step_crashes(dt);

        // Step Ground Ops
        let deice_mult = 1.0 + f32::from(self.state.profile.upgrade_level(UpgradeId::ExpressDeIce)) * 0.35;
        let crew_mult = 1.0 + f32::from(self.state.profile.upgrade_level(UpgradeId::ExtraGroundCrew)) * 0.3;
        let emg = self.active_disaster.is_some() || self.tower.alarm_flash_s > 0.0;
        let crash_target = self.crash_sites.iter().find(|c| c.fire > 0.0).map(|c| ([c.pos[0], c.pos[1]], true)).or_else(|| {
            // an arrival still in the air: wait beside the runway it will land on
            self.arff.as_ref().map(|j| {
                match j.aircraft_id.and_then(|id| self.aircraft.iter().find(|a| a.id == id)) {
                    Some(a) if a.pos[1] > 1.0 => {
                        let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
                        let h = rw.heading_deg.to_radians();
                        ([rw.center[0] + h.cos() * (rw.width_m * 0.5 + 60.0), rw.center[1] + h.sin() * (rw.width_m * 0.5 + 60.0)], false)
                    }
                    Some(a) => (j.pos, a.emergency == EmergencyKind::EngineFire),
                    None => (j.pos, true),
                }
            })
        });
        self.ground.tick(ap, &self.aircraft, emg || crash_target.is_some(), crash_target, deice_mult, crew_mult, dt, &mut self.rng);
        for raw_msg in self.ground.pending_bag_captions.drain(..) {
            if self.state.mode != GameMode::Landing {
                let rescued = raw_msg.to_lowercase().contains("picked") || raw_msg.to_lowercase().contains("recover") || raw_msg.to_lowercase().contains("back");
                let msg = self.state.chat_engine.gen_ground_baggage_drop(&mut self.rng, rescued);
                self.state.push_paced_caption("Ramp Crew", "BAGGAGE", CaptionCategory::GroundCrew, msg, 5.5, false, false);
            }
        }
        if self.ground.bags_rescued_delta > 0 {
            self.state.profile.total_bags_rescued += self.ground.bags_rescued_delta;
            self.ground.bags_rescued_delta = 0;
        }
    }

    fn step_aircraft(&mut self, ap: &AirportDef, dt: f32) {
        let mut completed_movements: Vec<(bool, String, EmergencyKind)> = Vec::new();
        let mut auto_goarounds: Vec<(String, String)> = Vec::new();
        let auto_mode = self.state.mode == GameMode::Landing;
        let has_cat3 = self.state.profile.upgrade_level(UpgradeId::CatIiiIls) > 0;
        let crew_mult = 1.0 + f32::from(self.state.profile.upgrade_level(UpgradeId::ExtraGroundCrew)) * 0.25;
        // (kind, callsign, text) log entries, (callsign, badge, text) pilot calls, reputation change
        let mut events: Vec<(LogKind, String, String)> = Vec::new();
        let mut calls: Vec<(String, &'static str, String)> = Vec::new();
        let mut rep_delta = 0.0_f32;
        // difficulty: how quickly pilots chase you, and whether taxi gridlock counts against you
        let impatience = self.state.difficulty.impatience().max(0.3);
        let ground_conflicts = self.state.difficulty.ground_conflicts();
        let mut delay_acc = 0.0_f32;
        let mut new_go_arounds = 0u32;
        // a camera drone parked in someone's way: aircraft stop in their tracks (or go around) and the crew lets rip
        let drone_pos = if self.tower.drone.active && !auto_mode { Some(self.tower.drone.pos) } else { None };
        let mut drone_hits: Vec<String> = Vec::new();
        // minimum-fuel arrivals that touched down (priority bonus) / ran dry and diverted (incident)
        let mut fuel_saves: Vec<String> = Vec::new();
        let mut fuel_diverts = 0u32;
        // departures that lifted off this step (wake turbulence bookkeeping after the loop)
        let mut liftoffs: Vec<u32> = Vec::new();
        for g in self.wake.iter_mut() {
            g.left_s -= dt;
        }
        self.wake.retain(|g| g.left_s > 0.0);
        self.update_spacing();
        // arrivals that were re-spaced by the controller and landed without a go-around (sequencing bonus)
        let mut sequenced: Vec<String> = Vec::new();
        // departures that missed their slot window / got airborne with a slot (callsign, inside the window)
        let mut slot_missed: Vec<u32> = Vec::new();
        let mut slot_flown: Vec<(String, bool)> = Vec::new();
        let player_hazards = self.player.hazards.clone();
        let mut player_hits: Vec<player::Hit> = Vec::new();
        let net = &self.taxinet;
        let diff = self.state.difficulty;
        let mut ground_blocked: Vec<String> = Vec::new();
        // (id, position, heading, moving, parked-on-purpose) of everything on the taxiways
        let ground_pos: Vec<GroundSlot> = self
            .aircraft
            .iter()
            .filter(|a| matches!(a.phase, FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::HoldShort | FlightPhase::LineUpAndWait | FlightPhase::DeIcing))
            .map(|a| GroundSlot {
                id: a.id,
                pos: [a.pos[0], a.pos[2]],
                hdg: a.heading_deg,
                moving: a.speed_kts > 0.5,
                holding: matches!(a.phase, FlightPhase::HoldShort | FlightPhase::LineUpAndWait | FlightPhase::DeIcing) || !a.hold_msg.is_empty() || !a.taxi_cleared,
                sep_wait: a.sep_wait_s,
            })
            .collect();
        // runway occupancy snapshot: (id, runway index, is rolling)
        let occupied: Vec<(u32, usize, [f32; 2])> = self
            .aircraft
            .iter()
            .filter(|a| {
                matches!(a.phase, FlightPhase::LandingRollout | FlightPhase::TakeoffRoll | FlightPhase::LineUpAndWait)
                    || (a.phase == FlightPhase::TaxiToGate && !a.taxi_cleared && !auto_mode)
            })
            .map(|a| (a.id, a.assigned_runway, [a.pos[0], a.pos[2]]))
            .collect();

        for ac in &mut self.aircraft {
            ac.beacon_flash = (ac.beacon_flash + dt * 3.0) % 1.0;
            // the departure slot clock runs until the aircraft is rolling
            if let Some(c) = ac.ctot_s.as_mut() {
                if matches!(
                    ac.phase,
                    FlightPhase::AtGateTurnaround | FlightPhase::Pushback | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::DeIcing | FlightPhase::HoldShort | FlightPhase::LineUpAndWait
                ) {
                    *c -= dt;
                    if *c < -SLOT_LATE_S && !auto_mode {
                        slot_missed.push(ac.id);
                    }
                }
            }
            let rw = &ap.runways[ac.assigned_runway % ap.runways.len()];
            let (rw_a, rw_b) = ap.runway_endpoints(rw);
            if let Some(dp) = drone_pos {
                let (ddx, ddy, ddz) = (ac.pos[0] - dp[0], ac.pos[1] + 4.0 - dp[1], ac.pos[2] - dp[2]);
                let near = (ddx * ddx + ddy * ddy + ddz * ddz).sqrt() < ac.aircraft_type.length_m() * 0.5 + 22.0;
                if near {
                    let rad = ac.heading_deg.to_radians();
                    match ac.phase {
                        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::Pushback | FlightPhase::HoldShort | FlightPhase::LineUpAndWait => {
                            if ac.speed_kts > 0.5 || matches!(ac.phase, FlightPhase::Pushback) {
                                drone_hits.push(ac.radio_callsign.clone());
                            }
                            ac.speed_kts = 0.0;
                            continue;
                        }
                        FlightPhase::TakeoffRoll | FlightPhase::LandingRollout => {
                            // slam the brakes: hard deceleration, aborted takeoff ends back at the holding point
                            ac.speed_kts = (ac.speed_kts - 75.0 * dt).max(0.0);
                            let v = ac.speed_kts * 0.5144;
                            ac.pos[0] += rad.sin() * v * dt;
                            ac.pos[2] -= rad.cos() * v * dt;
                            if ac.phase == FlightPhase::TakeoffRoll && ac.speed_kts < 4.0 {
                                ac.phase = FlightPhase::HoldShort;
                                ac.cleared_for_takeoff = false;
                                ac.cleared_line_up = false;
                            }
                            drone_hits.push(ac.radio_callsign.clone());
                            continue;
                        }
                        FlightPhase::InboundApproach | FlightPhase::FinalApproach => {
                            ac.phase = FlightPhase::GoAround;
                            ac.cleared_to_land = false;
                            ac.go_arounds += 1;
                            new_go_arounds += 1;
                            drone_hits.push(ac.radio_callsign.clone());
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            // the controller (or a buggy) in the way on the ground: brake hard, reject, go around
            if !player_hazards.is_empty() && !auto_mode {
                if let Some((kind, buggy, on_runway)) = player::react_to_hazards(ac, &player_hazards, dt) {
                    player_hits.push(player::Hit { callsign: ac.radio_callsign.clone(), kind, buggy, on_runway });
                    continue;
                }
            }
            // minimum fuel: the reserve burns while airborne; out of fuel means a diversion
            if let Some(f) = ac.fuel_s.as_mut() {
                if matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::GoAround) && !auto_mode {
                    *f -= dt;
                    if *f <= 0.0 {
                        ac.fuel_s = None;
                        ac.phase = FlightPhase::Departed;
                        fuel_diverts += 1;
                        rep_delta -= 6.0;
                        events.push((LogKind::Incident, ac.radio_callsign.clone(), "Fuel critical — diverted to the alternate. Airline complaint filed.".to_string()));
                        calls.push((ac.radio_callsign.clone(), "MAYDAY", format!("Mayday, {} — fuel critical, we can't wait any longer, diverting to the alternate.", ac.radio_callsign)));
                        continue;
                    }
                }
            }
            // a stationary aircraft that is waiting on the tower: escalate while ignored
            let mut waiting_msg: Option<String> = None;
            match ac.phase {
                FlightPhase::HoldShort | FlightPhase::LineUpAndWait if !auto_mode && !ac.cleared_for_takeoff => {
                    waiting_msg = Some("holding for departure, request takeoff clearance".to_string());
                }
                FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce if !auto_mode && (!ac.taxi_cleared || !ac.hold_msg.is_empty()) => {
                    waiting_msg = Some(if !ac.hold_msg.is_empty() { ac.hold_msg.clone() } else if ac.phase == FlightPhase::TaxiToGate { "stopped clear of the runway, request taxi to the gate".to_string() } else { "request taxi".to_string() });
                }
                FlightPhase::AtGateTurnaround if !auto_mode && ac.turnaround_timer_s <= 0.0 && !ac.pushback_cleared => {
                    waiting_msg = Some("ready for pushback and start, request taxi clearance".to_string());
                }
                FlightPhase::InboundApproach | FlightPhase::FinalApproach if !auto_mode && !ac.cleared_to_land => {
                    let d = dist2d([ac.pos[0], ac.pos[2]], rw_a);
                    if let Some(f) = ac.fuel_s {
                        waiting_msg = Some(format!("minimum fuel, {:.0} seconds of reserve left — request priority landing", f.max(0.0)));
                    } else if d < 7000.0 {
                        waiting_msg = Some("on approach, request landing clearance".to_string());
                    }
                }
                _ => {}
            }
            if let Some(msg) = waiting_msg.as_deref() {
                ac.wait_s += dt;
                ac.nag_s += dt;
                let airborne = matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach);
                let period = if ac.fuel_s.is_some() { 9.0 } else if airborne { 14.0 } else { 28.0 } / impatience;
                if ac.nag_s >= period {
                    ac.nag_s = 0.0;
                    let tone = if ac.wait_s > 150.0 { "URGENT — passengers and crew are getting restless; " } else if ac.wait_s > 70.0 { "again, " } else { "" };
                    calls.push((ac.radio_callsign.clone(), "REQUEST", format!("Tower, {} {}{}", ac.radio_callsign, tone, msg)));
                    events.push((LogKind::Request, ac.radio_callsign.clone(), format!("{} ({:.0}s unanswered)", msg, ac.wait_s)));
                }
                if !airborne {
                    delay_acc += dt;
                    // every 45 s of neglect (shorter at higher difficulty) costs reputation
                    let step = 45.0 / impatience;
                    if (ac.wait_s % step) < dt && ac.wait_s > step {
                        rep_delta -= 1.0;
                        events.push((LogKind::Warning, ac.radio_callsign.clone(), format!("Delay penalty: waited {:.0}s without instruction", ac.wait_s)));
                    }
                }
            } else {
                ac.nag_s = 0.0;
                if !matches!(ac.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach) {
                    ac.wait_s = 0.0;
                }
            }

            match ac.phase {
                FlightPhase::InboundApproach | FlightPhase::FinalApproach => {
                    let v_app = ac.aircraft_type.approach_speed_kts();
                    if ac.orbit_s > 0.0 && ac.phase == FlightPhase::InboundApproach {
                        // a right-hand 360 at the current height: rate one turn scaled to ORBIT_S per circle
                        ac.orbit_s = (ac.orbit_s - dt).max(0.0);
                        ac.heading_deg = (ac.heading_deg + 360.0 / ORBIT_S * dt) % 360.0;
                        ac.bank_deg += (25.0 - ac.bank_deg) * (dt * 2.0).min(1.0);
                        ac.pitch_deg += (1.0 - ac.pitch_deg) * (dt * 2.0).min(1.0);
                        if ac.speed_restrict {
                            ac.speed_kts = (ac.speed_kts - 4.0 * dt).max(v_app);
                        }
                        let rad = ac.heading_deg.to_radians();
                        let speed_mps = ac.speed_kts * 0.5144;
                        ac.pos[0] += rad.sin() * speed_mps * dt;
                        ac.pos[2] -= rad.cos() * speed_mps * dt;
                    } else {
                        let speed_mps = ac.speed_kts * 0.5144;
                        let dist_to_thresh = dist2d([ac.pos[0], ac.pos[2]], rw_a);
                        // Auto-clear on landing screen showcase or if cleared
                        let desired_hdg = if rw.curved_approach && dist_to_thresh > 850.0 {
                            // Approach Checkerboard Hill waypoint northwest of Kai Tak threshold
                            let wp = [rw_a[0] - 900.0, rw_a[1] - 180.0];
                            heading_to([ac.pos[0], ac.pos[2]], wp)
                        } else {
                            heading_to([ac.pos[0], ac.pos[2]], rw_a)
                        };
                        let prev_hdg = ac.heading_deg;
                        ac.heading_deg = lerp_angle_deg(ac.heading_deg, desired_hdg, dt * 1.4);
                        let turn_rate = (ac.heading_deg - prev_hdg + 540.0) % 360.0 - 180.0;
                        ac.bank_deg = (turn_rate * 2.2).clamp(-28.0, 28.0);

                        let rad = ac.heading_deg.to_radians();
                        ac.pos[0] += rad.sin() * speed_mps * dt;
                        ac.pos[2] -= rad.cos() * speed_mps * dt;

                        let glide_rad = rw.steep_approach_deg.to_radians();
                        // glide to a point just short of the threshold, then flare gently onto the runway (no snap at touchdown)
                        let target_y = ((dist_to_thresh - 110.0).max(0.0) * glide_rad.tan()).max(0.0);
                        ac.pos[1] += (target_y - ac.pos[1]) * (dt * 2.0).min(1.0);
                        let flare = (1.0 - (dist_to_thresh / 420.0).clamp(0.0, 1.0)).powi(2);
                        let target_pitch = (-rw.steep_approach_deg + 1.5) * (1.0 - flare) + 4.0 * flare;
                        ac.pitch_deg += (target_pitch - ac.pitch_deg) * (dt * 2.5).min(1.0);

                        if dist_to_thresh < 2400.0 {
                            ac.phase = FlightPhase::FinalApproach;
                            ac.speed_kts = (ac.speed_kts - 12.0 * dt).max(ac.aircraft_type.approach_speed_kts());
                        }

                        if dist_to_thresh < 130.0 {
                            let fog_ok = self.state.weather != WeatherType::Fog || has_cat3 || auto_mode;
                            let rwy_blocked = !auto_mode && occupied.iter().any(|(id, ri, _)| *id != ac.id && *ri == ac.assigned_runway);
                            if rwy_blocked && ac.cleared_to_land {
                                events.push((LogKind::Warning, ac.radio_callsign.clone(), format!("Runway {} occupied — forced go-around", rw.designator_a)));
                                rep_delta -= 3.0;
                                ac.cleared_to_land = false;
                            }
                            if (ac.cleared_to_land || auto_mode) && fog_ok && !rwy_blocked {
                                ac.phase = FlightPhase::LandingRollout;
                                if ac.fuel_s.take().is_some() && !auto_mode {
                                    fuel_saves.push(ac.radio_callsign.clone());
                                }
                                if std::mem::take(&mut ac.spacing_fix) && !auto_mode {
                                    sequenced.push(ac.radio_callsign.clone());
                                }
                                ac.speed_restrict = false;
                                // keep the last metre of height: the main wheels settle onto the runway in the rollout (touchdown, not a snap)
                                ac.pos[1] = ac.pos[1].min(1.2);
                                ac.bank_deg = 0.0;
                                ac.smoke_timer = 2.4;
                            } else {
                                ac.phase = FlightPhase::GoAround;
                                ac.cleared_to_land = false;
                                ac.spacing_fix = false;
                                ac.speed_restrict = false;
                                ac.orbit_s = 0.0;
                                auto_goarounds.push((ac.radio_callsign.clone(), rw.designator_a.to_string()));
                                if !auto_mode {
                                    ac.go_arounds += 1;
                                    new_go_arounds += 1;
                                    rep_delta -= 2.0;
                                    events.push((LogKind::Warning, ac.radio_callsign.clone(), format!("Going around runway {} (no landing clearance) — go-around #{}", rw.designator_a, ac.go_arounds)));
                                    if let Some(f) = ac.fuel_s {
                                        rep_delta -= 2.0;
                                        events.push((LogKind::Warning, ac.radio_callsign.clone(), format!("Minimum-fuel aircraft sent around with {f:.0} s of reserve left")));
                                    }
                                    if ac.go_arounds >= 3 {
                                        events.push((LogKind::Incident, ac.radio_callsign.clone(), "Minimum fuel — diverting to alternate. Airline complaint filed.".to_string()));
                                        rep_delta -= 8.0;
                                        ac.phase = FlightPhase::Departed;
                                    }
                                }
                            }
                        }
                
                        // speed control outside final: slow to Vapp, or back up to the normal approach speed
                        if ac.phase == FlightPhase::InboundApproach {
                            if ac.speed_restrict {
                                ac.speed_kts = (ac.speed_kts - 4.0 * dt).max(v_app);
                            } else if ac.speed_kts < v_app + 35.0 {
                                ac.speed_kts = (ac.speed_kts + 3.0 * dt).min(v_app + 35.0);
                            }
                        }
                    }
                }
                FlightPhase::LandingRollout => {
                    // touchdown: sink onto the main wheels at ~1.1 m/s; the tyre-smoke timer only runs once the wheels are down
                    ac.pos[1] = (ac.pos[1] - 1.1 * dt).max(0.0);
                    let on_wheels = ac.pos[1] <= 0.02;
                    if on_wheels {
                        ac.smoke_timer = (ac.smoke_timer - dt).max(0.0);
                    }
                    // reverse thrust + spoilers + max braking down to 80 kt, then autobrake / idle reverse to taxi speed
                    let decel = if !on_wheels { 2.0 } else if ac.speed_kts > 80.0 { 17.0 } else { 7.0 };
                    ac.speed_kts = (ac.speed_kts - decel * dt).max(24.0);
                    let speed_mps = ac.speed_kts * 0.5144;
                    ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 4.0);
                    let rad = ac.heading_deg.to_radians();
                    ac.pos[0] += rad.sin() * speed_mps * dt;
                    ac.pos[2] -= rad.cos() * speed_mps * dt;
                    // nose stays up on the main wheels for ~2 s after touchdown, then derotates onto the nosewheel
                    let pitch_tgt = if on_wheels && ac.smoke_timer > 1.0 { 3.5 } else if on_wheels { 0.0 } else { 4.5 };
                    ac.pitch_deg += (pitch_tgt - ac.pitch_deg) * (dt * if pitch_tgt > 0.0 { 3.0 } else { 1.6 }).min(1.0);

                    if ac.speed_kts <= 28.0 || dist2d([ac.pos[0], ac.pos[2]], rw_b) < 280.0 {
                        let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                        ac.taxi_route = find_taxi_path(ap, &start_node, &ac.assigned_gate_id);
                        ac.taxi_step = 0;
                        ac.phase = FlightPhase::TaxiToGate;
                        ac.taxi_cleared = false;
                        ac.wait_s = 0.0;
                        ac.nag_s = 0.0;
                        ac.landing_lights = false;
                        events.push((LogKind::Info, ac.radio_callsign.clone(), format!("Landed runway {}, vacating — awaiting taxi instructions", rw.designator_a)));
                        if matches!(ac.emergency, EmergencyKind::EngineFire | EmergencyKind::MedicalEmergency) {
                            // stops clear of the runway and waits for the fire brigade / ambulance (resolved in step_crashes)
                            completed_movements.push((true, ac.radio_callsign.clone(), EmergencyKind::None));
                            ac.emergency_s = 0.0;
                        } else {
                            completed_movements.push((true, ac.radio_callsign.clone(), ac.emergency));
                            ac.emergency = EmergencyKind::None;
                        }
                    }
                }
                FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => {
                    if matches!(ac.emergency, EmergencyKind::EngineFire | EmergencyKind::MedicalEmergency) {
                        // crew stops the aircraft and waits for the emergency services
                        ac.speed_kts = 0.0;
                        ac.hold_msg = if ac.emergency == EmergencyKind::EngineFire {
                            "stopped with an engine fire, request the fire brigade".to_string()
                        } else {
                            "stopped with a medical emergency, request an ambulance".to_string()
                        };
                        continue;
                    }
                    if !auto_mode && !ac.taxi_cleared {
                        ac.speed_kts = 0.0;
                        continue;
                    }
                    ac.speed_kts = 18.0 * crew_mult;
                    ac.hold_msg.clear();
                    if !auto_mode && ac.taxi_step < ac.taxi_route.len() {
                        let next = ac.taxi_route[ac.taxi_step].clone();
                        let prev = if ac.taxi_step > 0 { Some(ac.taxi_route[ac.taxi_step - 1].clone()) } else { None };
                        let before_prev = if ac.taxi_step > 1 { Some(ac.taxi_route[ac.taxi_step - 2].clone()) } else { None };
                        let is_last = ac.taxi_step + 1 >= ac.taxi_route.len();
                        if let Some(pv) = &prev {
                            let entering_rwy = net.is_runway_edge(pv, &next) && before_prev.as_ref().map(|b| !net.is_runway_edge(b, pv)).unwrap_or(true);
                            let leaving_rwy = !net.is_runway_edge(pv, &next) && before_prev.as_ref().map(|b| net.is_runway_edge(b, pv)).unwrap_or(false);
                            if leaving_rwy {
                                ac.cross_cleared = false;
                            }
                            if entering_rwy && !is_last && ac.player_route && diff.crossing_clearance() && !ac.cross_cleared {
                                let rwl = net.label(pv, &next).unwrap_or("runway").to_string();
                                ac.speed_kts = 0.0;
                                ac.hold_msg = format!("holding short of runway {}, request to cross", rwl);
                                continue;
                            }
                        }
                        if let Some(h) = ac.hold_short_node.clone() {
                            if h == next {
                                let hp = net.pos.get(&h).copied().unwrap_or([ac.pos[0], ac.pos[2]]);
                                if dist2d([ac.pos[0], ac.pos[2]], hp) < 34.0 {
                                    ac.speed_kts = 0.0;
                                    ac.hold_msg = format!("holding short at {}, request to continue", h);
                                    continue;
                                }
                            }
                        }
                        // ground separation: never drive into an aircraft ahead, but never wait on each other for ever
                        let me = GroundSlot { id: ac.id, pos: [ac.pos[0], ac.pos[2]], hdg: ac.heading_deg, moving: true, holding: false, sep_wait: ac.sep_wait_s };
                        let blocked = ground_pos.iter().any(|o| ground_yields(&me, o));
                        if blocked {
                            ac.speed_kts = 0.0;
                            ac.sep_wait_s += dt;
                            if ac.sep_wait_s > 6.0 {
                                ground_blocked.push(ac.radio_callsign.clone());
                            }
                            // a taxi conflict left standing (nose to nose, blocked crossings) costs reputation every 60 s
                            if ground_conflicts && !auto_mode && ac.sep_wait_s > 60.0 && (ac.sep_wait_s % 60.0) < dt {
                                rep_delta -= 1.0;
                                events.push((LogKind::Warning, ac.radio_callsign.clone(), format!("Taxi conflict: held {:.0}s for traffic on the taxiway", ac.sep_wait_s)));
                            }
                            continue;
                        }
                        ac.sep_wait_s = 0.0;
                    }
                    if ac.taxi_step < ac.taxi_route.len() {
                        let target_id = &ac.taxi_route[ac.taxi_step];
                        if let Some(node) = ap.taxi_nodes.iter().find(|n| n.id == target_id) {
                            if ac.taxi_step > 0 {
                                ac.current_taxiway = taxiway_label_between(
                                    ap,
                                    &ac.taxi_route[ac.taxi_step - 1],
                                    target_id,
                                ).to_string();
                            }
                            let cur = [ac.pos[0], ac.pos[2]];
                            let is_stand = ac.phase == FlightPhase::TaxiToGate
                                && ac.taxi_step + 1 == ac.taxi_route.len()
                                && matches!(node.kind, crate::data::airports::TaxiNodeKind::Gate | crate::data::airports::TaxiNodeKind::RemoteStand);
                            // the stand node is where the nose wheel stops: park the fuselage centre behind it
                            let tgt = if is_stand {
                                let fw = ground::unit_fwd(node.heading_deg);
                                let back = ac.aircraft_type.length_m() * 0.34;
                                [node.pos[0] - fw[0] * back, node.pos[1] - fw[1] * back]
                            } else {
                                node.pos
                            };
                            let d = dist2d(cur, tgt);
                            if d < if is_stand { 0.8 } else { 14.0 } {
                                if is_stand {
                                    ac.heading_deg = node.heading_deg;
                                    ac.pos[0] = tgt[0];
                                    ac.pos[2] = tgt[1];
                                }
                                ac.taxi_step += 1;
                            } else {
                                if is_stand {
                                    ac.speed_kts = (d * 0.55).clamp(2.5, 18.0 * crew_mult);
                                }
                                let h = if is_stand && d < 30.0 { node.heading_deg } else { heading_to(cur, tgt) };
                                ac.heading_deg = lerp_angle_deg(ac.heading_deg, h, dt * 3.8);
                                let spd = ac.speed_kts * 0.5144;
                                if is_stand && d < 30.0 {
                                    // final approach: creep straight onto the parking spot while the nose swings square
                                    let step = (spd * dt).min(d);
                                    ac.pos[0] += (tgt[0] - cur[0]) / d * step;
                                    ac.pos[2] += (tgt[1] - cur[1]) / d * step;
                                } else {
                                    let rad = ac.heading_deg.to_radians();
                                    ac.pos[0] += rad.sin() * spd * dt;
                                    ac.pos[2] -= rad.cos() * spd * dt;
                                }
                            }
                        } else {
                            ac.taxi_step += 1;
                        }
                    } else if !auto_mode && !ac.route_final && matches!(ac.phase, FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway) {
                        // end of the player's route short of the destination: wait for further instructions
                        ac.speed_kts = 0.0;
                        ac.taxi_cleared = false;
                        ac.hold_msg = "at the end of the assigned route, request further taxi instructions".to_string();
                        continue;
                    } else {
                        ac.speed_kts = 0.0;
                        match ac.phase {
                            FlightPhase::TaxiToGate => {
                                ac.phase = FlightPhase::AtGateTurnaround;
                                ac.turnaround_timer_s = 70.0;
                            }
                            FlightPhase::TaxiToDeIce => {
                                ac.phase = FlightPhase::DeIcing;
                                ac.turnaround_timer_s = 10.0;
                            }
                            FlightPhase::TaxiToRunway => {
                                if ac.cleared_for_takeoff || auto_mode {
                                    ac.phase = FlightPhase::TakeoffRoll;
                                    ac.landing_lights = true;
                                } else if ac.cleared_line_up {
                                    ac.phase = FlightPhase::LineUpAndWait;
                                } else {
                                    ac.phase = FlightPhase::HoldShort;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                FlightPhase::AtGateTurnaround => {
                    ac.turnaround_timer_s = (ac.turnaround_timer_s - dt * crew_mult).max(0.0);
                    if ac.turnaround_timer_s <= 0.0 && (ac.pushback_cleared || auto_mode) {
                        events.push((LogKind::Info, ac.radio_callsign.clone(), "Pushback started".to_string()));
                        ac.wait_s = 0.0;
                        ac.phase = FlightPhase::Pushback;
                        // fallback timeout: if no tug can reach the stand the crew eventually pushes with a spare unit
                        ac.turnaround_timer_s = 70.0;
                    }
                }
                FlightPhase::Pushback => {
                    ac.turnaround_timer_s -= dt;
                    let stage_pushing = self.ground.vehicles.iter().any(|v| v.assigned_aircraft_id == Some(ac.id) && v.job == ground::VehJob::Pushing);
                    let done = self.ground.pushback_done.contains(&ac.id) || ac.turnaround_timer_s <= 0.0;
                    if stage_pushing {
                        let d = self
                            .ground
                            .vehicles
                            .iter()
                            .find(|v| v.assigned_aircraft_id == Some(ac.id) && v.job == ground::VehJob::Pushing)
                            .map(|v| v.speed_mps)
                            .unwrap_or(1.5);
                        let rad = ac.heading_deg.to_radians();
                        ac.pos[0] -= rad.sin() * d * dt;
                        ac.pos[2] += rad.cos() * d * dt;
                    }
                    if done && ac.player_route && !ac.taxi_route.is_empty() {
                        // the player already routed this departure: just follow the chosen taxiways
                        ac.taxi_step = ac.taxi_step.max(1);
                        ac.phase = FlightPhase::TaxiToRunway;
                    } else if done {
                        let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                        if ac.needs_deice && !ac.deiced {
                            if let Some(dn) = ap.deice_nodes().next() {
                                ac.taxi_route = find_taxi_path(ap, &start_node, dn.id);
                                ac.taxi_step = 0;
                                ac.phase = FlightPhase::TaxiToDeIce;
                                continue;
                            }
                        }
                        let target_node = rw.node_a;
                        ac.taxi_route = find_taxi_path(ap, &start_node, target_node);
                        ac.taxi_step = 0;
                        ac.phase = FlightPhase::TaxiToRunway;
                    }
                }
                FlightPhase::DeIcing => {
                    ac.turnaround_timer_s -= dt;
                    if ac.turnaround_timer_s <= 0.0 {
                        ac.deiced = true;
                        ac.needs_deice = false;
                        let start_node = nearest_node_id(ap, [ac.pos[0], ac.pos[2]], None);
                        ac.taxi_route = find_taxi_path(ap, &start_node, rw.node_a);
                        ac.taxi_step = 0;
                        ac.phase = FlightPhase::TaxiToRunway;
                    }
                }
                FlightPhase::HoldShort => {
                    if ac.cleared_for_takeoff || auto_mode {
                        ac.phase = FlightPhase::TakeoffRoll;
                        ac.landing_lights = true;
                    } else if ac.cleared_line_up {
                        ac.phase = FlightPhase::LineUpAndWait;
                    }
                }
                FlightPhase::LineUpAndWait => {
                    ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 3.0);
                    if ac.cleared_for_takeoff || auto_mode {
                        ac.phase = FlightPhase::TakeoffRoll;
                        ac.landing_lights = true;
                    }
                }
                FlightPhase::TakeoffRoll => {
                    ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 4.5);
                    // thrust-limited acceleration: brisk at first, easing off as the speed builds (~17 s to rotation speed)
                    ac.speed_kts += (12.0 - ac.speed_kts * 0.045).max(3.0) * dt;
                    let speed_mps = ac.speed_kts * 0.5144;
                    let rad = ac.heading_deg.to_radians();
                    ac.pos[0] += rad.sin() * speed_mps * dt;
                    ac.pos[2] -= rad.cos() * speed_mps * dt;
                    // rotation: nose comes up over the last 25 kt before lift-off
                    let rot_tgt = ((ac.speed_kts - 120.0) / 25.0).clamp(0.0, 1.0) * 12.0;
                    ac.pitch_deg += (rot_tgt - ac.pitch_deg) * (dt * 2.5).min(1.0);
                    if ac.speed_kts >= 145.0 {
                        ac.phase = FlightPhase::Climbout;
                        ac.gear_down = false;
                        ac.pitch_deg = 13.0;
                        liftoffs.push(ac.id);
                        if let Some(c) = ac.ctot_s.take() {
                            if !auto_mode {
                                slot_flown.push((ac.radio_callsign.clone(), c <= SLOT_EARLY_S));
                            }
                        }
                        completed_movements.push((false, ac.radio_callsign.clone(), ac.emergency));
                    }
                }
                FlightPhase::Climbout => {
                    ac.speed_kts = (ac.speed_kts + 16.0 * dt).min(250.0);
                    let speed_mps = ac.speed_kts * 0.5144;
                    let rad = ac.heading_deg.to_radians();
                    ac.pos[0] += rad.sin() * speed_mps * dt;
                    ac.pos[2] -= rad.cos() * speed_mps * dt;
                    // climb rate builds from 6 m/s at lift-off to 26 m/s as the aircraft cleans up
                    ac.pos[1] += (6.0 + ac.pos[1] * 0.9).min(26.0) * dt;
                    ac.pitch_deg += (12.0 - ac.pitch_deg) * (dt * 1.5).min(1.0);
                    if ac.pos[1] > 1400.0 || dist2d([ac.pos[0], ac.pos[2]], [0.0, 0.0]) > 8500.0 {
                        ac.phase = FlightPhase::Departed;
                    }
                }
                FlightPhase::GoAround => {
                    ac.speed_kts = 185.0;
                    ac.pitch_deg = 11.0;
                    let speed_mps = ac.speed_kts * 0.5144;
                    let rad = ac.heading_deg.to_radians();
                    ac.pos[0] += rad.sin() * speed_mps * dt;
                    ac.pos[2] -= rad.cos() * speed_mps * dt;
                    ac.pos[1] += 22.0 * dt;
                    if ac.pos[1] > 900.0 {
                        if !auto_mode && ac.go_arounds > 0 && ac.go_arounds < 3 {
                            // rejoin the pattern: the aircraft comes around for another try, still waiting on the tower
                            let dx = rw_a[0] - rw_b[0];
                            let dz = rw_a[1] - rw_b[1];
                            let l = (dx * dx + dz * dz).sqrt().max(1.0);
                            ac.pos[0] = rw_a[0] + dx / l * 6500.0;
                            ac.pos[2] = rw_a[1] + dz / l * 6500.0;
                            ac.pos[1] = 6500.0 * rw.steep_approach_deg.to_radians().tan();
                            ac.speed_kts = ac.aircraft_type.approach_speed_kts() + 20.0;
                            ac.heading_deg = heading_to([ac.pos[0], ac.pos[2]], rw_a);
                            ac.phase = FlightPhase::InboundApproach;
                            ac.cleared_to_land = false;
                            ac.wait_s = 0.0;
                            ac.nag_s = 0.0;
                            events.push((LogKind::Info, ac.radio_callsign.clone(), "Re-sequenced for another approach".to_string()));
                        } else {
                            ac.phase = FlightPhase::Departed;
                        }
                    }
                }
                FlightPhase::Departed => {}
            }
        }

        self.aircraft.retain(|a| a.phase != FlightPhase::Departed);

        self.ground_conflict_cd = (self.ground_conflict_cd - dt).max(0.0);
        if let Some(cs) = ground_blocked.first() {
            if self.ground_conflict_cd <= 0.0 {
                self.ground_conflict_cd = 30.0;
                let cs = cs.clone();
                self.state.log_event(LogKind::Warning, &cs, "Holding for traffic ahead on the taxiway — resolve the conflict (hold or re-route one of them)");
            }
        }
        self.handle_player_hits(player_hits, dt);
        self.drone_cd = (self.drone_cd - dt).max(0.0);
        if let Some(cs) = drone_hits.first().cloned() {
            if self.drone_cd <= 0.0 {
                self.drone_cd = 4.5;
                let swear = self.state.chat_engine.swearing_enabled;
                let pick = self.rng.gen_range(0..3);
                let text = if swear {
                    match pick {
                        0 => format!("{cs}: WHAT THE HELL?! There's a goddamn drone right on our nose — brakes, BRAKES, we're stopping!"),
                        1 => format!("{cs}: Tower, some idiot's drone is in our face! We've stopped — get that thing the f*** out of the movement area!"),
                        _ => format!("{cs}: DRONE! DRONE! Slamming the brakes — who the hell is flying that thing?!"),
                    }
                } else {
                    format!("{cs}: Tower, drone directly ahead — we are stopping immediately. Remove it from the movement area!")
                };
                self.state.push_caption(&cs, "DRONE", CaptionCategory::Emergency, text, 6.0);
                self.state.log_event(LogKind::Incident, &cs, "Drone strike hazard — aircraft stopped / aborted. Reputation penalty.");
                self.state.stats.incidents += 1;
                self.state.lose_reputation(1.5);
            }
        }

        if !auto_mode {
            // runway conflicts: a departure rolling while an arrival rolls out on the same strip
            let conflict = self.aircraft.iter().any(|a| {
                a.phase == FlightPhase::TakeoffRoll
                    && self.aircraft.iter().any(|b| b.id != a.id && b.phase == FlightPhase::LandingRollout && b.assigned_runway == a.assigned_runway
                        && dist2d([a.pos[0], a.pos[2]], [b.pos[0], b.pos[2]]) < 900.0)
            });
            self.incursion_cd = (self.incursion_cd - dt).max(0.0);
            if conflict && self.incursion_cd <= 0.0 {
                self.incursion_cd = 40.0;
                self.state.stats.incidents += 1;
                rep_delta -= 10.0;
                events.push((LogKind::Incident, "RWY".to_string(), "RUNWAY INCURSION — departure and arrival on the same runway. Incident report filed.".to_string()));
                calls.push(("TOWER".to_string(), "INCIDENT", "Runway incursion! Both aircraft reject / go around!".to_string()));
            }
            if rep_delta < 0.0 {
                self.state.lose_reputation(-rep_delta);
            } else if rep_delta > 0.0 {
                self.state.profile.reputation = (self.state.profile.reputation + rep_delta).clamp(0.0, 100.0);
            }
            self.state.stats.delays_s += delay_acc;
            self.state.stats.go_arounds += new_go_arounds;
            self.state.stats.incidents += fuel_diverts;
            for id in liftoffs {
                let Some(a) = self.aircraft.iter().find(|a| a.id == id) else { continue };
                let (cs, ty, rwy) = (a.radio_callsign.clone(), a.aircraft_type, a.assigned_runway);
                if let Some((s, leader)) = self.wake_wait(a) {
                    // rolled into the wake: a nasty roll upset just after lift-off
                    let serious = self.state.difficulty.level >= 0.2;
                    if serious {
                        self.state.stats.incidents += 1;
                    }
                    self.state.lose_reputation(if serious { 3.0 } else { 1.0 });
                    self.state.log_event(
                        if serious { LogKind::Incident } else { LogKind::Warning },
                        &cs,
                        format!("Wake turbulence encounter: departed {:.0} s too soon behind {leader}", s.ceil()),
                    );
                    self.state.push_paced_caption(&cs, "WAKE", CaptionCategory::Radio, format!("Tower, {cs}, we hit heavy wake right after rotation — that was rough. Give us more spacing behind the heavies."), 5.5, true, false);
                }
                if ty.is_heavy() || ty.is_super() {
                    let k = 0.6 + 0.6 * self.state.difficulty.level;
                    let total = if ty.is_super() { WAKE_SUPER_S } else { WAKE_HEAVY_S } * k;
                    self.wake.retain(|g| g.runway != rwy);
                    self.wake.push(WakeGap { runway: rwy, left_s: total, total_s: total, leader: cs, super_: ty.is_super() });
                }
            }
            for cs in fuel_saves {
                self.state.game_priority_landing(&cs);
            }
            for cs in sequenced {
                self.state.game_sequenced(&cs);
            }
            for (cs, on_time) in slot_flown {
                self.state.game_slot(&cs, on_time);
            }
            for id in slot_missed {
                let new_slot = self.rng.gen_range(150.0..210.0);
                if let Some(a) = self.aircraft.iter_mut().find(|a| a.id == id) {
                    a.ctot_s = Some(new_slot);
                    a.slot_misses += 1;
                    let cs = a.radio_callsign.clone();
                    let s = new_slot as u32;
                    self.state.lose_reputation(2.0);
                    self.state.log_event(LogKind::Warning, &cs, format!("Missed its departure slot. Flow control issued a new slot in {}:{:02}.", s / 60, s % 60));
                    self.state.push_paced_caption(&cs, "SLOT", CaptionCategory::Radio, format!("{cs}: Tower, we've missed our slot. New slot in {} minutes.", (s + 30) / 60), 5.0, true, false);
                }
            }
            for (k, cs, t) in events {
                self.state.log_event(k, &cs, t);
            }
            for (cs, badge, text) in calls {
                let cat = if badge == "INCIDENT" { CaptionCategory::Emergency } else { CaptionCategory::Radio };
                self.state.push_caption(&cs, badge, cat, text, 5.5);
            }
        }

        if self.state.mode != GameMode::Landing {
            let alt = self.state.altimeter_inhg;
            for (cs, rwy) in auto_goarounds {
                let msg = self.state.chat_engine.gen_clearance_readback(&mut self.rng, "GOAROUND", &cs, &rwy, "", alt);
                self.state.push_paced_caption(&cs, "GO AROUND", CaptionCategory::Radio, msg, 5.5, true, false);
            }
            for (is_landing, cs, emg) in completed_movements {
                self.state.record_movement(is_landing);
                self.state.game_movement(&cs, is_landing, emg != EmergencyKind::None);
                self.state.log_event(LogKind::Score, &cs, if is_landing { "Arrival complete (+movement)" } else { "Departure airborne — handed to departure control (+movement)" });
                if emg != EmergencyKind::None {
                    self.state.profile.total_emergencies_handled += 1;
                    self.active_disaster = None;
                    let clk = self.state.sim_clock_min();
                    self.state.captions.submit(crate::state::captions::TxRequest::new(&cs, "SAFE", CaptionCategory::Emergency, format!("{} safely handled emergency!", cs)).min_duration(5.0).clock(clk).silent());
                } else {
                    let facility = if is_landing { "ground" } else { "departure" };
                    self.radio_exchange(&cs, Instr::Handoff { facility: facility.to_string() }, true);
                }
            }
        }
    }

    /// Launch / recall the camera drone. It takes off from the tower balcony on the side the player faces and is flown
    /// like a real quadcopter (sim::drone) anywhere inside the airport geofence.
    pub fn toggle_drone(&mut self) {
        if self.tower.drone.active {
            self.tower.drone.active = false;
            self.state.push_caption("Drone", "DRONE", CaptionCategory::System, "Drone recalled — back at the tower.", 3.0);
            return;
        }
        if self.state.mode == GameMode::Landing || self.tower.cutscene != tower::CutsceneKind::None {
            return;
        }
        if self.tower.drone.lost_cd > 0.0 {
            let s = self.tower.drone.lost_cd.ceil() as i32;
            self.state.push_caption("Drone", "DRONE", CaptionCategory::System, format!("No drone available — the replacement is being prepared ({s} s)."), 3.0);
            return;
        }
        let ap = self.current_airport();
        let tw = &ap.towers[self.state.current_tower_idx % ap.towers.len()];
        let yr = self.tower.yaw_deg.to_radians();
        let r = tower::balcony_glass_r(tw.cab_radius_m) + tower::BALCONY_OUT_M * 0.55;
        let pos = [tw.pos[0] + yr.sin() * r, tw.cab_height_m + 1.1, tw.pos[2] - yr.cos() * r];
        self.tower.drone.launch(pos, self.tower.yaw_deg, self.tower.pitch_deg.min(0.0));
        self.state.game_feat(Feat::Drone);
        self.tower.computer_open = false;
        self.state.push_caption(
            "Drone",
            "DRONE",
            CaptionCategory::System,
            "Drone up from the balcony — W/S pitch, A/D roll, mouse turns and tilts the camera, Space / Ctrl climb and descend, Shift sport mode, B recall. It has inertia and a battery: keep clear of the aircraft!",
            7.0,
        );
    }

    /// Fly the drone one step and deal with a loss (aircraft strike, crash, flat battery).
    fn step_drone(&mut self, dt: f32) {
        let d = &mut self.tower.drone;
        d.lost_cd = (d.lost_cd - dt).max(0.0);
        if let Some((_, age)) = d.crash.as_mut() {
            *age += dt;
        }
        if !d.active || self.tower.cutscene != tower::CutsceneKind::None {
            return;
        }
        let ap = self.current_airport();
        let world = walk::static_world(ap);
        let wr = self.state.wind_dir_deg.to_radians();
        let ws = self.state.wind_speed_kts * 0.5144;
        let dw = drone::DroneWorld {
            aircraft: &self.aircraft,
            world: &world,
            towers: ap.towers,
            wind: [-wr.sin() * ws, wr.cos() * ws],
            t: self.tower.drone.age_s,
        };
        let loss = self.tower.drone.step(&dw, dt);
        let Some(loss) = loss else { return };
        let ap_icao = ap.icao;
        match loss {
            drone::DroneLoss::Aircraft { callsign, id, engine, fast } => {
                // a drone strike: the worst thing a controller's drone can do
                let swear = self.state.chat_engine.swearing_enabled;
                let ingested = engine && fast && self.rng.gen_bool(0.6);
                let text = if ingested {
                    format!("{callsign}: MAYDAY MAYDAY, we've ingested a drone in the engine — engine fire! {}", if swear { "Who the hell is flying that thing?!" } else { "Request emergency services." })
                } else if swear {
                    format!("{callsign}: Tower, we just HIT a drone! What the f*** was that doing here?! We'll need an inspection.")
                } else {
                    format!("{callsign}: Tower, we've struck a drone. Request an inspection of the airframe.")
                };
                self.state.push_caption(&callsign, "DRONE STRIKE", CaptionCategory::Emergency, text, 7.0);
                self.state.log_event(LogKind::Incident, &callsign, "Drone strike — your drone hit the aircraft and was destroyed. Heavy reputation penalty.");
                self.state.stats.incidents += 1;
                self.state.lose_reputation(15.0);
                if ingested {
                    if let Some(ac) = self.aircraft.iter_mut().find(|a| a.id == id) {
                        if ac.emergency == EmergencyKind::None {
                            ac.emergency = EmergencyKind::EngineFire;
                            ac.squawk = 7700;
                        }
                    }
                }
            }
            drone::DroneLoss::Building => {
                self.state.push_caption("Drone", "DRONE LOST", CaptionCategory::System, "The drone flew into a building and broke up. A replacement will be ready shortly.", 5.0);
            }
            drone::DroneLoss::HardLanding => {
                self.state.push_caption("Drone", "DRONE LOST", CaptionCategory::System, "The drone hit the ground too hard. A replacement will be ready shortly.", 5.0);
            }
            drone::DroneLoss::Battery => {
                self.state.push_caption("Drone", "DRONE LOST", CaptionCategory::System, "The battery ran flat and the drone fell out of the sky.", 5.0);
            }
        }
        let _ = ap_icao;
    }

    pub fn look_at_aircraft(&mut self, ac_id: u32) {
        if !self.aircraft.iter().any(|a| a.id == ac_id) {
            return;
        }
        self.tower.tracking_ac = Some(ac_id);
        self.tower.binoculars_zoom = true;
        self.aim_at_tracked();
    }

    /// Release the tracking camera: back to free look with the normal field of view.
    pub fn stop_tracking(&mut self) {
        self.tower.tracking_ac = None;
        self.tower.binoculars_zoom = false;
    }

    /// Point the cab camera at the tracked aircraft (called on start and every tick while tracking).
    fn aim_at_tracked(&mut self) {
        let Some(id) = self.tower.tracking_ac else { return };
        let Some(ac) = self.aircraft.iter().find(|a| a.id == id) else {
            self.stop_tracking();
            return;
        };
        let (apos, _) = (ac.pos, 0);
        let ap = self.current_airport();
        let tw = &ap.towers[self.state.current_tower_idx % ap.towers.len()];
        let eye_y = if self.tower.seated_in_chair { 1.28 } else { 1.68 };
        let ex = tw.pos[0] + self.tower.player_local_pos[0];
        let ey = tw.cab_height_m + eye_y;
        let ez = tw.pos[2] + self.tower.player_local_pos[2];
        let dx = apos[0] - ex;
        let dy = (apos[1] + 5.0) - ey;
        let dz = apos[2] - ez;
        let horiz = (dx * dx + dz * dz).sqrt().max(0.1);
        self.tower.yaw_deg = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
        if self.tower.seated_in_chair {
            self.tower.chair_spin_deg = 0.0;
        }
        self.tower.pitch_deg = dy.atan2(horiz).to_degrees().clamp(-72.0, 68.0);
    }

    pub fn ui_snapshot(&self) -> UiSnapshot {
        self.ui_snapshot_with_aspect(16.0 / 9.0)
    }

    pub fn ui_snapshot_with_aspect(&self, aspect: f32) -> UiSnapshot {
        let ap = self.current_airport();
        let (cam_pos, look_at, fov_deg, roll_deg) = if self.state.mode == GameMode::Landing {
            ([0.0_f32, 175.0, 560.0], [0.0_f32, 12.0, 0.0], 54.0, 0.0)
        } else {
            self.tower.camera_world_pose(ap, self.state.current_tower_idx)
        };
        let safe_aspect = aspect.clamp(0.4, 4.0);
        let proj = Mat4::perspective_rh(fov_deg.to_radians(), safe_aspect, 0.25, 18000.0);
        let cam_v = Vec3::from(cam_pos);
        let look_v = Vec3::from(look_at);
        let fwd = (look_v - cam_v).normalize_or_zero();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let base_up = right.cross(fwd).normalize_or_zero();
        let rr = roll_deg.to_radians();
        let cam_up = if right.length_squared() > 0.001 && roll_deg.abs() > 0.001 {
            (base_up * rr.cos() + right * rr.sin()).normalize_or_zero()
        } else {
            Vec3::Y
        };
        let view = Mat4::look_at_rh(cam_v, look_v, cam_up);
        let view_proj = proj * view;
        let ch_title = if self.state.mode == GameMode::Story {
            crate::state::story::get_chapter(self.state.profile.story_chapter)
                .map(|c| c.title.to_string())
        } else {
            None
        };
        let shift_target = if self.state.mode == GameMode::Story {
            crate::state::story::get_chapter(self.state.profile.story_chapter)
                .map(|c| c.target_movements)
        } else {
            None
        };
        let h = self.state.time_of_day_hours as u32 % 24;
        let m = ((self.state.time_of_day_hours.fract()) * 60.0) as u32;

        let mut unlocked: Vec<String> = self.state.profile.unlocked_airports.iter().cloned().collect();
        unlocked.sort();
        let upgrades: Vec<(UpgradeId, u8)> = crate::state::upgrades::UPGRADES
            .iter()
            .map(|u| (u.id, self.state.profile.upgrade_level(u.id)))
            .collect();

        let ac_snaps: Vec<AircraftSnapshot> = self
            .aircraft
            .iter()
            .map(|ac| {
                let target_w = Vec3::new(ac.pos[0], ac.pos[1] + 9.0, ac.pos[2]);
                let dist_m = (target_w - cam_v).length();
                let clip = view_proj * Vec4::new(target_w.x, target_w.y, target_w.z, 1.0);
                let screen_pos = if clip.w > 0.25 {
                    let nx = clip.x / clip.w;
                    let ny = clip.y / clip.w;
                    let nz = clip.z / clip.w;
                    if (-0.98..=0.98).contains(&nx) && (-0.98..=0.98).contains(&ny) && (0.0..=1.0).contains(&nz) {
                        Some([nx * 0.5 + 0.5, 0.5 - ny * 0.5])
                    } else {
                        None
                    }
                } else {
                    None
                };
                let needs_action = ac.emergency != EmergencyKind::None
                    || (ac.phase == FlightPhase::FinalApproach && !ac.cleared_to_land)
                    || (matches!(ac.phase, FlightPhase::HoldShort | FlightPhase::LineUpAndWait) && !ac.cleared_for_takeoff)
                    || (ac.phase == FlightPhase::AtGateTurnaround && ac.turnaround_timer_s <= 0.5);
                AircraftSnapshot {
                    id: ac.id,
                    callsign: ac.callsign.clone(),
                    radio_callsign: ac.radio_callsign.clone(),
                    airline_name: ac.airline_name.clone(),
                    aircraft_type: ac.aircraft_type.label().to_string(),
                    is_cargo: ac.is_cargo,
                    phase: ac.phase,
                    x: ac.pos[0],
                    y_ft: (ac.pos[1] * 3.28084) as i32,
                    z: ac.pos[2],
                    heading_deg: ac.heading_deg.round() as i32,
                    speed_kts: ac.speed_kts.round() as i32,
                    runway_name: ap.runways[ac.assigned_runway % ap.runways.len()].name.to_string(),
                    gate_id: ac.assigned_gate_id.clone(),
                    current_taxiway: ac.current_taxiway.clone(),
                    cleared_to_land: ac.cleared_to_land,
                    cleared_for_takeoff: ac.cleared_for_takeoff,
                    cleared_line_up: ac.cleared_line_up,
                    hold_short: ac.hold_short,
                    needs_deice: ac.needs_deice,
                    deiced: ac.deiced,
                    squawk: ac.squawk,
                    emergency: ac.emergency,
                    screen_pos,
                    dist_m,
                    needs_action,
                }
            })
            .collect();

        let runways = ap
            .runways
            .iter()
            .enumerate()
            .map(|(i, r)| (i, r.name.to_string(), r.heading_deg, r.center, r.length_m))
            .collect();

        let cmeta = self.tower.cutscene_meta(ap, self.state.current_tower_idx);

        UiSnapshot {
            mode: self.state.mode,
            airport_icao: ap.icao.to_string(),
            airport_name: ap.name.to_string(),
            airport_city: ap.city.to_string(),
            airport_country: ap.country.to_string(),
            famous_for: ap.famous_for.to_string(),
            has_shuttle: ap.has_shuttle(),
            current_tower_name: ap.towers[self.state.current_tower_idx % ap.towers.len()].name.to_string(),
            tower_count: ap.towers.len(),
            current_tower_idx: self.state.current_tower_idx,
            time_of_day_hours: self.state.time_of_day_hours,
            time_str: format!("{:02}:{:02}L", h, m),
            shift_period: self.state.shift_period,
            shift_movements: self.state.shift_movements,
            shift_target,
            story_chapter: self.state.profile.story_chapter,
            story_title: ch_title,
            story_completed: self.state.profile.story_completed,
            story_ending_triggered: self.state.story_ending_triggered,
            weather: self.state.weather,
            wind_dir_deg: self.state.wind_dir_deg as i32,
            wind_speed_kts: self.state.wind_speed_kts as i32,
            visibility_m: self.state.visibility_m as i32,
            atis_letter: self.state.atis_letter.to_string(),
            altimeter_inhg: self.state.altimeter_inhg,
            rank: self.state.profile.rank.clone(),
            xp: self.state.profile.xp,
            budget: self.state.profile.budget,
            reputation: self.state.profile.reputation,
            alertness: self.state.profile.alertness,
            unlocked_airports: unlocked,
            upgrades,
            focused_prompt: if self.player.is_away() {
                self.player.prompt.clone()
            } else {
                self.world_prompt().or_else(|| self.tower.focused_interactable.map(|id| id.prompt().to_string()))
            },
            focused_id: if self.player.is_away() { None } else { self.tower.focused_interactable },
            computer_open: self.tower.computer_open,
            computer_zoom: self.tower.computer_zoom,
            computer_screen: if self.tower.computer_zoom > 0.01 && self.state.mode != GameMode::Landing {
                TowerSim::project_main_screen(&ap.towers[self.state.current_tower_idx % ap.towers.len()], view_proj)
            } else {
                None
            },
            seated_in_chair: self.tower.seated_in_chair,
            binoculars_zoom: self.tower.binoculars_zoom,
            light_gun_label: self.tower.light_gun_color.label().to_string(),
            cutscene: self.tower.cutscene,
            cutscene_progress: cmeta.progress,
            cutscene_fade: cmeta.fade,
            cutscene_shot_idx: cmeta.shot_idx,
            cutscene_shot_tag: cmeta.shot_tag.to_string(),
            cutscene_title: cmeta.title,
            cutscene_subtitle: cmeta.subtitle,
            cutscene_elapsed_s: self.tower.cutscene_t,
            cutscene_total_s: self.tower.cutscene_duration,
            cutscene_shot_count: cmeta.shot_count,
            cutscene_shot_k: cmeta.shot_k,
            cutscene_shot_time_s: cmeta.shot_time_s,
            cutscene_shot_dur_s: cmeta.shot_dur_s,
            cutscene_cuts: cmeta.cuts,
            cutscene_lower_third: cmeta.lower_third,
            cutscene_title_card: cmeta.title_card,
            cutscene_end_card: cmeta.end_card,
            cutscene_shimmer: cmeta.shimmer,
            active_disaster: self.active_disaster.as_ref().map(|d| d.kind.title().to_string()),
            active_captions: self.state.captions.active.clone(),
            caption_history: self.state.captions.history.iter().cloned().collect(),
            aircraft: ac_snaps,
            runways,
            total_landings: self.state.profile.total_landings,
            total_takeoffs: self.state.profile.total_takeoffs,
            total_emergencies_handled: self.state.profile.total_emergencies_handled,
            total_bags_rescued: self.state.profile.total_bags_rescued,
            swearing_enabled: self.state.profile.swearing_enabled,
            backend_name: self.backend_name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn astar_finds_routes_and_sim_runs() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(18.0), Some(WeatherType::Clear));
        assert!(!sim.aircraft.is_empty());
        let ap = sim.current_airport();
        let gate = ap.gate_nodes().next().expect("gate").id;
        let route = find_taxi_path(ap, gate, ap.runways[0].node_a);
        assert!(route.len() >= 3, "Expected valid taxi route at KSFO: {:?}", route);

        for _ in 0..300 {
            sim.tick(0.05);
        }
        assert!(!sim.ground.vehicles.is_empty());
        let snap = sim.ui_snapshot();
        assert_eq!(snap.airport_icao, "KSFO");
    }

    #[test]
    fn tug_pushes_back_and_crews_load_bags() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        let (mut pushed, mut loaded, mut max_bags_moved) = (false, false, 0u32);
        for _ in 0..24_000 {
            sim.tick(0.1);
            // the player must clear pushbacks: approve any aircraft waiting at the gate
            let ready: Vec<u32> = sim
                .aircraft
                .iter()
                .filter(|a| a.phase == FlightPhase::AtGateTurnaround && a.turnaround_timer_s <= 0.0 && !a.pushback_cleared)
                .map(|a| a.id)
                .collect();
            for id in ready {
                let _ = sim.issue_command(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: 0 });
            }
            let landed: Vec<u32> = sim.aircraft.iter().filter(|a| a.phase == FlightPhase::TaxiToGate && !a.taxi_cleared).map(|a| a.id).collect();
            for id in landed {
                let _ = sim.issue_command(AtcCommand::TaxiToGate { aircraft_id: id });
            }
            let inbound: Vec<u32> = sim.aircraft.iter().filter(|a| matches!(a.phase, FlightPhase::FinalApproach | FlightPhase::InboundApproach) && !a.cleared_to_land).map(|a| a.id).collect();
            for id in inbound {
                let _ = sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: None });
            }
            for v in &sim.ground.vehicles {
                if v.job == ground::VehJob::Pushing {
                    pushed = true;
                }
                if v.kind == GroundVehicleKind::BaggageTractor && v.job == ground::VehJob::Working && v.bags > 0 {
                    loaded = true;
                    max_bags_moved = max_bags_moved.max(v.bags);
                }
            }
            if pushed && loaded {
                break;
            }
        }
        assert!(loaded, "baggage crews never worked an aircraft");
        assert!(pushed, "tug never pushed an aircraft back");
    }

    #[test]
    fn player_can_walk_out_onto_the_balcony() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        let r = sim.current_airport().towers[0].cab_radius_m;
        sim.tower.player_local_pos = [0.0, 1.68, 0.0];
        sim.tower.yaw_deg = tower::BALCONY_DOOR_DEG; // face the door
        for _ in 0..400 {
            sim.tower.move_player(1.0, 0.0, 0.0, 0.0, r, 0.02);
        }
        let (x, z) = (sim.tower.player_local_pos[0], sim.tower.player_local_pos[2]);
        let edge_r = (r * 0.84).max(4.4);
        assert!(x > edge_r + 0.5, "never reached the balcony: x={x} z={z} edge={edge_r}");
        assert!(tower::balcony_walkable(r, x, z));
    }

    #[test]
    fn player_glides_round_the_balcony_along_the_railing() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        let r = sim.current_airport().towers[0].cab_radius_m;
        let mid = (tower::balcony_glass_r(r) + 0.6 + tower::balcony_outer_r(r) - 0.4) * 0.5;
        let b = tower::BALCONY_DOOR_DEG.to_radians();
        sim.tower.player_local_pos = [b.sin() * mid, 1.68, -b.cos() * mid];
        // walk diagonally into the railing: the step should keep its tangential part and carry us round the ring
        sim.tower.yaw_deg = tower::BALCONY_DOOR_DEG + 45.0;
        let mut steps = 0;
        for _ in 0..150 {
            sim.tower.move_player(1.0, 0.0, 0.0, 0.0, r, 0.02);
            sim.tick(0.0);
            steps += sim.player.audio_events.drain(..).filter(|e| matches!(e, player::AudioEvent::Footstep { surface: walk::Surface::Metal, .. })).count();
        }
        let (x, z) = (sim.tower.player_local_pos[0], sim.tower.player_local_pos[2]);
        assert!(tower::balcony_walkable(r, x, z));
        let moved_deg = (x.atan2(-z).to_degrees() - tower::BALCONY_DOOR_DEG).rem_euclid(360.0);
        assert!(moved_deg > 15.0 && moved_deg < 180.0, "stuck at the railing: moved {moved_deg} deg round the ring");
        assert!((x * x + z * z).sqrt() > tower::balcony_outer_r(r) - 0.6, "should be riding the railing");
        assert!(steps >= 4, "footsteps on the grating: {steps}");
    }

    #[test]
    fn fire_brigade_puts_out_a_ground_engine_fire() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        let id = sim.aircraft.iter().find(|a| a.pos[1] < 1.0).map(|a| a.id).expect("ground aircraft");
        {
            let a = sim.aircraft.iter_mut().find(|a| a.id == id).unwrap();
            a.phase = FlightPhase::TaxiToRunway;
            a.emergency = EmergencyKind::EngineFire;
        }
        assert!(sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: id }).is_err(), "no takeoff with a fire on board");
        sim.issue_command(AtcCommand::DispatchArff { aircraft_id: Some(id) }).expect("dispatch");
        let handled0 = sim.state.profile.total_emergencies_handled;
        for _ in 0..(140 * 10) {
            sim.tick(0.1);
            if sim.aircraft.iter().find(|a| a.id == id).map(|a| a.emergency == EmergencyKind::None).unwrap_or(true) {
                break;
            }
        }
        let a = sim.aircraft.iter().find(|a| a.id == id).expect("aircraft still there");
        assert_eq!(a.emergency, EmergencyKind::None, "fire brigade should have put the fire out");
        assert_eq!(sim.state.profile.total_emergencies_handled, handled0 + 1);
    }

    #[test]
    fn unresolved_engine_fire_crashes_and_arff_responds() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        // park an engine-fire aircraft in the air on a long loop so it can never land
        let id = sim.aircraft.iter().map(|a| a.id).max().unwrap();
        {
            let a = sim.aircraft.iter_mut().find(|a| a.id == id).unwrap();
            a.phase = FlightPhase::Climbout;
            a.pos = [-3000.0, 600.0, 2000.0];
            a.emergency = EmergencyKind::EngineFire;
        }
        let rep0 = sim.state.profile.reputation;
        for _ in 0..(180 * 10) {
            if let Some(a) = sim.aircraft.iter_mut().find(|a| a.id == id) {
                a.pos = [-3000.0, 600.0, 2000.0]; // hold it aloft (stands in for repeated go-arounds)
                a.phase = FlightPhase::Climbout;
            }
            sim.tick(0.1);
            if !sim.crash_sites.is_empty() {
                break;
            }
        }
        assert_eq!(sim.crash_sites.len(), 1, "unresolved engine fire must end in a crash");
        assert!(sim.aircraft.iter().all(|a| a.id != id), "crashed aircraft is removed");
        assert!(sim.state.profile.reputation < rep0 - 20.0);
        assert!(sim.crash_sites[0].fire > 0.9);
        // ARFF tenders head for the wreck and put the fire out
        for _ in 0..(400 * 10) {
            sim.tick(0.1);
        }
        let c = &sim.crash_sites.first();
        assert!(c.map(|c| c.fire < 1.0).unwrap_or(true), "fire trucks should be fighting the blaze");
    }

    fn drone_sim() -> Simulation {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        sim.aircraft.clear();
        sim.state.wind_speed_kts = 10.0;
        sim.state.wind_dir_deg = 280.0; // the drone drifts with the wind: keep it fixed for the numbers below
        sim.toggle_drone();
        assert!(sim.tower.drone.active);
        sim
    }

    fn fly(sim: &mut Simulation, secs: f32, stick: [f32; 2], up: f32) {
        let n = (secs / 0.02) as usize;
        for _ in 0..n {
            sim.tower.drone.stick = stick;
            sim.tower.drone.up = up;
            sim.step_drone(0.02);
            if !sim.tower.drone.active {
                break;
            }
        }
    }

    #[test]
    fn drone_has_inertia_brakes_and_holds_height() {
        let mut sim = drone_sim();
        // climb clear of the tower, then head out over the field
        fly(&mut sim, 6.0, [0.0, 0.0], 1.0);
        let y0 = sim.tower.drone.pos[1];
        assert!(y0 > sim.current_airport().towers[0].cab_height_m + 20.0, "climbed to {y0}");
        fly(&mut sim, 0.3, [1.0, 0.0], 0.0);
        let early = sim.tower.drone.vel[0].hypot(sim.tower.drone.vel[2]);
        assert!(early < 3.5, "no inertia: {early} m/s after 0.3 s");
        assert!(sim.tower.drone.tilt[0] > 5.0, "should lean into the move");
        fly(&mut sim, 6.0, [1.0, 0.0], 0.0);
        let cruise = sim.tower.drone.vel[0].hypot(sim.tower.drone.vel[2]);
        assert!((8.0..14.0).contains(&cruise), "cruise {cruise}");
        // release: it tilts back and stops within a few seconds, and kept its height throughout
        fly(&mut sim, 4.0, [0.0, 0.0], 0.0);
        let after = sim.tower.drone.vel[0].hypot(sim.tower.drone.vel[2]);
        assert!(after < 1.5, "still moving at {after} m/s");
        assert!((sim.tower.drone.pos[1] - y0).abs() < 2.0, "height drifted {} -> {}", y0, sim.tower.drone.pos[1]);
        assert!(sim.tower.drone.active && sim.tower.drone.battery < 1.0);
    }

    #[test]
    fn drone_respects_ceiling_and_geofence() {
        let mut sim = drone_sim();
        fly(&mut sim, 40.0, [0.0, 0.0], 1.0);
        assert!(sim.tower.drone.pos[1] <= drone::CEILING + 1.5, "above the ceiling: {}", sim.tower.drone.pos[1]);
        assert!(sim.tower.drone.warn & drone::WARN_ALT != 0);
        // fly in one direction for a long time: it stops at the edge of airport territory
        fly(&mut sim, 400.0, [1.0, 0.0], 0.0);
        let b = walk::static_world(sim.current_airport()).bounds;
        let p = sim.tower.drone.pos;
        let m = drone::FENCE_MARGIN + 30.0;
        assert!(p[0] > b[0] - m && p[0] < b[2] + m && p[2] > b[1] - m && p[2] < b[3] + m, "left the fence: {p:?}");
    }

    #[test]
    fn drone_flown_into_an_aircraft_is_destroyed() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        let ac = sim.aircraft.iter().find(|a| a.phase == FlightPhase::AtGateTurnaround || a.phase == FlightPhase::TaxiToRunway).expect("an aircraft").clone();
        let rep0 = sim.state.profile.reputation;
        // hover beside the fuselage and drift into it
        let h = ac.heading_deg.to_radians();
        let (rx, rz) = (h.cos(), h.sin());
        let y = ac.pos[1] + (ac.aircraft_type.length_m() * 0.075).clamp(1.2, 6.0);
        sim.tower.drone.launch([ac.pos[0] + rx * 12.0, y, ac.pos[2] + rz * 12.0], (ac.heading_deg + 90.0) % 360.0, 0.0);
        sim.state.wind_speed_kts = 0.0;
        // yaw faces the aircraft: heading + 90 points right, so fly backwards (toward -right of the drone) .. simply
        // command a sideways velocity toward the aircraft in world terms by flying "backward"
        fly(&mut sim, 6.0, [-1.0, 0.0], 0.0);
        assert!(!sim.tower.drone.active, "drone should have hit the aircraft");
        assert!(sim.tower.drone.lost_cd > 0.0 && sim.tower.drone.crash.is_some());
        assert!(sim.state.profile.reputation < rep0);
        // and a replacement is not available straight away
        sim.toggle_drone();
        assert!(!sim.tower.drone.active);
    }

    #[test]
    fn drone_in_the_way_stops_a_taxiing_aircraft() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        let id = sim.aircraft.iter().find(|a| a.phase == FlightPhase::TaxiToRunway).map(|a| a.id).expect("taxiing aircraft");
        let p = sim.aircraft.iter().find(|a| a.id == id).unwrap().pos;
        // hovering a few metres off the ground just ahead of the nose (close enough to scare the crew, clear of the airframe)
        let ahead = |a: &aircraft::Aircraft| {
            let h = a.heading_deg.to_radians();
            let k = a.aircraft_type.length_m() * 0.5 + 12.0;
            [a.pos[0] + h.sin() * k, a.pos[1] + 3.0, a.pos[2] - h.cos() * k]
        };
        sim.tower.drone.launch(ahead(sim.aircraft.iter().find(|a| a.id == id).unwrap()), 0.0, 0.0);
        let _ = p;
        let before = sim.aircraft.iter().find(|a| a.id == id).unwrap().pos;
        for _ in 0..60 {
            sim.tower.drone.pos = ahead(sim.aircraft.iter().find(|a| a.id == id).unwrap());
            sim.tower.drone.vel = [0.0; 3];
            sim.tick(0.05);
        }
        assert!(sim.tower.drone.active, "drone must not have been lost");
        let a = sim.aircraft.iter().find(|a| a.id == id).unwrap();
        assert!(a.speed_kts < 0.5, "aircraft kept moving");
        assert!((a.pos[0] - before[0]).hypot(a.pos[2] - before[2]) < 3.0);
        assert!(sim.state.log.iter().any(|e| e.text.contains("Drone")));
    }

    #[test]
    fn hard_difficulty_requires_player_chosen_taxi_route() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        sim.state.difficulty.level = 0.85;
        assert!(!sim.taxinet.hold_short.is_empty(), "KSFO should have hold-short points");
        assert!(sim.taxinet.gates.len() > 20);
        let id = sim.aircraft.iter().find(|a| a.phase == FlightPhase::AtGateTurnaround).map(|a| a.id).expect("parked aircraft");
        assert!(sim.issue_command(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: 0 }).is_err(), "auto taxi must be refused on hard");
        let (gate_pos, rwy_node) = {
            let a = sim.aircraft.iter().find(|a| a.id == id).unwrap();
            ([a.pos[0], a.pos[2]], sim.current_airport().runways[a.assigned_runway].node_a.to_string())
        };
        let start = sim.taxinet.nearest(gate_pos, true).unwrap();
        let path = find_taxi_path(sim.current_airport(), &start, &rwy_node);
        assert!(path.len() > 3, "no path from the gate to the runway");
        let msg = sim.issue_command(AtcCommand::TaxiRoute { aircraft_id: id, nodes: path.clone(), hold_short: None }).expect("route accepted");
        assert!(msg.contains("taxi via"), "{msg}");
        // a broken route is rejected
        assert!(sim.issue_command(AtcCommand::TaxiRoute { aircraft_id: id, nodes: vec![path[0].clone(), path[path.len() - 1].clone()], hold_short: None }).is_err());
        let p0 = sim.aircraft.iter().find(|a| a.id == id).unwrap().pos;
        for _ in 0..4000 {
            sim.tick(0.1);
            // answer crossing requests so the test can drive on
            let ids: Vec<u32> = sim.aircraft.iter().filter(|a| a.hold_msg.contains("cross")).map(|a| a.id).collect();
            for i in ids {
                let _ = sim.issue_command(AtcCommand::CrossRunway { aircraft_id: i });
            }
        }
        let a = sim.aircraft.iter().find(|a| a.id == id);
        let moved = a.map(|a| (a.pos[0] - p0[0]).hypot(a.pos[2] - p0[2]) > 60.0).unwrap_or(true);
        assert!(moved, "aircraft never followed the chosen route");
    }

    #[test]
    fn difficulty_scales_traffic() {
        let mut easy = Simulation::new();
        easy.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        easy.state.difficulty.level = 0.0;
        let mut hard = Simulation::new();
        hard.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        hard.state.difficulty.level = 1.0;
        let (mut ne, mut nh) = (0usize, 0usize);
        for _ in 0..6000 {
            easy.tick(0.1);
            hard.tick(0.1);
            ne = ne.max(easy.aircraft.len());
            nh = nh.max(hard.aircraft.len());
        }
        assert!(nh > ne, "hard {nh} should exceed easy {ne}");
    }

    #[test]
    fn relief_colleague_works_traffic_and_can_blow_up() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        sim.tower.cutscene = tower::CutsceneKind::None;
        assert!(sim.take_back().is_err());
        sim.hand_over(1).expect("handover");
        assert!(sim.relief.active);
        assert!(sim.hand_over(0).is_err());
        for _ in 0..30_000 {
            sim.tick(0.1);
        }
        assert!(sim.relief.handled > 0, "colleague never issued a clearance");
        // the player never came back: any crisis must have resolved into a recorded blunder or still be pending
        let log_has_trouble = sim.state.log.iter().any(|e| e.text.contains("in trouble") || e.text.contains("on YOUR record"));
        assert!(log_has_trouble || sim.relief.skill > 0.8, "no trouble ever recorded for skill {}", sim.relief.skill);
        sim.take_back().expect("take back");
        assert!(!sim.relief.active);
    }

    #[test]
    fn multi_tower_shuttle_switches_tower() {
        let mut sim = Simulation::new();
        sim.start_freeform("KATL", Some(14.0), Some(WeatherType::Clear));
        assert!(sim.current_airport().has_shuttle());
        assert_eq!(sim.state.current_tower_idx, 0);
        sim.call_shuttle();
        assert_eq!(sim.tower.cutscene, CutsceneKind::TowerShuttle);
        for _ in 0..560 {
            sim.tick(0.05);
        }
        assert_eq!(sim.tower.cutscene, CutsceneKind::None);
        assert_eq!(sim.state.current_tower_idx, 1);
    }

    #[test]
    fn cutscene_multi_shot_progression_and_handoff() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(17.5), Some(WeatherType::Clear));
        assert_eq!(sim.tower.cutscene, CutsceneKind::TowerEntry);

        let mut seen_shots = Vec::new();
        for _ in 0..900 {
            let snap = sim.ui_snapshot();
            if snap.cutscene != CutsceneKind::None && !seen_shots.contains(&snap.cutscene_shot_idx) {
                seen_shots.push(snap.cutscene_shot_idx);
            }
            let ap = sim.current_airport();
            let (p, l, fov, roll) = sim.tower.camera_world_pose(ap, sim.state.current_tower_idx);
            assert!(p.iter().all(|v| v.is_finite()) && l.iter().all(|v| v.is_finite()));
            assert!(fov > 5.0 && fov < 90.0 && roll.is_finite());
            sim.tick(0.05);
        }
        assert_eq!(seen_shots, (1..=10).collect::<Vec<u8>>(), "Expected all 10 TowerEntry director shots");
        assert_eq!(sim.tower.cutscene, CutsceneKind::None);

        sim.tower.start_story_ending_cutscene();
        let ap = sim.current_airport();
        assert_eq!(sim.tower.ending_formation_poses(ap, 0).len(), 3);
        let mut end_shots = Vec::new();
        for _ in 0..800 {
            let snap = sim.ui_snapshot();
            if snap.cutscene != CutsceneKind::None && !end_shots.contains(&snap.cutscene_shot_idx) {
                end_shots.push(snap.cutscene_shot_idx);
            }
            sim.tick(0.05);
        }
        assert_eq!(end_shots, (1..=9).collect::<Vec<u8>>(), "Expected all 9 StoryEnding director shots");
        assert_eq!(sim.tower.cutscene, CutsceneKind::None);
    }

    #[test]
    fn world_aircraft_projection_and_direct_look_at_sync() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(17.25), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        let first_id = sim.aircraft.first().expect("aircraft present").id;
        sim.look_at_aircraft(first_id);
        let snap = sim.ui_snapshot_with_aspect(16.0 / 9.0);
        let projected = snap
            .aircraft
            .iter()
            .find(|a| a.id == first_id)
            .and_then(|a| a.screen_pos)
            .expect("looked-at aircraft should project into viewport");
        assert!((projected[0] - 0.5).abs() < 0.12 && (projected[1] - 0.5).abs() < 0.16, "Expected centered screen_pos, got {:?}", projected);
    }
}

/// One aircraft on the taxiways, as seen by the ground-separation check.
#[derive(Clone, Copy, Debug)]
struct GroundSlot {
    id: u32,
    pos: [f32; 2],
    hdg: f32,
    moving: bool,
    /// Stopped on purpose (holding short, lined up, de-icing, waiting for the controller): a queue forms behind it.
    holding: bool,
    sep_wait: f32,
}

const SEP_RANGE_M: f32 = 42.0;

/// Is `o` inside the forward cone of `a` (within `SEP_RANGE_M`, about +-52 deg of the nose)?
fn ahead_of(a: &GroundSlot, o: &GroundSlot) -> bool {
    let rad = a.hdg.to_radians();
    let (dx, dz) = (o.pos[0] - a.pos[0], o.pos[1] - a.pos[1]);
    let d = (dx * dx + dz * dz).sqrt();
    d < SEP_RANGE_M && d > 0.1 && (dx * rad.sin() - dz * rad.cos()) / d > 0.62
}

/// Ground right-of-way: must `me` stop for `o`?
/// * following in the same direction: queue behind it (unless it has sat dead still, not holding on purpose, for a
///   minute: it is stuck itself, so overtake through it rather than freeze the whole line);
/// * two aircraft that see each other (head-on, or meeting at an intersection): the one that has waited longer goes
///   first (ties: lower id), the other gives way;
/// * something stopped across our path: give way for 15 s, then squeeze past.
fn ground_yields(me: &GroundSlot, o: &GroundSlot) -> bool {
    if o.id == me.id || !ahead_of(me, o) {
        return false;
    }
    let dh = ((me.hdg - o.hdg + 540.0).rem_euclid(360.0) - 180.0).abs();
    if dh < 45.0 {
        let o_stuck = !o.moving && !o.holding && o.sep_wait > 60.0;
        return !(o_stuck && me.sep_wait > 20.0);
    }
    if ahead_of(o, me) {
        let me_first = me.sep_wait > o.sep_wait + 0.5 || ((me.sep_wait - o.sep_wait).abs() <= 0.5 && me.id < o.id);
        return !me_first;
    }
    if o.moving {
        return true;
    }
    me.sep_wait < 15.0
}

#[cfg(test)]
mod dbg_tests {
    use super::*;
    #[test]
    #[ignore]
    fn dbg_ground() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(14.0), Some(WeatherType::Clear));
        for i in 0..6000 {
            sim.tick(0.1);
            if i % 600 == 0 {
                let ph: Vec<String> = sim.aircraft.iter().map(|a| format!("{:?}@{:.0},{:.0}", a.phase, a.pos[0], a.pos[2])).collect();
                let jobs: Vec<String> = sim.ground.vehicles.iter().filter(|v| v.assigned_aircraft_id.is_some()).map(|v| format!("{:?}:{:?}", v.kind, v.job)).collect();
                eprintln!("t={} ac={:?}\n jobs={:?}", i / 10, ph, jobs);
            }
        }
    }
}

#[cfg(test)]
mod taxi_flow_tests {
    use super::*;
    use crate::sim::aircraft::{find_taxi_path, nearest_node_id};

    /// A perfect controller: answers every request the moment it is made (auto taxi, or the shortest route as a
    /// player route when `routes` is set). Returns (callsign, phase, seconds) of aircraft that sat still while cleared.
    pub(super) fn run_bot(icao: &str, minutes: f32, routes: bool, level: f32) -> (Vec<(String, String, f32)>, u32) {
        let mut sim = Simulation::new();
        sim.start_freeform(icao, Some(10.0), Some(WeatherType::Clear));
        sim.state.difficulty.level = level;
        sim.tower.cutscene = CutsceneKind::None;
        let mut still: std::collections::HashMap<u32, ([f32; 2], f32)> = std::collections::HashMap::new();
        let mut stuck: Vec<(String, String, f32)> = Vec::new();
        let mut seen: std::collections::HashSet<(u32, bool)> = std::collections::HashSet::new();
        let dt = 0.1;
        let n = (minutes * 600.0) as usize;
        for i in 0..n {
            sim.tick(dt);
            if i % 10 != 0 {
                continue;
            }
            let ap = sim.current_airport();
            let mut cmds = Vec::new();
            for a in &sim.aircraft {
                let id = a.id;
                let hm = a.hold_msg.as_str();
                if a.emergency != EmergencyKind::None && sim.arff.is_none() && a.emergency != EmergencyKind::RadioBlackout {
                    cmds.push(AtcCommand::DispatchArff { aircraft_id: Some(id) });
                }
                match a.phase {
                    FlightPhase::InboundApproach | FlightPhase::FinalApproach if !a.cleared_to_land => cmds.push(AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(sim.wind_runway(a)) }),
                    FlightPhase::HoldShort | FlightPhase::LineUpAndWait if !a.cleared_for_takeoff => cmds.push(AtcCommand::ClearTakeoff { aircraft_id: id }),
                    FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => {
                        if hm.contains("cross") {
                            cmds.push(AtcCommand::CrossRunway { aircraft_id: id });
                        } else if hm.contains("continue") {
                            cmds.push(AtcCommand::ContinueTaxi { aircraft_id: id });
                        } else if !a.taxi_cleared || hm.contains("further taxi") {
                            let to_gate = a.phase == FlightPhase::TaxiToGate;
                            if routes {
                                let start = nearest_node_id(ap, [a.pos[0], a.pos[2]], None);
                                let dest = if to_gate { a.assigned_gate_id.clone() } else { ap.runways[a.assigned_runway % ap.runways.len()].node_a.to_string() };
                                let nodes = find_taxi_path(ap, &start, &dest);
                                if nodes.len() >= 2 {
                                    cmds.push(AtcCommand::TaxiRoute { aircraft_id: id, nodes, hold_short: None });
                                }
                            } else if to_gate {
                                cmds.push(AtcCommand::TaxiToGate { aircraft_id: id });
                            } else {
                                cmds.push(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: a.assigned_runway });
                            }
                        }
                    }
                    FlightPhase::AtGateTurnaround if a.turnaround_timer_s <= 0.0 && !a.pushback_cleared => {
                        if routes {
                            let start = nearest_node_id(ap, [a.pos[0], a.pos[2]], None);
                            let dest = ap.runways[a.assigned_runway % ap.runways.len()].node_a.to_string();
                            let nodes = find_taxi_path(ap, &start, &dest);
                            if nodes.len() >= 2 {
                                cmds.push(AtcCommand::TaxiRoute { aircraft_id: id, nodes, hold_short: None });
                            }
                        } else {
                            cmds.push(AtcCommand::TaxiToRunway { aircraft_id: id, runway_idx: a.assigned_runway });
                        }
                    }
                    _ => {}
                }
            }
            for c in cmds {
                let _ = sim.issue_command(c);
            }
            // anything cleared to taxi that has not moved 2 m in 90 s is stuck
            let t = i as f32 * dt;
            for a in &sim.aircraft {
                if a.phase == FlightPhase::TakeoffRoll || a.phase == FlightPhase::AtGateTurnaround {
                    seen.insert((a.id, a.phase == FlightPhase::TakeoffRoll));
                }
                let taxiing = matches!(a.phase, FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::Pushback);
                if !taxiing || a.emergency != EmergencyKind::None {
                    still.remove(&a.id);
                    continue;
                }
                let p = [a.pos[0], a.pos[2]];
                let e = still.entry(a.id).or_insert((p, t));
                if dist2d(e.0, p) > 2.0 {
                    *e = (p, t);
                } else if t - e.1 > 90.0 && !stuck.iter().any(|s| s.0 == a.radio_callsign) {
                    stuck.push((a.radio_callsign.clone(), format!("{:?} step {}/{} hold='{}' cleared={}", a.phase, a.taxi_step, a.taxi_route.len(), a.hold_msg, a.taxi_cleared), t));
                }
            }
        }
        (stuck, seen.len() as u32)
    }

    #[test]
    fn no_aircraft_freezes_on_the_taxiways_under_a_perfect_controller() {
        // separation deadlocks (head-on, intersections, queues behind a stuck aircraft) used to freeze cleared traffic
        for (routes, level) in [(false, 0.3), (true, 0.8)] {
            let (stuck, done) = run_bot("KSFO", 45.0, routes, level);
            assert!(stuck.is_empty(), "routes={routes}: stuck {stuck:?}");
            assert!(done > 30, "routes={routes}: only {done} movements in 45 min");
        }
    }

    #[test]
    #[ignore]
    fn dbg_taxi_flow() {
        let mut runs: Vec<(&str, bool, f32, f32)> = vec![("KSFO", false, 0.3, 120.0), ("KSFO", true, 0.8, 120.0)];
        for ap in crate::data::airports::all_airports() {
            if ap.icao != "KSFO" {
                { let r = ap.icao.as_bytes()[0] % 2 == 0; runs.push((ap.icao, r, if r { 0.8 } else { 0.3 }, 30.0)); }
            }
        }
        for (icao, routes, level, mins) in runs {
            let (stuck, done) = run_bot(icao, mins, routes, level);
            eprintln!("{icao} routes={routes} {mins} min: movements {done}, stuck {}:", stuck.len());
            for s in &stuck {
                eprintln!("  {} {} at t={:.0}", s.0, s.1, s.2);
            }
        }
    }
}

#[cfg(test)]
mod difficulty_and_disaster_tests {
    use super::*;

    #[test]
    fn reputation_penalties_scale_with_difficulty() {
        let mut easy = crate::state::GameState::default();
        easy.difficulty.level = 0.0;
        easy.profile.reputation = 90.0;
        easy.lose_reputation(10.0);
        let mut hard = crate::state::GameState::default();
        hard.difficulty.level = 1.0;
        hard.profile.reputation = 90.0;
        hard.lose_reputation(10.0);
        assert!((easy.profile.reputation - 85.0).abs() < 1e-3, "x0.5 on Trainee");
        assert!((hard.profile.reputation - 73.0).abs() < 1e-3, "x1.7 on Realistic Hell");
        hard.lose_reputation(500.0);
        assert_eq!(hard.profile.reputation, 0.0);
    }

    #[test]
    fn a_disaster_whose_aircraft_is_gone_stops_blocking_new_ones() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        sim.active_disaster = Some(ActiveDisaster {
            kind: DisasterKind::MedicalEmergency,
            target_aircraft_id: Some(987_654),
            runway_fod_pos: None,
            remaining_s: 36.0,
            resolved: false,
        });
        sim.tick(0.1);
        assert!(sim.active_disaster.is_none());
    }

    #[test]
    fn a_cutscene_freezes_the_shift() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        for _ in 0..600 {
            if !sim.aircraft.is_empty() {
                break;
            }
            sim.tick(0.1);
        }
        assert!(!sim.aircraft.is_empty());
        sim.tower.cutscene = CutsceneKind::TowerShuttle;
        sim.tower.cutscene_t = 0.0;
        let hour = sim.state.time_of_day_hours;
        let n = sim.aircraft.len();
        let pos: Vec<[f32; 3]> = sim.aircraft.iter().map(|a| a.pos).collect();
        for _ in 0..50 {
            sim.tick(0.1);
        }
        assert_eq!(sim.state.time_of_day_hours, hour, "clock holds");
        assert_eq!(sim.aircraft.len(), n, "no spawns");
        let pos2: Vec<[f32; 3]> = sim.aircraft.iter().map(|a| a.pos).collect();
        assert_eq!(pos, pos2, "traffic holds");
    }

    fn quiet_ksfo() -> Simulation {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        sim.aircraft.clear();
        sim.spawn_timer_s = 1e9;
        sim.disaster_timer_s = 1e9;
        sim
    }

    fn low_fuel_arrival(sim: &mut Simulation, fuel: f32) -> u32 {
        let ap = sim.current_airport();
        let gate = crate::data::airports::usable_gates(ap, &[])[0].clone();
        let mut ac = spawn_aircraft(&mut sim.rng, 4242, ap, true, 0, gate);
        ac.fuel_s = Some(fuel);
        sim.aircraft.push(ac);
        4242
    }

    #[test]
    fn arrivals_refuse_a_runway_outside_their_wind_limits() {
        use crate::data::airlines::AircraftType;
        let mut sim = quiet_ksfo();
        let ap = sim.current_airport();
        // the default wind is a headwind on every runway the sim uses
        for ri in 0..ap.runways.len() {
            assert!(sim.runway_wind(ri).0 > 0.0, "runway {} starts with a tailwind", ap.runways[ri].designator_a);
        }
        let (r10, r1) = (0, 2);
        assert_eq!(ap.runways[r1].designator_a, "1L");
        // a thunderstorm blowing straight across 1L/1R, straight down 10L/10R
        sim.state.weather = WeatherType::Thunderstorm;
        sim.state.wind_speed_kts = 26.0;
        sim.state.wind_dir_deg = ap.runways[r10].heading_deg;
        let (head, cross) = sim.runway_wind(r1);
        assert!(head.abs() < 1.0 && (cross - 26.0).abs() < 0.5, "{head} {cross}");
        let id = low_fuel_arrival(&mut sim, 1e6);
        {
            let a = sim.aircraft.iter_mut().find(|a| a.id == id).unwrap();
            a.fuel_s = None;
            a.aircraft_type = AircraftType::A320;
            a.assigned_runway = r1;
            a.phase = FlightPhase::InboundApproach;
        }
        let a = sim.aircraft.iter().find(|a| a.id == id).unwrap().clone();
        let (why, alt) = sim.wind_runway_issue(&a, r1).expect("26 kt across a wet runway is outside the limit");
        assert!(why.contains("crosswind"), "{why}");
        assert!(alt < 2, "the alternative must be a 10 runway, got {}", ap.runways[alt].designator_a);
        // clearing the assigned runway is refused, clearing the requested one works
        let err = sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: None }).unwrap_err();
        assert!(err.contains("unable runway 1L") && err.contains("request runway 10"), "{err}");
        assert!(sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(alt) }).is_ok());
        assert_eq!(sim.aircraft.iter().find(|a| a.id == id).unwrap().assigned_runway, alt);
        // a crew on final cannot be switched any more
        let id2 = 4343;
        let mut b = a.clone();
        b.id = id2;
        b.phase = FlightPhase::FinalApproach;
        b.cleared_to_land = false;
        sim.aircraft.push(b);
        assert!(sim.issue_command(AtcCommand::ClearLand { aircraft_id: id2, runway_idx: Some(alt) }).unwrap_err().contains("too late"));
        // with no runway inside the limits the crew takes what it gets (the wind never locks the airport)
        sim.state.wind_speed_kts = 60.0;
        sim.state.wind_dir_deg = (ap.runways[r10].heading_deg + 135.0) % 360.0;
        let a = sim.aircraft.iter().find(|a| a.id == id2).unwrap().clone();
        assert!(sim.wind_runway_issue(&a, r1).is_none());
        // light aircraft have a lower limit than heavies
        assert!(sim.wind_limits(AircraftType::C172).0 < sim.wind_limits(AircraftType::A320).0);
        assert!(sim.wind_limits(AircraftType::A320).0 < sim.wind_limits(AircraftType::B777).0);
    }

    /// An A320 on the straight-in approach to runway `rw`, `dist` metres from the threshold.
    fn arrival_at(sim: &mut Simulation, id: u32, rw: usize, dist: f32) {
        let ap = sim.current_airport();
        let gate = crate::data::airports::usable_gates(ap, &[])[(id as usize) % 5].clone();
        let mut ac = spawn_aircraft(&mut sim.rng, id, ap, true, rw, gate);
        let r = &ap.runways[rw];
        let (a, _) = ap.runway_endpoints(r);
        let h = r.heading_deg.to_radians();
        ac.aircraft_type = crate::data::airlines::AircraftType::A320;
        ac.radio_callsign = format!("TEST {id}");
        ac.pos = [a[0] - h.sin() * dist, dist * r.steep_approach_deg.to_radians().tan(), a[1] + h.cos() * dist];
        ac.heading_deg = r.heading_deg;
        ac.speed_kts = ac.aircraft_type.approach_speed_kts() + 35.0;
        ac.phase = FlightPhase::InboundApproach;
        ac.fuel_s = None;
        ac.emergency = EmergencyKind::None;
        sim.aircraft.push(ac);
    }

    #[test]
    fn approach_control_feeds_arrivals_onto_the_runway_with_room() {
        use crate::data::airlines::AircraftType;
        let mut sim = quiet_ksfo();
        sim.state.wind_dir_deg = sim.current_airport().runways[0].heading_deg;
        arrival_at(&mut sim, 601, 0, 3000.0);
        arrival_at(&mut sim, 602, 1, 0.0);
        sim.aircraft.iter_mut().find(|a| a.id == 602).unwrap().phase = FlightPhase::LandingRollout;
        arrival_at(&mut sim, 603, 2, 3600.0);
        let eta = sim.arrival_eta_s(sim.aircraft.iter().find(|a| a.id == 601).unwrap()).unwrap() + 20.0;
        // 20 s behind the arrival on runway 0: no room there
        let (r, slack) = sim.arrival_feed_runway(&[0], eta, AircraftType::A320).unwrap();
        assert!(r == 0 && (slack - (20.0 - SPACING_S)).abs() < 0.01, "{r} {slack}");
        // runway 1's arrival is rolling out, runway 2's is ahead by only a little; runway 3 is empty
        let (r, s1) = sim.arrival_feed_runway(&[0, 1, 2], eta, AircraftType::A320).unwrap();
        assert!(r == 1 && (s1 - (eta - SPACING_S)).abs() < 0.01, "{r} {s1}");
        let (r, slack) = sim.arrival_feed_runway(&[0, 1, 2, 3], eta, AircraftType::A320).unwrap();
        assert!(r == 3 && slack.is_infinite(), "{r} {slack}");
        // more room is needed behind a heavy
        sim.aircraft.iter_mut().find(|a| a.id == 602).unwrap().aircraft_type = AircraftType::B777;
        let (_, s2) = sim.arrival_feed_runway(&[1], eta, AircraftType::A320).unwrap();
        assert!((s1 - s2 - SPACING_HEAVY_S).abs() < 0.01, "{s1} {s2}");
        // a busy single-runway airport: approach control holds most arrivals back, so few start with a conflict
        let mut sim = Simulation::new();
        sim.start_freeform("EGLC", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        sim.disaster_timer_s = 1e9;
        sim.state.wind_dir_deg = sim.current_airport().runways[0].heading_deg;
        let (mut arrivals, mut tight) = (0, 0);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..(1200.0 / 0.1) as usize {
            sim.tick(0.1);
            sim.active_disaster = None;
            for a in &sim.aircraft {
                if a.phase == FlightPhase::InboundApproach && seen.insert(a.id) {
                    arrivals += 1;
                    tight += usize::from(a.spacing.is_some());
                }
            }
            // a perfect tower: arrivals are cleared to land at once and vacate straight away
            let ids: Vec<u32> = sim.aircraft.iter().filter(|a| a.phase == FlightPhase::InboundApproach && !a.cleared_to_land).map(|a| a.id).collect();
            for id in ids {
                let _ = sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: None });
            }
            sim.aircraft.retain(|a| matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::LandingRollout));
        }
        assert!(arrivals >= 8, "approach control should still feed arrivals: {arrivals}");
        assert!((tight as f32) < arrivals as f32 * 0.3, "{tight} of {arrivals} arrivals started too close");
    }

    #[test]
    fn a_new_shift_starts_without_spacing_conflicts_at_every_airport() {
        for ap in crate::data::airports::all_airports() {
            for seed_run in 0..3 {
                let mut sim = Simulation::new();
                sim.start_freeform(ap.icao, Some(12.0 + seed_run as f32), Some(WeatherType::Clear));
                sim.update_spacing();
                let bad: Vec<String> = sim
                    .aircraft
                    .iter()
                    .filter_map(|a| a.spacing.as_ref().map(|(g, n, l)| format!("{} {g:.0}/{n:.0}s behind {l}", a.radio_callsign)))
                    .collect();
                assert!(bad.is_empty(), "{}: {bad:?}", ap.icao);
            }
        }
    }

    #[test]
    fn arrivals_too_close_together_can_be_re_spaced_and_pay_a_bonus() {
        let mut sim = quiet_ksfo();
        sim.state.wind_dir_deg = sim.current_airport().runways[0].heading_deg;
        arrival_at(&mut sim, 501, 0, 3000.0);
        arrival_at(&mut sim, 502, 0, 3300.0);
        sim.update_spacing();
        let b = sim.aircraft.iter().find(|a| a.id == 502).unwrap();
        let (gap, need, lead) = b.spacing.clone().expect("300 m behind is far too close");
        assert!(gap < 10.0 && need >= SPACING_S && lead == "TEST 501", "{gap} {need} {lead}");
        assert!(sim.aircraft.iter().find(|a| a.id == 501).unwrap().spacing.is_none(), "the leader has nobody ahead");
        // too close in for a 360 is refused; the trailing aircraft can orbit
        assert!(sim.issue_command(AtcCommand::Orbit { aircraft_id: 502 }).is_ok());
        assert!(sim.issue_command(AtcCommand::Orbit { aircraft_id: 502 }).is_err(), "already orbiting");
        sim.update_spacing();
        let b = sim.aircraft.iter().find(|a| a.id == 502).unwrap();
        assert!(b.spacing.is_none() && b.spacing_fix, "a minute in a 360 is plenty");
        // speed control slows an aircraft and adds a few seconds to its arrival time
        arrival_at(&mut sim, 503, 1, 4000.0);
        let e0 = sim.arrival_eta_s(sim.aircraft.iter().find(|a| a.id == 503).unwrap()).unwrap();
        sim.issue_command(AtcCommand::SpeedControl { aircraft_id: 503, slow: true }).unwrap();
        let e1 = sim.arrival_eta_s(sim.aircraft.iter().find(|a| a.id == 503).unwrap()).unwrap();
        assert!(e1 > e0 + 4.0, "slowing should buy time: {e0} -> {e1}");
        sim.aircraft.retain(|a| a.id != 503);
        // fly it: both land, the leader vacates, the re-spaced one lands without a go-around -> bonus
        for id in [501, 502] {
            sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: None }).unwrap();
        }
        let mut t = 0.0;
        let mut orbit_seen = false;
        while t < 260.0 && sim.state.gamify.sequenced == 0 {
            let ap = sim.current_airport();
            sim.step_aircraft(ap, 0.05);
            t += 0.05;
            if let Some(b) = sim.aircraft.iter().find(|a| a.id == 502) {
                orbit_seen |= b.orbit_s > 0.0 && b.phase == FlightPhase::InboundApproach;
                assert!(b.go_arounds == 0, "the re-spaced arrival went around");
            }
            let waiting: Vec<u32> = sim.aircraft.iter().filter(|a| a.phase == FlightPhase::TaxiToGate && !a.taxi_cleared).map(|a| a.id).collect();
            for id in waiting {
                let _ = sim.issue_command(AtcCommand::TaxiToGate { aircraft_id: id });
            }
        }
        assert!(orbit_seen);
        assert_eq!(sim.state.gamify.sequenced, 1, "after {t:.0} s");
        assert_eq!(sim.state.gamify.go_arounds, 0);
    }

    #[test]
    fn departure_slots_reward_on_time_takeoffs_and_reissue_missed_ones() {
        use crate::data::airlines::AircraftType;
        let mut sim = quiet_ksfo();
        sim.state.wind_dir_deg = sim.current_airport().runways[0].heading_deg;
        sim.state.difficulty.level = 0.2;
        departure(&mut sim, 601, AircraftType::A320, false);
        sim.aircraft.last_mut().unwrap().ctot_s = Some(100.0);
        // too early: below Senior Controller the crew holds for its slot
        let err = sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: 601 }).unwrap_err();
        assert!(err.contains("slot window opens in 1:10"), "{err}");
        // inside the window: off it goes, with a bonus
        sim.aircraft.last_mut().unwrap().ctot_s = Some(10.0);
        sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: 601 }).unwrap();
        let mut t = 0.0;
        while t < 60.0 && sim.state.gamify.slots_met == 0 {
            let ap = sim.current_airport();
            sim.step_aircraft(ap, 0.05);
            t += 0.05;
        }
        assert_eq!(sim.state.gamify.slots_met, 1, "on-slot departure after {t:.0} s");
        sim.aircraft.clear();
        sim.wake.clear();
        // a slot that runs out while the aircraft waits: reputation hit and a new slot
        departure(&mut sim, 602, AircraftType::A320, false);
        sim.aircraft.last_mut().unwrap().ctot_s = Some(-SLOT_LATE_S + 0.5);
        let rep0 = sim.state.profile.reputation;
        for _ in 0..20 {
            let ap = sim.current_airport();
            sim.step_aircraft(ap, 0.05);
        }
        let a = sim.aircraft.iter().find(|a| a.id == 602).unwrap();
        assert_eq!(a.slot_misses, 1);
        assert!(a.ctot_s.unwrap() > 120.0, "new slot {:?}", a.ctot_s);
        assert!(sim.state.profile.reputation < rep0);
        // at higher difficulty an early departure is allowed but counts against you, without a bonus
        sim.aircraft.clear();
        sim.state.difficulty.level = 0.8;
        departure(&mut sim, 603, AircraftType::A320, false);
        sim.aircraft.last_mut().unwrap().ctot_s = Some(100.0);
        sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: 603 }).unwrap();
        let rep1 = sim.state.profile.reputation;
        for _ in 0..1200 {
            let ap = sim.current_airport();
            sim.step_aircraft(ap, 0.05);
        }
        assert_eq!(sim.state.gamify.slots_met, 1, "an early departure earns no slot bonus");
        assert!(sim.state.profile.reputation < rep1, "early departure costs reputation");
    }

    #[test]
    fn relief_colleague_spaces_arrivals_and_keeps_departure_slots() {
        use crate::data::airlines::AircraftType;
        let mut sim = quiet_ksfo();
        // above Senior Controller the crew would roll early if told to: holding for the slot is the colleague's job
        sim.state.difficulty.level = 0.6;
        let trail = sim.dev_spacing_demo();
        let lead = sim.aircraft[0].id;
        departure(&mut sim, 900, AircraftType::A320, false);
        let dep = sim.aircraft.last_mut().unwrap();
        dep.assigned_runway = 1;
        dep.ctot_s = Some(90.0);
        sim.update_spacing();
        assert!(sim.aircraft.iter().find(|a| a.id == trail).unwrap().spacing.is_some(), "the demo starts with a conflict");
        sim.hand_over(1).expect("handover");
        sim.relief.skill = 0.98;
        sim.relief.blunder_s = 1e9;
        let (mut fixed, mut t) = (false, 0.0);
        while t < 420.0 {
            sim.tick(0.1);
            t += 0.1;
            let a = |id: u32| sim.aircraft.iter().find(|a| a.id == id).cloned();
            fixed |= a(trail).map(|a| a.spacing_fix).unwrap_or(false);
            if let Some(d) = a(900) {
                assert!(!(d.cleared_for_takeoff && d.ctot_s.map(|c| c > SLOT_EARLY_S).unwrap_or(false)), "cleared before its slot window at {t:.0} s");
            }
            let landed = |id: u32| a(id).map(|a| !matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::LandingRollout)).unwrap_or(true);
            if landed(lead) && landed(trail) && sim.state.gamify.slots_met == 1 {
                break;
            }
        }
        assert!(fixed, "the colleague never slowed or turned the trailing arrival");
        assert_eq!(sim.state.gamify.go_arounds, 0, "an arrival went around");
        assert_eq!(sim.state.gamify.slots_met, 1, "the departure did not leave inside its slot window ({t:.0} s)");
    }

    fn departure(sim: &mut Simulation, id: u32, ty: crate::data::airlines::AircraftType, rolling: bool) {
        let ap = sim.current_airport();
        let gate = crate::data::airports::usable_gates(ap, &[])[0].clone();
        let mut ac = spawn_aircraft(&mut sim.rng, id, ap, false, 0, gate);
        ac.aircraft_type = ty;
        ac.radio_callsign = format!("TEST {id}");
        ac.assigned_runway = 0;
        ac.cleared_for_takeoff = rolling;
        ac.phase = if rolling { FlightPhase::TakeoffRoll } else { FlightPhase::HoldShort };
        ac.speed_kts = if rolling { 144.0 } else { 0.0 };
        sim.aircraft.push(ac);
    }

    #[test]
    fn departing_behind_a_heavy_needs_wake_separation() {
        use crate::data::airlines::AircraftType;
        let mut sim = quiet_ksfo();
        sim.state.difficulty.level = 0.3;
        departure(&mut sim, 1, AircraftType::B777, true);
        departure(&mut sim, 2, AircraftType::A320, false);
        departure(&mut sim, 3, AircraftType::B787, false);
        for _ in 0..5 {
            sim.tick(0.1);
        }
        assert_eq!(sim.wake.len(), 1, "the heavy left a wake on runway 0");
        let medium = sim.aircraft.iter().find(|a| a.id == 2).unwrap();
        assert!(sim.wake_wait(medium).is_some(), "a medium has to wait");
        let heavy = sim.aircraft.iter().find(|a| a.id == 3).unwrap();
        assert!(sim.wake_wait(heavy).is_none(), "a heavy behind a heavy is fine");
        // the crew refuses below Senior Controller
        assert!(sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: 2 }).is_err());
        // above it the clearance is accepted and rolling into the wake is an incident
        sim.state.difficulty.level = 0.6;
        assert!(sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: 2 }).is_ok());
        let inc = sim.state.stats.incidents;
        if let Some(a) = sim.aircraft.iter_mut().find(|a| a.id == 2) {
            a.phase = FlightPhase::TakeoffRoll;
            a.speed_kts = 144.0;
        }
        for _ in 0..5 {
            sim.tick(0.1);
        }
        assert_eq!(sim.state.stats.incidents, inc + 1, "wake encounter");
        // the gap runs out
        for _ in 0..1200 {
            sim.tick(0.1);
        }
        assert!(sim.wake.is_empty());
    }

    #[test]
    fn a_minimum_fuel_arrival_that_is_kept_waiting_diverts() {
        let mut sim = quiet_ksfo();
        let id = low_fuel_arrival(&mut sim, 3.0);
        let inc = sim.state.stats.incidents;
        let rep = sim.state.profile.reputation;
        for _ in 0..40 {
            sim.tick(0.1);
        }
        assert!(sim.aircraft.iter().all(|a| a.id != id || a.phase == FlightPhase::Departed), "it left");
        assert_eq!(sim.state.stats.incidents, inc + 1);
        assert!(sim.state.profile.reputation < rep);
    }

    #[test]
    fn landing_a_minimum_fuel_arrival_pays_a_priority_bonus() {
        let mut sim = quiet_ksfo();
        let id = low_fuel_arrival(&mut sim, 500.0);
        sim.aircraft.iter_mut().find(|a| a.id == id).unwrap().cleared_to_land = true;
        for _ in 0..1200 {
            sim.tick(0.1);
            if sim.state.gamify.fuel_saves > 0 {
                break;
            }
        }
        assert_eq!(sim.state.gamify.fuel_saves, 1, "landed with fuel to spare");
        assert!(sim.aircraft.iter().find(|a| a.id == id).map(|a| a.fuel_s.is_none()).unwrap_or(true));
    }

    #[test]
    fn debris_closes_its_runway_until_it_is_cleared() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        for _ in 0..600 {
            if !sim.aircraft.is_empty() {
                break;
            }
            sim.tick(0.1);
        }
        let id = sim.aircraft[0].id;
        sim.aircraft[0].assigned_runway = 0;
        sim.trigger_disaster(DisasterKind::DroppedBagRunway);
        assert_eq!(sim.fod_runway(), Some(0));
        assert!(sim.issue_command(AtcCommand::ClearTakeoff { aircraft_id: id }).is_err());
        assert!(sim.issue_command(AtcCommand::ClearLand { aircraft_id: id, runway_idx: Some(0) }).is_err());
        for _ in 0..300 {
            sim.tick(0.1);
        }
        assert_eq!(sim.fod_runway(), None, "the ops jeep clears it after 28 s");
    }

    #[test]
    fn an_ignored_power_outage_ends_on_the_generator_timer() {
        let mut sim = Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        sim.tower.cutscene = CutsceneKind::None;
        sim.trigger_disaster(DisasterKind::TowerPowerOutage);
        assert!(sim.active_disaster.is_some());
        for _ in 0..1250 {
            sim.tick(0.1);
        }
        assert!(sim.active_disaster.as_ref().map(|d| d.kind != DisasterKind::TowerPowerOutage).unwrap_or(true));
    }
}
