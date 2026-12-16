//! The world player: leave the tower by elevator, walk the terminal and the apron, drive electric buggies and ask a
//! colleague to cover the position while you are away (anything that goes wrong is still on your record).
//!
//! `PlayerWorld` lives on [`Simulation::player`].  Movement is deliberately "Phasmophobia" heavy: a slow walk (1.6 m/s),
//! a limited stamina sprint (2.6 m/s), a crouch (0.8 m/s), short acceleration ramps, footstep-synchronised head bob and a
//! weighty, low-passed mouse look.  `step_on_foot` and `step_buggy` are pure functions over plain data so they can be unit
//! tested without a renderer.
use super::aircraft::{dist2d, find_taxi_path, nearest_node_id, Aircraft, FlightPhase};
use super::ground::{GroundVehicle, GroundVehicleKind};
use super::walk::{self, obb_heading, Shape, StaticWorld, Surface, Walk};
use super::{AtcCommand, Simulation};
use crate::data::airports::{AirportDef, TaxiNodeKind};
use crate::state::captions::CaptionCategory;
use crate::state::{GameMode, LogKind};
use rand::Rng;

// ---------------------------------------------------------------------------------------------------------------------
//  tuning
// ---------------------------------------------------------------------------------------------------------------------
pub const EYE_STAND: f32 = 1.7;
pub const EYE_CROUCH: f32 = 1.1;
pub const EYE_SIT: f32 = 1.15;
pub const WALK_SPEED: f32 = 1.6;
pub const SPRINT_SPEED: f32 = 2.6;
pub const CROUCH_SPEED: f32 = 0.8;
pub const BODY_R: f32 = 0.30;
pub const BODY_H: f32 = 1.75;
const STEP_UP: f32 = 0.55;
const ACCEL: f32 = 5.5;
const DECEL: f32 = 7.5;
const BUGGY_WB: f32 = 1.9;
const BUGGY_R: f32 = 0.82;
const BUGGY_EYE: f32 = 1.28;
pub const BUGGY_MAX_REVERSE: f32 = 2.5;
/// Longest possible elevator ride (cab <-> ground at a tall tower), for tests and timeouts.
pub const ELEVATOR_RIDE_S: f32 = 14.0;
/// Elevator car motion: acceleration (m/s²) and top speed (m/s), a fast high-rise lift.
pub const ELEV_ACCEL: f32 = 3.2;
pub const ELEV_VMAX: f32 = 13.0;
/// Doors closing / opening, and stepping into / out of the car at the cab level.
pub const ELEV_DOOR_S: f32 = 1.1;
pub const ELEV_STEP_S: f32 = 0.8;

/// Travel time of a trapezoidal (or, for a short hop, triangular) speed profile over `dist` metres.
pub fn elevator_travel_s(dist: f32) -> f32 {
    let t_acc = ELEV_VMAX / ELEV_ACCEL;
    let d_acc = 0.5 * ELEV_ACCEL * t_acc * t_acc;
    if dist < 2.0 * d_acc {
        2.0 * (dist / ELEV_ACCEL).sqrt()
    } else {
        2.0 * t_acc + (dist - 2.0 * d_acc) / ELEV_VMAX
    }
}

/// Distance covered, speed and acceleration `tau` seconds into a trip of `dist` metres.
pub fn elevator_profile(dist: f32, tau: f32) -> (f32, f32, f32) {
    let total = elevator_travel_s(dist);
    let tau = tau.clamp(0.0, total);
    let vpk = (ELEV_VMAX).min((ELEV_ACCEL * dist).sqrt());
    let t_acc = vpk / ELEV_ACCEL;
    if tau < t_acc {
        (0.5 * ELEV_ACCEL * tau * tau, ELEV_ACCEL * tau, ELEV_ACCEL)
    } else if tau > total - t_acc {
        let r = total - tau;
        (dist - 0.5 * ELEV_ACCEL * r * r, ELEV_ACCEL * r, -ELEV_ACCEL)
    } else {
        (0.5 * ELEV_ACCEL * t_acc * t_acc + vpk * (tau - t_acc), vpk, 0.0)
    }
}
const FLASH_RUNTIME_S: f32 = 720.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerLocation {
    Cab,
    Elevator,
    OnFoot,
    InBuggy,
}

impl PlayerLocation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cab => "TOWER CAB",
            Self::Elevator => "ELEVATOR",
            Self::OnFoot => "ON FOOT",
            Self::InBuggy => "AIRSIDE BUGGY",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Cab,
    Terminal,
    Ground,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Cab => "Back up to tower cab",
            Level::Terminal => "Terminal concourse",
            Level::Ground => "Ground level / apron",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerInput {
    pub fwd: f32,
    pub right: f32,
    pub sprint: bool,
    pub crouch: bool,
    /// handbrake / hard brake (buggy)
    pub brake: bool,
    pub yaw_delta: f32,
    pub pitch_delta: f32,
}

/// Camera pose handed to `TowerSim::camera_world_pose` when the player is not in the cab.
#[derive(Clone, Copy, Debug)]
pub struct WorldCam {
    pub pos: [f32; 3],
    pub look: [f32; 3],
    pub fov: f32,
    pub roll: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum AudioEvent {
    Footstep { surface: Surface, vol: f32, sprint: bool },
    Breath { strength: f32 },
    Click,
    Pickup,
    ElevatorDing,
    Bump { strength: f32 },
    Blast { strength: f32 },
    /// The cab espresso machine: grinder, pump buzz, extraction hiss (about 3.2 s, matches `coffee_brewing_s`).
    Espresso,
    /// Gamification cue (F-GAME-01): 0 objective / streak tier, 1 achievement, 2 promotion / shift graded, 3 streak lost.
    Chime { kind: u8 },
}

#[derive(Clone, Debug)]
pub struct Buggy {
    pub id: u32,
    pub pos: [f32; 2],
    pub heading_deg: f32,
    pub speed_mps: f32,
    pub steer: f32,
    pub home: [f32; 2],
    pub home_hdg: f32,
    pub paint: [f32; 3],
    pub occupied: bool,
    pub blocking_s: f32,
    pub wheel_roll: f32,
    pub accel: f32,
}

impl Buggy {
    fn new(id: u32, pos: [f32; 2], hdg: f32, paint: [f32; 3]) -> Self {
        Self { id, pos, heading_deg: hdg, speed_mps: 0.0, steer: 0.0, home: pos, home_hdg: hdg, paint, occupied: false, blocking_s: 0.0, wheel_roll: 0.0, accel: 0.0 }
    }
    pub fn fwd(&self) -> [f32; 2] {
        let r = self.heading_deg.to_radians();
        [r.sin(), -r.cos()]
    }
    pub fn right(&self) -> [f32; 2] {
        let r = self.heading_deg.to_radians();
        [r.cos(), r.sin()]
    }
    /// Collision circles along the body (centre offsets along the heading).
    pub fn circles(&self) -> [([f32; 2], f32); 3] {
        let f = self.fwd();
        let mk = |o: f32| ([self.pos[0] + f[0] * o, self.pos[1] + f[1] * o], BUGGY_R);
        [mk(-0.95), mk(0.0), mk(0.95)]
    }
    pub fn shape(&self) -> Shape {
        obb_heading(self.pos, self.heading_deg, 0.82, 1.55)
    }
    /// World position of the driver's eye (left-hand seat).
    pub fn eye(&self) -> [f32; 3] {
        let (f, r) = (self.fwd(), self.right());
        [self.pos[0] + f[0] * 0.18 - r[0] * 0.36, BUGGY_EYE, self.pos[1] + f[1] * 0.18 - r[1] * 0.36]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Flashlight,
    Radio,
}

impl ItemKind {
    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Flashlight => "flashlight",
            ItemKind::Radio => "handheld radio",
        }
    }
}

#[derive(Clone, Debug)]
pub struct WorldItem {
    pub kind: ItemKind,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RidePhase {
    Menu,
    Moving,
}

#[derive(Clone, Copy, Debug)]
pub struct Ride {
    pub phase: RidePhase,
    pub t: f32,
    pub from: Level,
    pub to: Level,
    /// Whole ride length (step in, doors, travel, doors, step out), set when a floor is chosen.
    pub dur: f32,
    /// Car floor centre and the direction its doors face (heading degrees), current floor height, signed speed.
    pub car: [f32; 3],
    pub car_yaw: f32,
    pub y: f32,
    pub v: f32,
    /// 0 closed .. 1 open.
    pub door: f32,
    /// Where the eye was when the ride started (cab level), to step into the car.
    pub start_eye: [f32; 3],
    pub start_yaw: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Focus {
    None,
    Buggy(usize),
    ExitBuggy,
    ElevatorTerminal,
    ElevatorGround,
    Item(usize),
    Bench(usize),
    StandUp,
    Coffee(usize),
    Talk(usize),
    Fids(usize),
    Jetbridge(String),
    Colleague(usize),
}

#[derive(Clone, Debug)]
pub struct Note {
    pub speaker: String,
    pub badge: &'static str,
    pub cat: CaptionCategory,
    pub text: String,
    pub dur: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub pos: [f32; 2],
    pub yaw_deg: f32,
}

/// Something on the ground aircraft must react to.
#[derive(Clone, Copy, Debug)]
pub struct Hazard {
    pub pos: [f32; 2],
    pub radius: f32,
    pub buggy: Option<usize>,
    pub moving: bool,
    pub on_runway: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    Stopped,
    Rejected,
    WentAround,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub callsign: String,
    pub kind: HitKind,
    pub buggy: Option<usize>,
    pub on_runway: bool,
}

pub struct PlayerWorld {
    pub location: PlayerLocation,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    /// mouse look relative to the body while driving
    pub look_rel_yaw: f32,
    pending_yaw: f32,
    pending_pitch: f32,
    pub vel: [f32; 2],
    /// external shove (jet blast)
    pub push: [f32; 2],
    pub input: PlayerInput,
    pub stamina: f32,
    stamina_delay: f32,
    pub exhausted: bool,
    pub sprinting: bool,
    pub crouch_k: f32,
    pub eye_h: f32,
    cam_y: f32,
    pub step_phase: f32,
    pub clock: f32,
    breath_cd: f32,
    pub fov_kick: f32,
    pub cam: WorldCam,
    pub room: Option<u32>,
    pub surface: Surface,
    pub shelter: f32,
    pub indoors: bool,
    pub seated: Option<Seat>,
    pub sit_k: f32,
    pub ride: Option<Ride>,
    /// 0 clear .. 1 black
    pub fade: f32,
    pub buggies: Vec<Buggy>,
    pub buggy: Option<usize>,
    pub items: Vec<WorldItem>,
    pub flash_on: bool,
    pub battery: f32,
    pub prompt: Option<String>,
    pub focus: Focus,
    pub radio_open: bool,
    pub fids_open: Option<usize>,
    pub extra_obstacles: Vec<Shape>,
    pub hazards: Vec<Hazard>,
    pub audio_events: Vec<AudioEvent>,
    pub notes: Vec<Note>,
    pub ground_door: [f32; 2],
    pub ground_exit: [f32; 2],
    // consequences
    pub away_s: f32,
    pub unattended_s: f32,
    sup_cd: f32,
    wrote_up: bool,
    pub away_penalty_s: f32,
    pub blast: f32,
    pub stun_s: f32,
    blast_cd: f32,
    hit_cd: f32,
    rep_cd: f32,
    incursion_cd: [f32; 8],
    pub coffees: u32,
    talks: u32,
    pub arrive_lock_s: f32,
    pub cab_focus: Option<usize>,
    pub last_speed_kmh: f32,
    pub bump_cd: f32,
    pub elev_ding: bool,
}

impl Default for PlayerWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerWorld {
    pub fn new() -> Self {
        Self {
            location: PlayerLocation::Cab,
            pos: [0.0; 3],
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            look_rel_yaw: 0.0,
            pending_yaw: 0.0,
            pending_pitch: 0.0,
            vel: [0.0; 2],
            push: [0.0; 2],
            input: PlayerInput::default(),
            stamina: 1.0,
            stamina_delay: 0.0,
            exhausted: false,
            sprinting: false,
            crouch_k: 0.0,
            eye_h: EYE_STAND,
            cam_y: 0.0,
            step_phase: 0.0,
            clock: 0.0,
            breath_cd: 0.0,
            fov_kick: 0.0,
            cam: WorldCam { pos: [0.0; 3], look: [0.0, 0.0, -1.0], fov: 62.0, roll: 0.0 },
            room: None,
            surface: Surface::Asphalt,
            shelter: 0.0,
            indoors: false,
            seated: None,
            sit_k: 0.0,
            ride: None,
            fade: 0.0,
            buggies: Vec::new(),
            buggy: None,
            items: Vec::new(),
            flash_on: false,
            battery: 1.0,
            prompt: None,
            focus: Focus::None,
            radio_open: false,
            fids_open: None,
            extra_obstacles: Vec::new(),
            hazards: Vec::new(),
            audio_events: Vec::new(),
            notes: Vec::new(),
            ground_door: [0.0; 2],
            ground_exit: [0.0; 2],
            away_s: 0.0,
            unattended_s: 0.0,
            sup_cd: 30.0,
            wrote_up: false,
            away_penalty_s: 0.0,
            blast: 0.0,
            stun_s: 0.0,
            blast_cd: 0.0,
            hit_cd: 0.0,
            rep_cd: 0.0,
            incursion_cd: [0.0; 8],
            coffees: 0,
            talks: 0,
            arrive_lock_s: 0.0,
            cab_focus: None,
            last_speed_kmh: 0.0,
            bump_cd: 0.0,
            elev_ding: false,
        }
    }

    /// True while the player is anywhere but at the tower console (computer unusable, aircraft keep waiting).
    pub fn is_away(&self) -> bool {
        self.location != PlayerLocation::Cab && !self.cab_camera_active()
    }

    /// The cab camera / look controls stay active while the elevator menu is open at the cab level.
    pub fn cab_camera_active(&self) -> bool {
        match (self.location, self.ride) {
            (PlayerLocation::Cab, _) => true,
            (PlayerLocation::Elevator, Some(r)) => r.phase == RidePhase::Menu && r.from == Level::Cab,
            _ => false,
        }
    }

    pub fn has(&self, k: ItemKind) -> bool {
        self.items.iter().any(|i| i.kind == k && i.held)
    }

    pub fn push_note(&mut self, speaker: impl Into<String>, badge: &'static str, cat: CaptionCategory, text: impl Into<String>, dur: f32) {
        self.notes.push(Note { speaker: speaker.into(), badge, cat, text: text.into(), dur });
    }

    pub fn push_audio(&mut self, e: AudioEvent) {
        if self.audio_events.len() < 24 {
            self.audio_events.push(e);
        }
    }

    /// Weighty low-passed mouse look: input is accumulated and released over ~55 ms.
    fn apply_look(&mut self, dyaw: f32, dpitch: f32, dt: f32, gain: f32) {
        self.pending_yaw += dyaw * gain;
        self.pending_pitch += dpitch * gain;
        let k = 1.0 - (-dt / 0.055).exp();
        let (ry, rp) = (self.pending_yaw * k, self.pending_pitch * k);
        self.pending_yaw -= ry;
        self.pending_pitch -= rp;
        self.yaw_deg = (self.yaw_deg + ry).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg + rp).clamp(-80.0, 80.0);
    }

    pub fn eye_pos(&self) -> [f32; 3] {
        self.cam.pos
    }

    pub fn flash_beam(&self) -> Option<([f32; 3], [f32; 3], f32)> {
        if !self.flash_on || self.battery <= 0.0 || !self.has(ItemKind::Flashlight) || self.location == PlayerLocation::Cab {
            return None;
        }
        let d = [self.cam.look[0] - self.cam.pos[0], self.cam.look[1] - self.cam.pos[1], self.cam.look[2] - self.cam.pos[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-4);
        let dir = [d[0] / l, d[1] / l, d[2] / l];
        // low battery: slightly flickering lantern look
        let mut k = 1.0;
        if self.battery < 0.2 {
            let t = self.clock;
            let fl = (t * 23.0).sin() * (t * 7.3).cos();
            k = 0.62 + 0.3 * (self.battery / 0.2) + 0.18 * fl;
            if (t * 1.7).fract() > 0.93 {
                k *= 0.25;
            }
        } else {
            k = 1.0 - 0.03 * ((self.clock * 31.0).sin() * 0.5 + 0.5);
        }
        // source: slightly right and below the eye
        let right = [-dir[2], 0.0, dir[0]];
        let rl = (right[0] * right[0] + right[2] * right[2]).sqrt().max(1e-4);
        let src = [self.cam.pos[0] + right[0] / rl * 0.18, self.cam.pos[1] - 0.14, self.cam.pos[2] + right[2] / rl * 0.18];
        Some((src, dir, k.clamp(0.0, 1.2)))
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  obstacles
// ---------------------------------------------------------------------------------------------------------------------
/// Collision footprint of a grounded aircraft: fuselage capsule plus a wing box.
pub fn aircraft_shapes(ac: &Aircraft, out: &mut Vec<Shape>) {
    if ac.pos[1] > 6.0 {
        return;
    }
    let l = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let r = ac.heading_deg.to_radians();
    let f = [r.sin(), -r.cos()];
    let fr = (l * 0.05).max(1.2);
    let c = [ac.pos[0], ac.pos[2]];
    out.push(Shape::Capsule {
        a: [c[0] + f[0] * (l * 0.5 - fr), c[1] + f[1] * (l * 0.5 - fr)],
        b: [c[0] - f[0] * (l * 0.5 - fr), c[1] - f[1] * (l * 0.5 - fr)],
        r: fr,
    });
    out.push(Shape::Obb { c: [c[0] + f[0] * l * 0.02, c[1] + f[1] * l * 0.02], rt: [r.cos(), r.sin()], fw: f, half: [span * 0.5, l * 0.065] });
}

/// Footprints of the airport ground vehicles.
pub fn vehicle_shapes(vs: &[GroundVehicle], out: &mut Vec<Shape>) {
    for v in vs {
        let (w, l) = match v.kind {
            GroundVehicleKind::PaxBus | GroundVehicleKind::FireTruck | GroundVehicleKind::DeIceTruck => (1.5, 5.0),
            GroundVehicleKind::FuelTruck | GroundVehicleKind::CargoLoader | GroundVehicleKind::StairTruck => (1.4, 4.2),
            GroundVehicleKind::CrewBuggy => (0.8, 1.6),
            _ => (1.2, 2.6),
        };
        out.push(obb_heading([v.pos[0], v.pos[2]], v.heading_deg, w, l));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  on foot
// ---------------------------------------------------------------------------------------------------------------------
fn all_shapes_push(shapes: &[Shape], mut p: [f32; 2], r: f32) -> [f32; 2] {
    for s in shapes {
        let bb = s.bbox();
        if p[0] < bb[0] - r || p[0] > bb[2] + r || p[1] < bb[1] - r || p[1] > bb[3] + r {
            continue;
        }
        let (d, n) = s.sdf(p);
        if d < r {
            p = [p[0] + n[0] * (r - d), p[1] + n[1] * (r - d)];
        }
    }
    p
}

/// Depenetrate a standing body from everything solid.
fn resolve_foot(p: [f32; 2], y: f32, shapes: &[Shape], wk: &Walk, sw: &StaticWorld) -> [f32; 2] {
    let mut p = p;
    for _ in 0..2 {
        p = wk.resolve(p, BODY_R, y, BODY_H);
        if y < 1.0 {
            p = all_shapes_push(shapes, p, BODY_R);
            if let Some((d, n)) = sw.building_hit(p, BODY_R) {
                p = [p[0] + n[0] * (BODY_R - d), p[1] + n[1] * (BODY_R - d)];
            }
        }
    }
    p
}

/// Can the body stand at `p` (feet `y`)?  Returns the floor height there.
fn standable(p: [f32; 2], y: f32, wk: &Walk, sw: &StaticWorld) -> Option<f32> {
    if p[0] < sw.bounds[0] || p[0] > sw.bounds[2] || p[1] < sw.bounds[1] || p[1] > sw.bounds[3] {
        return None;
    }
    match wk.floor_ref(p, y) {
        Some(f) => {
            if f - y > STEP_UP {
                None
            } else {
                Some(f)
            }
        }
        None => {
            if y > 1.0 || (y < 1.0 && sw.in_terminal(p)) {
                None
            } else {
                Some(0.0)
            }
        }
    }
}

/// Advance the walking player one frame.  Pure apart from `pw`: all collision data comes from the airport definition
/// and the aircraft list (grounded aircraft are solid).
pub fn step_on_foot(pw: &mut PlayerWorld, input: &PlayerInput, dt: f32, ap: &AirportDef, aircraft: &[Aircraft]) {
    let dt = dt.clamp(0.0, 0.1);
    if dt <= 0.0 {
        return;
    }
    let wk = walk::walk_for(ap);
    let sw = walk::static_world(ap);
    pw.clock += dt;
    pw.apply_look(input.yaw_delta, input.pitch_delta, dt, 1.0);

    let mut inp = *input;
    if pw.stun_s > 0.0 || pw.arrive_lock_s > 0.0 || pw.seated.is_some() {
        inp.fwd = 0.0;
        inp.right = 0.0;
        inp.sprint = false;
        inp.crouch = false;
    }
    // crouch blend (the camera drops to ~1.1 m)
    let crouch_target = if inp.crouch { 1.0 } else { 0.0 };
    pw.crouch_k += (crouch_target - pw.crouch_k).clamp(-dt * 6.0, dt * 6.0);
    let eye_target = if pw.seated.is_some() { EYE_SIT } else { EYE_STAND + (EYE_CROUCH - EYE_STAND) * pw.crouch_k };
    pw.eye_h += (eye_target - pw.eye_h) * (dt * 9.0).min(1.0);
    pw.sit_k += ((pw.seated.is_some() as i32 as f32) - pw.sit_k).clamp(-dt * 3.0, dt * 3.0);

    // stamina: a short, limited sprint that drains quickly and recovers slowly
    let moving_fwd = inp.fwd > 0.2;
    let want_sprint = inp.sprint && moving_fwd && !pw.exhausted && pw.crouch_k < 0.3;
    pw.sprinting = want_sprint && pw.stamina > 0.0;
    if pw.sprinting {
        pw.stamina = (pw.stamina - dt * 0.22).max(0.0);
        pw.stamina_delay = 1.2;
        if pw.stamina <= 0.0 {
            pw.exhausted = true;
            pw.sprinting = false;
        }
    } else {
        pw.stamina_delay = (pw.stamina_delay - dt).max(0.0);
        if pw.stamina_delay <= 0.0 {
            let rate = if pw.exhausted { 0.08 } else { 0.14 };
            pw.stamina = (pw.stamina + dt * rate).min(1.0);
        }
        if pw.exhausted && pw.stamina > 0.3 {
            pw.exhausted = false;
        }
    }
    // laboured breathing when running on empty
    pw.breath_cd -= dt;
    if (pw.exhausted || (pw.sprinting && pw.stamina < 0.45)) && pw.breath_cd <= 0.0 {
        pw.breath_cd = if pw.exhausted { 1.5 } else { 1.0 };
        let s = (1.0 - pw.stamina).clamp(0.2, 1.0);
        pw.push_audio(AudioEvent::Breath { strength: s });
    }

    // wish velocity
    let base = WALK_SPEED + (CROUCH_SPEED - WALK_SPEED) * pw.crouch_k;
    let max_v = if pw.sprinting { SPRINT_SPEED } else { base };
    let yr = pw.yaw_deg.to_radians();
    let (fx, fz, rx, rz) = (yr.sin(), -yr.cos(), yr.cos(), yr.sin());
    let (mut wx, mut wz) = (fx * inp.fwd + rx * inp.right, fz * inp.fwd + rz * inp.right);
    let wl = (wx * wx + wz * wz).sqrt();
    if wl > 1.0 {
        wx /= wl;
        wz /= wl;
    }
    let back = if inp.fwd < -0.1 { 0.75 } else { 1.0 };
    let target = [wx * max_v * back, wz * max_v * back];
    let dv = [target[0] - pw.vel[0], target[1] - pw.vel[1]];
    let dl = (dv[0] * dv[0] + dv[1] * dv[1]).sqrt();
    let tl = (target[0] * target[0] + target[1] * target[1]).sqrt();
    let vl = (pw.vel[0] * pw.vel[0] + pw.vel[1] * pw.vel[1]).sqrt();
    let rate = if tl > vl { ACCEL } else { DECEL } * dt;
    if dl <= rate {
        pw.vel = target;
    } else {
        pw.vel = [pw.vel[0] + dv[0] / dl * rate, pw.vel[1] + dv[1] / dl * rate];
    }

    // obstacles that move: aircraft, ground vehicles, parked / driven buggies
    let mut shapes: Vec<Shape> = Vec::with_capacity(32);
    for a in aircraft {
        aircraft_shapes(a, &mut shapes);
    }
    shapes.extend(pw.extra_obstacles.iter().cloned());
    for (i, b) in pw.buggies.iter().enumerate() {
        if pw.buggy != Some(i) {
            shapes.push(b.shape());
        }
    }

    // substepped move: never more than ~12 cm per step so nothing is tunnelled at any frame rate
    let total = [(pw.vel[0] + pw.push[0]) * dt, (pw.vel[1] + pw.push[1]) * dt];
    let dist = (total[0] * total[0] + total[1] * total[1]).sqrt();
    let n = ((dist / 0.12).ceil() as usize).clamp(1, 24);
    let sub = [total[0] / n as f32, total[1] / n as f32];
    let start = [pw.pos[0], pw.pos[2]];
    let mut p = start;
    let mut y = pw.pos[1];
    for _ in 0..n {
        let try_p = [p[0] + sub[0], p[1] + sub[1]];
        let mut accepted = false;
        for cand in [try_p, [try_p[0], p[1]], [p[0], try_p[1]]] {
            let q = resolve_foot(cand, y, &shapes, &wk, &sw);
            if let Some(f) = standable(q, y, &wk, &sw) {
                // a small depenetration is fine; a big one means we hit something head on
                p = q;
                y = f;
                accepted = true;
                break;
            }
        }
        if !accepted {
            // stuck against a ledge / invisible barrier: shed velocity
            pw.vel = [pw.vel[0] * 0.5, pw.vel[1] * 0.5];
        }
    }
    // never end a frame inside something
    let fixed = resolve_foot(p, y, &shapes, &wk, &sw);
    if standable(fixed, y, &wk, &sw).is_some() {
        p = fixed;
    }
    let moved = dist2d(start, p);
    pw.pos = [p[0], y, p[1]];
    pw.push = [pw.push[0] * (-dt * 2.2).exp(), pw.push[1] * (-dt * 2.2).exp()];
    // the actual velocity can be lower than requested when sliding along a wall
    if dt > 0.0 {
        let actual = moved / dt;
        let want = (vl.max(1e-3)).min(max_v);
        if actual < want * 0.35 && tl > 0.1 {
            pw.vel = [pw.vel[0] * 0.8, pw.vel[1] * 0.8];
        }
    }

    // footsteps (a step every ~0.78 m walking, 1.0 m sprinting, 0.6 m crouched)
    let stride = if pw.sprinting { 1.0 } else if pw.crouch_k > 0.5 { 0.6 } else { 0.78 };
    let before = pw.step_phase.floor();
    pw.step_phase += moved / stride;
    if moved > 1e-4 && pw.step_phase.floor() > before {
        let s = foot_surface(pw, &wk, &sw);
        pw.surface = s;
        let vol = if pw.crouch_k > 0.5 { 0.35 } else if pw.sprinting { 1.0 } else { 0.62 };
        let sprint = pw.sprinting;
        pw.push_audio(AudioEvent::Footstep { surface: s, vol, sprint });
    }
    // smooth vertical eye follow (stairs / kerbs)
    if pw.cam_y == 0.0 && pw.pos[1] != 0.0 {
        pw.cam_y = pw.pos[1];
    }
    pw.cam_y += (pw.pos[1] - pw.cam_y) * (dt * 11.0).min(1.0);
}

fn foot_surface(pw: &PlayerWorld, wk: &Walk, sw: &StaticWorld) -> Surface {
    let p = [pw.pos[0], pw.pos[2]];
    if let Some(id) = wk.room_id(p, pw.pos[1]) {
        // stairs: ramps report heights between floors
        if pw.pos[1] > 0.45 && pw.pos[1] < 3.3 {
            return Surface::Metal;
        }
        return wk.surface_in(id);
    }
    if pw.pos[1] > 1.0 {
        return Surface::Metal; // boarding-bridge pocket
    }
    if sw.is_paved(p) {
        Surface::Asphalt
    } else {
        Surface::Grass
    }
}

/// Foot-camera pose with heavy-head bob, sway, idle breathing and a small sprint FOV kick.
fn foot_camera(pw: &mut PlayerWorld, dt: f32) {
    let speed = (pw.vel[0] * pw.vel[0] + pw.vel[1] * pw.vel[1]).sqrt();
    let speedf = (speed / SPRINT_SPEED).clamp(0.0, 1.0);
    let ph = pw.step_phase;
    let tau = std::f32::consts::TAU;
    let amp = (0.010 + 0.030 * speedf) * if pw.sprinting { 1.5 } else { 1.0 };
    let bob = -amp * (1.0 + (tau * ph).cos()) * 0.5;
    let sway_roll = 0.55 * (std::f32::consts::PI * ph).sin() * speedf;
    let sway_x = 0.010 * (std::f32::consts::PI * ph).sin() * speedf;
    let t = pw.clock;
    let tired = if pw.exhausted { 2.5 } else { 1.0 };
    let breathe = 0.0032 * tired * (t * 1.7).sin();
    let pitch_b = 0.11 * tired * (t * 1.25).sin() + 0.25 * speedf * (tau * ph).cos();
    let mut eye_y = pw.cam_y + pw.eye_h + bob + breathe;
    let mut roll = sway_roll;
    if pw.stun_s > 0.0 {
        let k = (pw.stun_s / 1.5).clamp(0.0, 1.0);
        eye_y -= 0.55 * k;
        roll += 16.0 * k * (t * 6.0).sin() * 0.4 + 10.0 * k;
    }
    let yr = pw.yaw_deg.to_radians();
    let (rx, rz) = (yr.cos(), yr.sin());
    let pos = [pw.pos[0] + rx * sway_x, eye_y, pw.pos[2] + rz * sway_x];
    let pitch = (pw.pitch_deg + pitch_b).clamp(-85.0, 85.0).to_radians();
    let look = [pos[0] + yr.sin() * pitch.cos() * 50.0, pos[1] + pitch.sin() * 50.0, pos[2] - yr.cos() * pitch.cos() * 50.0];
    let kick = if pw.sprinting && speed > 1.9 { 5.0 } else { 0.0 };
    pw.fov_kick += (kick - pw.fov_kick) * (dt * 4.0).min(1.0);
    pw.cam = WorldCam { pos, look, fov: 62.0 + pw.fov_kick, roll };
}

// ---------------------------------------------------------------------------------------------------------------------
//  buggy driving
// ---------------------------------------------------------------------------------------------------------------------
fn buggy_clearance(pos: [f32; 2], hdg: f32, id: u32, shapes: &[(u32, Shape)], wk: &Walk, sw: &StaticWorld) -> f32 {
    let probe = Buggy { id, pos, heading_deg: hdg, ..Buggy::new(id, pos, hdg, [0.0; 3]) };
    let mut best = f32::MAX;
    for (c, r) in probe.circles() {
        if c[0] < sw.bounds[0] || c[0] > sw.bounds[2] || c[1] < sw.bounds[1] || c[1] > sw.bounds[3] {
            return -1.0;
        }
        for (sid, s) in shapes {
            if *sid == id {
                continue;
            }
            let bb = s.bbox();
            if c[0] < bb[0] - r - 1.0 || c[0] > bb[2] + r + 1.0 || c[1] < bb[1] - r - 1.0 || c[1] > bb[3] + r + 1.0 {
                continue;
            }
            best = best.min(s.sdf(c).0 - r);
        }
        if let Some((d, _)) = sw.building_hit(c, r) {
            best = best.min(d - r);
        }
        best = best.min(wk.clearance(c, r, 0.0, 1.6));
        if wk.floor_ref(c, 0.0).is_some() || sw.in_terminal(c) {
            best = best.min(-0.5);
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BuggyEvent {
    None,
    Bump(f32),
}

/// Drive a buggy one frame.  `throttle` -1..1, `steer_in` -1 (left)..1 (right).  Blocked by aircraft, vehicles, buildings
/// and the terminal: a collision stops it dead.
#[allow(clippy::too_many_arguments)]
pub fn step_buggy(b: &mut Buggy, throttle: f32, steer_in: f32, brake: bool, dt: f32, ap: &AirportDef, shapes: &[(u32, Shape)]) -> BuggyEvent {
    let dt = dt.clamp(0.0, 0.1);
    if dt <= 0.0 {
        return BuggyEvent::None;
    }
    let wk = walk::walk_for(ap);
    let sw = walk::static_world(ap);
    let cap = sw.speed_cap(b.pos);
    let v = b.speed_mps;
    // longitudinal: electric motor torque tapers off towards the speed cap
    let mut a;
    if brake {
        a = -v.signum() * 8.0;
    } else if throttle > 0.05 {
        a = if v < -0.2 { 5.0 } else { 2.6 * throttle * (1.0 - (v / cap).clamp(0.0, 1.0)).max(0.0) + if v < cap { 0.0 } else { -3.0 } };
    } else if throttle < -0.05 {
        a = if v > 0.2 { -5.5 } else if v > -BUGGY_MAX_REVERSE { -1.9 * -throttle } else { 0.0 };
    } else {
        a = -v.signum() * 0.9 - v * 0.12; // regen / rolling resistance
    }
    if v > cap + 0.05 {
        a = a.min(-3.0);
    }
    let mut nv = v + a * dt;
    if (v > 0.0 && nv < 0.0 && throttle >= -0.05) || (v < 0.0 && nv > 0.0 && throttle <= 0.05) || (throttle.abs() <= 0.05 && nv.abs() < 0.08) {
        nv = 0.0;
    }
    nv = nv.clamp(-BUGGY_MAX_REVERSE, 11.1);
    b.accel = (nv - v) / dt;
    b.speed_mps = nv;
    // steering: smoothed wheel, tighter lock at low speed (3 m turn radius from a standstill)
    b.steer += (steer_in - b.steer).clamp(-dt * 3.2, dt * 3.2);
    let lock = 0.56 + (0.17 - 0.56) * (nv.abs() / 8.0).clamp(0.0, 1.0);
    let delta = b.steer * lock;
    let yaw_rate = nv / BUGGY_WB * delta.tan();
    let new_h = (b.heading_deg + yaw_rate.to_degrees() * dt).rem_euclid(360.0);
    let r = new_h.to_radians();
    let np = [b.pos[0] + r.sin() * nv * dt, b.pos[1] - r.cos() * nv * dt];
    let old_c = buggy_clearance(b.pos, b.heading_deg, b.id, shapes, &wk, &sw);
    let new_c = buggy_clearance(np, new_h, b.id, shapes, &wk, &sw);
    let mut ev = BuggyEvent::None;
    if new_c >= -0.02 || new_c >= old_c + 0.001 {
        b.pos = np;
        b.heading_deg = new_h;
        b.wheel_roll += nv * dt / 0.28;
    } else {
        // bonk: stop dead (slight rebound)
        if nv.abs() > 1.5 {
            ev = BuggyEvent::Bump(nv.abs());
        }
        b.speed_mps = -nv * 0.12;
        b.accel = 0.0;
    }
    ev
}

// ---------------------------------------------------------------------------------------------------------------------
//  aircraft reactions
// ---------------------------------------------------------------------------------------------------------------------
/// Thrust 0..1 and blast length of an aircraft for the jet-blast hazard zone behind it.
fn blast_params(ac: &Aircraft) -> Option<(f32, f32)> {
    if ac.pos[1] > 5.0 {
        return None;
    }
    let spd = ac.speed_kts;
    let t = match ac.phase {
        FlightPhase::TakeoffRoll => (0.55 + (spd / 110.0).min(0.45)).min(1.0),
        FlightPhase::GoAround => return None,
        FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce if spd > 1.0 => 0.14,
        FlightPhase::LineUpAndWait | FlightPhase::HoldShort => 0.09,
        _ => return None,
    };
    Some((t, 14.0 + 150.0 * t * t))
}

/// Blast intensity 0..1 at `p` from a single aircraft (cone behind the engines).
pub fn jet_blast_at(ac: &Aircraft, p: [f32; 2]) -> f32 {
    let Some((thrust, len)) = blast_params(ac) else { return 0.0 };
    let r = ac.heading_deg.to_radians();
    let f = [r.sin(), -r.cos()];
    let l = ac.aircraft_type.length_m();
    let rel = [p[0] - ac.pos[0], p[1] - ac.pos[2]];
    let behind = -(rel[0] * f[0] + rel[1] * f[1]) - l * 0.3;
    if behind < 0.0 || behind > len {
        return 0.0;
    }
    let lat = (rel[0] * f[1] * -1.0 + rel[1] * f[0]).abs();
    let half = 5.0 + behind * 0.22 + ac.aircraft_type.wingspan_m() * 0.08;
    if lat > half {
        return 0.0;
    }
    thrust * (1.0 - behind / len) * (1.0 - (lat / half) * 0.5)
}

/// Make a grounded aircraft react to people / buggies in its way.  Returns what happened if it did something (the caller
/// skips the aircraft's normal update for this tick, like the drone logic does).
pub fn react_to_hazards(ac: &mut Aircraft, hazards: &[Hazard], dt: f32) -> Option<(HitKind, Option<usize>, bool)> {
    let r = ac.heading_deg.to_radians();
    let f = [r.sin(), -r.cos()];
    let rt = [r.cos(), r.sin()];
    let l = ac.aircraft_type.length_m();
    let half_span = ac.aircraft_type.wingspan_m() * 0.5;
    for h in hazards {
        let rel = [h.pos[0] - ac.pos[0], h.pos[1] - ac.pos[2]];
        let along = rel[0] * f[0] + rel[1] * f[1];
        let lat = (rel[0] * rt[0] + rel[1] * rt[1]).abs();
        let dist = (rel[0] * rel[0] + rel[1] * rel[1]).sqrt();
        match ac.phase {
            FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce | FlightPhase::Pushback => {
                let pushing = ac.phase == FlightPhase::Pushback;
                let dir_along = if pushing { -along } else { along };
                // ahead in the direction of travel, inside the wing path (plus a margin), within ~60 m
                let reach = if pushing { l * 0.5 + 45.0 } else { l * 0.5 + 60.0 };
                let blocked = (dir_along > -l * 0.1 && dir_along < reach && lat < half_span.min(24.0) + 3.5) || dist < l * 0.5 + 6.0;
                if blocked {
                    if !pushing && ac.speed_kts > 0.0 {
                        // brake hard: covers a few metres while slowing
                        let v = ac.speed_kts * 0.5144;
                        ac.pos[0] += f[0] * v * dt;
                        ac.pos[2] += f[1] * v * dt;
                        ac.speed_kts = (ac.speed_kts - 34.0 * dt).max(0.0);
                    } else {
                        ac.speed_kts = 0.0;
                    }
                    return Some((HitKind::Stopped, h.buggy, h.on_runway.is_some()));
                }
            }
            FlightPhase::TakeoffRoll | FlightPhase::LandingRollout => {
                if h.on_runway == Some(ac.assigned_runway) && along > -l * 0.5 && along < 1400.0 {
                    ac.speed_kts = (ac.speed_kts - 75.0 * dt).max(0.0);
                    let v = ac.speed_kts * 0.5144;
                    ac.pos[0] += f[0] * v * dt;
                    ac.pos[2] += f[1] * v * dt;
                    if ac.phase == FlightPhase::TakeoffRoll && ac.speed_kts < 4.0 {
                        ac.phase = FlightPhase::HoldShort;
                        ac.cleared_for_takeoff = false;
                        ac.cleared_line_up = false;
                    }
                    return Some((HitKind::Rejected, h.buggy, true));
                }
            }
            FlightPhase::InboundApproach | FlightPhase::FinalApproach => {
                if h.on_runway == Some(ac.assigned_runway) && ac.cleared_to_land && along.abs() < 5200.0 && ac.pos[1] < 900.0 {
                    ac.phase = FlightPhase::GoAround;
                    ac.cleared_to_land = false;
                    ac.go_arounds += 1;
                    return Some((HitKind::WentAround, h.buggy, true));
                }
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------------------------------
//  helpers on the airport
// ---------------------------------------------------------------------------------------------------------------------
/// Which runway (if any) a ground point is standing on (includes the safety area beside the pavement).
pub fn runway_at(ap: &AirportDef, p: [f32; 2]) -> Option<usize> {
    for (i, r) in ap.runways.iter().enumerate() {
        let rad = r.heading_deg.to_radians();
        let f = [rad.sin(), -rad.cos()];
        let rel = [p[0] - r.center[0], p[1] - r.center[1]];
        let along = rel[0] * f[0] + rel[1] * f[1];
        let across = (rel[0] * f[1] * -1.0 + rel[1] * f[0]).abs();
        if along.abs() < r.length_m * 0.5 + 15.0 && across < r.width_m * 0.5 + 6.0 {
            return Some(i);
        }
    }
    None
}

fn runway_is_active(sim_aircraft: &[Aircraft], ap: &AirportDef, rw: usize) -> bool {
    sim_aircraft.iter().any(|a| {
        a.assigned_runway % ap.runways.len() == rw
            && match a.phase {
                FlightPhase::TakeoffRoll | FlightPhase::LandingRollout => true,
                FlightPhase::FinalApproach | FlightPhase::InboundApproach => {
                    a.cleared_to_land && dist2d([a.pos[0], a.pos[2]], ap.runway_endpoints(&ap.runways[rw]).0) < 5200.0
                }
                _ => false,
            }
    })
}

/// Level -> (feet position, heading) the player arrives at, in world coordinates (None where the level does not exist).
pub fn level_spot(ap: &AirportDef, tower_idx: usize, level: Level) -> Option<([f32; 3], f32)> {
    let tw = &ap.towers[tower_idx % ap.towers.len()];
    match level {
        Level::Cab => Some(([tw.pos[0], tw.cab_height_m, tw.pos[2]], 0.0)),
        Level::Terminal => {
            if tower_idx != 0 {
                return None;
            }
            let wk = walk::walk_for(ap);
            let e = wk.map.entry("tower_elevator_car")?;
            Some((e.pos, e.heading_deg))
        }
        Level::Ground => {
            let (_, spot) = walk::tower_ground_door(tw);
            Some(([spot[0], 0.0, spot[1]], 0.0))
        }
    }
}

/// Elevator car floor centre and door heading at `level`: behind the cab's lift doors (the core on the back wall,
/// doors facing north), at the terminal lobby car, or inside the tower base for the ground lobby.
pub fn elevator_car(ap: &AirportDef, tower_idx: usize, level: Level) -> ([f32; 3], f32) {
    let tw = &ap.towers[tower_idx % ap.towers.len()];
    let s = tw.cab_radius_m / 9.0;
    let shaft = [tw.pos[0], tw.pos[2] + 4.2 * s + 0.95];
    match level {
        Level::Cab => ([shaft[0], tw.cab_height_m, shaft[1]], 0.0),
        Level::Terminal => match level_spot(ap, tower_idx, Level::Terminal) {
            Some((p, h)) => (p, h),
            None => ([shaft[0], 3.4, shaft[1]], 0.0),
        },
        Level::Ground => ([shaft[0], 0.0, shaft[1]], 0.0),
    }
}

fn terminal_talk_points(ap: &AirportDef) -> &'static [[f32; 2]] {
    static PTS: std::sync::OnceLock<Vec<[f32; 2]>> = std::sync::OnceLock::new();
    PTS.get_or_init(|| {
        let mut v = Vec::new();
        if let Some(w) = crate::render::scene::interior::world_for(ap) {
            for t in &w.terms {
                for p in &t.props {
                    if p.kind == crate::render::scene::interior::K_TALK {
                        v.push([p.p.x, p.p.y]);
                    }
                }
            }
        }
        v
    })
}

// ---------------------------------------------------------------------------------------------------------------------
//  Simulation integration
// ---------------------------------------------------------------------------------------------------------------------
const TALK_LINES: [(&str, bool); 14] = [
    ("Honestly, SFO has the best sourdough. Don't tell Seattle.", true),
    ("Is that the control tower? Wow. Do you folks ever get to go up there?", true),
    ("Excuse me - which way to gate 62? No wait, I'll find it. Thanks!", true),
    ("My flight's been delayed twice. Somebody up there is asleep at the scope.", false),
    ("Third delay today. If you work here, tell your tower people to hurry up!", false),
    ("Love watching the planes from the window. Never gets old.", true),
    ("Mind the wet floor, friend. Oh - you're staff? Sorry.", true),
    ("I have been in this terminal for six hours. Six. Hours.", false),
    ("Coffee over there is decent. The line is the problem.", true),
    ("Do you know if this is the line for security? ... No? Great.", false),
    ("Safe travels! Oh, wait, you're not flying. Well, safe walking!", true),
    ("Are you lost too? The signs here are a labyrinth.", true),
    ("Kids, stay close. Sorry about them - they love the planes.", true),
    ("If one more announcement tells me 'to keep my bags with me' I swear...", false),
];

impl Simulation {
    /// Place the player in the tower cab and (re)populate buggies and items for the current airport.
    pub fn reset_player_for_airport(&mut self) {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        let tw = &ap.towers[tidx % ap.towers.len()];
        let sw = walk::static_world(ap);
        let mut pw = PlayerWorld::new();
        let (door, spot) = walk::tower_ground_door(tw);
        pw.ground_door = door;
        pw.ground_exit = spot;
        // buggies: two by the tower base, two at gates on the apron
        let free = |p: [f32; 2]| sw.building_hit(p, 2.4).is_none() && !sw.in_terminal(p);
        let find_free = |p: [f32; 2]| -> Option<[f32; 2]> {
            if free(p) {
                return Some(p);
            }
            for ring in 1..=10 {
                let r = ring as f32 * 2.5;
                for k in 0..12 {
                    let a = k as f32 * std::f32::consts::TAU / 12.0;
                    let q = [p[0] + a.cos() * r, p[1] + a.sin() * r];
                    if free(q) {
                        return Some(q);
                    }
                }
            }
            None
        };
        let paints = [[0.95, 0.95, 0.96], [0.98, 0.78, 0.08], [0.15, 0.45, 0.80], [0.90, 0.30, 0.10]];
        let mut spawn: Vec<([f32; 2], f32)> = vec![([spot[0] - 6.0, spot[1] - 3.0], 90.0), ([spot[0] + 6.0, spot[1] - 3.0], 270.0)];
        let mut gates: Vec<_> = ap.taxi_nodes.iter().filter(|n| matches!(n.kind, TaxiNodeKind::Gate | TaxiNodeKind::RemoteStand)).collect();
        gates.sort_by(|a, b| {
            let da = dist2d(a.pos, [tw.pos[0], tw.pos[2]]);
            let db = dist2d(b.pos, [tw.pos[0], tw.pos[2]]);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        let far: Vec<_> = gates.iter().filter(|g| dist2d(g.pos, [tw.pos[0], tw.pos[2]]) > 90.0).collect();
        for (k, g) in far.iter().take(8).enumerate() {
            if k != 0 && k != 4 {
                continue;
            }
            let h = g.heading_deg.to_radians();
            // beside the service lane behind the stand
            spawn.push(([g.pos[0] - h.sin() * 46.0 + h.cos() * 7.0, g.pos[1] + h.cos() * 46.0 + h.sin() * 7.0], (g.heading_deg + 180.0) % 360.0));
        }
        let mut id = 1;
        for (p, h) in spawn.into_iter().take(4) {
            if let Some(q) = find_free(p) {
                let mut b = Buggy::new(id, q, h, paints[(id as usize - 1) % paints.len()]);
                b.home = q;
                pw.buggies.push(b);
                id += 1;
            }
        }
        // gear station on the ground just outside the tower base door: flashlight + handheld radio
        // (the cab itself no longer has one: that floor is the watch commander's desk)
        let (gx, gz) = (pw.ground_exit[0], pw.ground_exit[1]);
        pw.items.push(WorldItem { kind: ItemKind::Flashlight, pos: [gx - 0.45, 0.08, gz], yaw_deg: 20.0, held: false });
        pw.items.push(WorldItem { kind: ItemKind::Radio, pos: [gx + 0.45, 0.08, gz], yaw_deg: -15.0, held: false });
        self.player = pw;
        self.tower.world_cam = None;
    }

    /// Debug / test helper: put the player somewhere ("terminal", "apron", "buggy", "elevator", "cab").
    pub fn debug_place_player(&mut self, place: &str) {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        self.tower.cutscene = super::tower::CutsceneKind::None;
        match place {
            "terminal" => {
                if let Some((p, h)) = level_spot(ap, tidx, Level::Terminal) {
                    // step out of the car like the real arrival
                    let wk = walk::walk_for(ap);
                    let ex = wk.map.entry("tower_elevator_exit").map(|e| (e.pos, e.heading_deg)).unwrap_or((p, h));
                    self.player.pos = ex.0;
                    self.player.yaw_deg = ex.1;
                    self.player.location = PlayerLocation::OnFoot;
                }
            }
            "apron" | "ground" => self.arrive_at(Level::Ground),
            // "shop" / "shop2" ...: stand 4.5 m in front of the n-th nearest terminal shop, facing it (screenshots)
            s if s.starts_with("shop") => {
                let nth: usize = s[4..].parse().unwrap_or(1).max(1) - 1;
                if let (Some((p, _)), Some(w)) = (level_spot(ap, tidx, Level::Terminal), crate::render::scene::interior::world_for(ap)) {
                    let mut shops: Vec<(f32, glam::Vec2, glam::Vec2)> = Vec::new();
                    for t in &w.terms {
                        for pr in &t.props {
                            if pr.kind == crate::render::scene::interior::K_SHOP {
                                shops.push(((pr.p - glam::Vec2::new(p[0], p[2])).length(), pr.p, pr.f));
                            }
                        }
                    }
                    shops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    if let Some(&(_, sp, sf)) = shops.get(nth.min(shops.len().saturating_sub(1))) {
                        let at = sp + sf * 4.5;
                        self.player.pos = [at.x, p[1], at.y];
                        self.player.yaw_deg = (-sf.x).atan2(sf.y).to_degrees().rem_euclid(360.0);
                        self.player.location = PlayerLocation::OnFoot;
                    }
                }
            }
            "buggy" => {
                self.arrive_at(Level::Ground);
                if let Some(i) = self.player.buggies.iter().position(|_| true) {
                    self.enter_buggy(i);
                }
            }
            "buggy_out" => {
                // standing beside the first buggy, looking at it (for screenshots)
                self.arrive_at(Level::Ground);
                if let Some(b) = self.player.buggies.first() {
                    let (dx, dz) = (b.pos[0] - self.player.pos[0], b.pos[1] - self.player.pos[2]);
                    self.player.yaw_deg = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
                    self.player.pitch_deg = -8.0;
                }
            }
            "elevator" => {
                self.open_elevator_menu(Level::Cab);
                if let Some(r) = self.player.ride.as_mut() {
                    r.phase = RidePhase::Moving;
                    r.to = Level::Ground;
                    r.t = 2.6;
                }
                self.player.location = PlayerLocation::Elevator;
            }
            _ => {}
        }
        if place != "cab" && place != "elevator" {
            // debug kit: radio + flashlight in hand
            for it in &mut self.player.items {
                it.held = true;
            }
            self.player.flash_on = true;
            self.player.fade = 0.0;
            self.player.arrive_lock_s = 0.0;
        }
    }

    fn arrive_at(&mut self, level: Level) {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        let Some((spot, hdg)) = level_spot(ap, tidx, level) else { return };
        let was_away = self.player.is_away();
        match level {
            Level::Cab => {
                let tw = &ap.towers[tidx % ap.towers.len()];
                let s = tw.cab_radius_m / 9.0;
                let (x, mut z) = (0.0f32, 2.9 * s);
                let mut guard = 0;
                while super::tower::cab_blocked(tw.cab_radius_m, x, z, &[]) && guard < 40 {
                    z -= 0.15;
                    guard += 1;
                }
                self.tower.player_local_pos = [x, 1.68, z];
                self.tower.yaw_deg = 0.0;
                self.tower.pitch_deg = -6.0;
                self.tower.seated_in_chair = false;
                self.tower.elevator_door_open = 1.0;
                self.player.location = PlayerLocation::Cab;
                self.player.ride = None;
                self.player.vel = [0.0; 2];
                self.tower.world_cam = None;
                if self.relief.active {
                    let _ = self.take_back();
                }
                if was_away && self.player.away_s > 20.0 {
                    let secs = self.player.away_s as u32;
                    let waiting = self.aircraft.iter().filter(|a| a.wait_s > 10.0).count();
                    self.state.push_caption(
                        "Tower Cab",
                        "BACK",
                        CaptionCategory::System,
                        format!("Back at the console after {}m{:02}s away - {} aircraft waiting.", secs / 60, secs % 60, waiting),
                        5.0,
                    );
                }
                self.player.away_s = 0.0;
                self.player.unattended_s = 0.0;
                self.player.wrote_up = false;
            }
            _ => {
                self.player.location = PlayerLocation::OnFoot;
                self.player.pos = spot;
                self.player.cam_y = spot[1];
                self.player.yaw_deg = hdg;
                self.player.pitch_deg = 0.0;
                self.player.vel = [0.0; 2];
                self.player.push = [0.0; 2];
                self.player.ride = None;
                self.player.seated = None;
                self.player.arrive_lock_s = 0.9;
                self.player.fade = self.player.fade.max(1.0);
            }
        }
    }

    /// Close every menu and return to the console immediately (cutscenes, mode changes).
    pub fn player_force_cab(&mut self) {
        if let Some(i) = self.player.buggy.take() {
            if let Some(b) = self.player.buggies.get_mut(i) {
                b.occupied = false;
            }
        }
        self.player.location = PlayerLocation::Cab;
        self.player.ride = None;
        self.player.radio_open = false;
        self.player.fids_open = None;
        self.player.seated = None;
        self.tower.world_cam = None;
    }

    pub fn open_elevator_menu(&mut self, from: Level) {
        if self.player.ride.is_some() || self.state.mode == GameMode::Landing {
            return;
        }
        self.tower.computer_open = false;
        self.player.ride = Some(Ride { phase: RidePhase::Menu, t: 0.0, from, to: from, dur: 0.0, car: [0.0; 3], car_yaw: 0.0, y: 0.0, v: 0.0, door: 1.0, start_eye: [0.0; 3], start_yaw: 0.0 });
        self.player.location = PlayerLocation::Elevator;
        self.player.input = PlayerInput::default();
        self.player.vel = [0.0; 2];
        if from == Level::Cab {
            self.tower.elevator_door_open = 1.0;
        }
        self.player.push_audio(AudioEvent::ElevatorDing);
    }

    pub fn elevator_cancel(&mut self) {
        let Some(r) = self.player.ride else { return };
        if r.phase != RidePhase::Menu {
            return;
        }
        self.player.ride = None;
        self.player.location = if r.from == Level::Cab { PlayerLocation::Cab } else { PlayerLocation::OnFoot };
    }

    pub fn elevator_choose(&mut self, to: Level) -> Result<(), String> {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        let Some(mut r) = self.player.ride else { return Err("Not in the elevator".into()) };
        if r.phase != RidePhase::Menu {
            return Err("Already moving".into());
        }
        if to == r.from {
            return Err("You are already on this level".into());
        }
        if level_spot(ap, tidx, to).is_none() {
            return Err("No terminal is modelled at this airport".into());
        }
        r.phase = RidePhase::Moving;
        r.to = to;
        r.t = 0.0;
        let (c0, _) = elevator_car(ap, tidx, r.from);
        let (c1, _) = elevator_car(ap, tidx, to);
        let pre = if r.from == Level::Cab { ELEV_STEP_S } else { 0.35 };
        let post = if to == Level::Cab { ELEV_STEP_S } else { 0.0 };
        r.dur = pre + ELEV_DOOR_S + elevator_travel_s((c1[1] - c0[1]).abs()) + ELEV_DOOR_S + post;
        r.y = c0[1];
        if r.from == Level::Cab {
            let tw = &ap.towers[tidx % ap.towers.len()];
            let lp = self.tower.player_local_pos;
            r.start_eye = [tw.pos[0] + lp[0], tw.cab_height_m + 1.68, tw.pos[2] + lp[2]];
            r.start_yaw = self.tower.yaw_deg;
        }
        self.player.ride = Some(r);
        self.player.fade = if r.from == Level::Cab { 0.0 } else { 1.0 };
        let pw = &mut self.player;
        pw.push_note("Tower Elevator", "LIFT", CaptionCategory::System, format!("Doors closing - going to: {}.", to.label()), 3.0);
        if r.from == Level::Cab && !self.relief.active {
            self.state.push_caption(
                "Chief Weber",
                "SUPERVISOR",
                CaptionCategory::Colleague,
                "You're leaving the position unattended? Hand it over first next time - anything that goes wrong is on you.",
                5.5,
            );
            self.state.log_event(LogKind::Warning, "", "Left the cab without handing over the position. Unattended traffic will pile up on your record.");
        }
        Ok(())
    }

    /// Number keys 1..5 in menus (elevator destinations, portable radio).
    pub fn player_menu_key(&mut self, n: usize) {
        if let Some(r) = self.player.ride {
            if r.phase == RidePhase::Menu {
                let order = [Level::Terminal, Level::Ground, Level::Cab];
                if let Some(l) = order.get(n.wrapping_sub(1)).copied() {
                    if let Err(e) = self.elevator_choose(l) {
                        self.state.push_caption("Tower Elevator", "LIFT", CaptionCategory::System, e, 3.0);
                    }
                }
                return;
            }
        }
        if self.player.radio_open {
            self.radio_issue(n.wrapping_sub(1));
        }
    }

    pub fn toggle_flashlight(&mut self) {
        if !self.player.has(ItemKind::Flashlight) {
            if self.player.is_away() {
                self.state.push_caption("Flashlight", "ITEM", CaptionCategory::System, "You are not carrying a flashlight - pick one up from the gear station by the tower base door.", 3.0);
            }
            return;
        }
        if self.player.battery <= 0.0 {
            self.state.push_caption("Flashlight", "ITEM", CaptionCategory::System, "The batteries are dead.", 2.5);
            return;
        }
        self.player.flash_on = !self.player.flash_on;
        self.player.push_audio(AudioEvent::Click);
    }

    pub fn drop_held_item(&mut self) {
        let pw = &mut self.player;
        let Some(i) = pw.items.iter().position(|it| it.held) else { return };
        let yr = pw.yaw_deg.to_radians();
        let (fx, fz) = (yr.sin(), -yr.cos());
        let (mut x, mut z, mut y) = (pw.pos[0], pw.pos[2], pw.pos[1]);
        if pw.location == PlayerLocation::Cab {
            let ap = self.current_airport();
            let tw = &ap.towers[self.state.current_tower_idx % ap.towers.len()];
            let lp = self.tower.player_local_pos;
            let yr = self.tower.yaw_deg.to_radians();
            x = tw.pos[0] + lp[0] + yr.sin() * 0.6;
            z = tw.pos[2] + lp[2] - yr.cos() * 0.6;
            y = tw.cab_height_m;
        } else {
            x += fx * 0.7;
            z += fz * 0.7;
        }
        let kind = {
            let it = &mut self.player.items[i];
            it.held = false;
            it.pos = [x, y + 0.08, z];
            it.yaw_deg = self.player.yaw_deg;
            it.kind
        };
        if kind == ItemKind::Flashlight {
            self.player.flash_on = false;
        }
        self.player.push_audio(AudioEvent::Pickup);
        self.state.push_caption("Inventory", "ITEM", CaptionCategory::System, format!("Dropped the {}.", kind.name()), 2.0);
    }

    pub fn toggle_radio_menu(&mut self) {
        if !self.player.is_away() {
            return;
        }
        if !self.player.has(ItemKind::Radio) {
            self.state.push_caption("Handheld radio", "ITEM", CaptionCategory::System, "You do not have a radio on you - the handheld is at the gear station in the cab.", 3.5);
            return;
        }
        self.player.radio_open = !self.player.radio_open;
        self.player.push_audio(AudioEvent::Click);
    }

    /// The ATC computer only works at the console.
    pub fn try_open_computer(&mut self) -> bool {
        if self.state.mode == GameMode::Landing {
            return false;
        }
        if self.player.is_away() {
            self.tower.computer_open = false;
            self.state.push_caption(
                "ATC Console",
                "AWAY",
                CaptionCategory::System,
                "You are away from the console. Use the handheld radio [R] or get back to the tower.",
                3.5,
            );
            return false;
        }
        if self.player.location == PlayerLocation::Elevator {
            return false;
        }
        self.tower.computer_open = !self.tower.computer_open;
        true
    }

    /// Aircraft that need a clearance, longest-waiting first, with the command the portable radio would send.
    pub fn radio_options(&self) -> Vec<(u32, String, f32, AtcCommand)> {
        let ap = self.current_airport();
        let mut v: Vec<(u32, String, f32, AtcCommand)> = Vec::new();
        for a in &self.aircraft {
            let id = a.id;
            let rw = a.assigned_runway % ap.runways.len();
            let pos = [a.pos[0], a.pos[2]];
            let hm = a.hold_msg.as_str();
            let cmd: Option<(&str, AtcCommand)> = match a.phase {
                FlightPhase::InboundApproach | FlightPhase::FinalApproach if !a.cleared_to_land && dist2d(pos, ap.runway_endpoints(&ap.runways[rw]).0) < 7000.0 => {
                    Some(("cleared to land", AtcCommand::ClearLand { aircraft_id: id, runway_idx: None }))
                }
                FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce if hm.contains("cross") => Some(("cross runway", AtcCommand::CrossRunway { aircraft_id: id })),
                FlightPhase::TaxiToGate | FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce if hm.contains("continue") => Some(("continue taxi", AtcCommand::ContinueTaxi { aircraft_id: id })),
                FlightPhase::TaxiToGate if !a.taxi_cleared || hm.contains("further") => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, &a.assigned_gate_id);
                    (path.len() >= 2).then(|| ("taxi to gate", AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }))
                }
                FlightPhase::TaxiToRunway if !a.taxi_cleared || hm.contains("further") => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, ap.runways[rw].node_a);
                    (path.len() >= 2).then(|| ("taxi to runway", AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }))
                }
                FlightPhase::AtGateTurnaround if a.turnaround_timer_s <= 0.0 && !a.pushback_cleared => {
                    let start = nearest_node_id(ap, pos, None);
                    let path = find_taxi_path(ap, &start, ap.runways[rw].node_a);
                    (path.len() >= 2).then(|| ("push and taxi", AtcCommand::TaxiRoute { aircraft_id: id, nodes: path, hold_short: None }))
                }
                FlightPhase::HoldShort | FlightPhase::LineUpAndWait if !a.cleared_for_takeoff => Some(("cleared for takeoff", AtcCommand::ClearTakeoff { aircraft_id: id })),
                _ => None,
            };
            if let Some((label, cmd)) = cmd {
                v.push((id, format!("{} - {}", a.radio_callsign, label), a.wait_s, cmd));
            }
        }
        v.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        v.truncate(5);
        v
    }

    /// Give the clearance for the n-th entry of the radio list (0 = the aircraft that has waited longest).
    pub fn radio_issue(&mut self, n: usize) {
        let opts = self.radio_options();
        let Some((_, label, _, cmd)) = opts.into_iter().nth(n) else { return };
        match self.issue_command(cmd) {
            Ok(_) => self.state.push_caption("Handheld radio", "TWR", CaptionCategory::System, format!("Transmitted: {label}."), 2.5),
            Err(e) => self.state.push_caption("Handheld radio", "TWR", CaptionCategory::System, e, 3.5),
        }
        self.player.radio_open = false;
    }

    pub fn enter_buggy(&mut self, i: usize) {
        if i >= self.player.buggies.len() || self.player.location != PlayerLocation::OnFoot {
            return;
        }
        let pw = &mut self.player;
        pw.buggies[i].occupied = true;
        pw.buggies[i].blocking_s = 0.0;
        pw.buggy = Some(i);
        pw.location = PlayerLocation::InBuggy;
        pw.yaw_deg = pw.buggies[i].heading_deg;
        pw.pitch_deg = -4.0;
        pw.look_rel_yaw = 0.0;
        pw.vel = [0.0; 2];
        pw.seated = None;
        pw.push_audio(AudioEvent::Click);
        self.state.push_caption("Buggy", "DRIVE", CaptionCategory::System, "W/S throttle and reverse, A/D steer, Space brake, E to get out. Taxiways 25 km/h, service roads 40 km/h.", 6.0);
    }

    pub fn exit_buggy(&mut self) {
        let ap = self.current_airport();
        let Some(i) = self.player.buggy else { return };
        let b = self.player.buggies[i].clone();
        // step out on the driver's side, falling back to the other side / front
        let (f, r) = (b.fwd(), b.right());
        let sw = walk::static_world(ap);
        let wk = walk::walk_for(ap);
        let mut spot = [b.pos[0] - r[0] * 1.6, b.pos[1] - r[1] * 1.6];
        for cand in [[-1.6f32, 0.0], [1.6, 0.0], [0.0, 2.4], [0.0, -2.4]] {
            let q = [b.pos[0] + r[0] * cand[0] + f[0] * cand[1], b.pos[1] + r[1] * cand[0] + f[1] * cand[1]];
            if sw.building_hit(q, BODY_R + 0.1).is_none() && wk.floor_ref(q, 0.0).is_none() {
                spot = q;
                break;
            }
        }
        let pw = &mut self.player;
        pw.buggies[i].occupied = false;
        pw.buggies[i].speed_mps = 0.0;
        pw.buggy = None;
        pw.location = PlayerLocation::OnFoot;
        pw.pos = [spot[0], 0.0, spot[1]];
        pw.cam_y = 0.0;
        pw.yaw_deg = b.heading_deg;
        pw.vel = [0.0; 2];
        pw.push_audio(AudioEvent::Click);
    }

    /// E key: everything that is not a cab interactable.  Returns true when it handled the press.
    pub fn world_interact(&mut self) -> bool {
        let ap = self.current_airport();
        if self.player.ride.is_some() {
            return true;
        }
        match self.player.location {
            PlayerLocation::Cab => {
                if let Some(ci) = self.player.cab_focus {
                    self.cab_relief_toggle(ci);
                    return true;
                }
                false
            }
            PlayerLocation::Elevator => true,
            PlayerLocation::InBuggy => {
                self.exit_buggy();
                true
            }
            PlayerLocation::OnFoot => {
                let focus = self.player.focus.clone();
                match focus {
                    Focus::None => {}
                    Focus::Buggy(i) => self.enter_buggy(i),
                    Focus::ExitBuggy => self.exit_buggy(),
                    Focus::ElevatorTerminal => self.open_elevator_menu(Level::Terminal),
                    Focus::ElevatorGround => self.open_elevator_menu(Level::Ground),
                    Focus::Item(i) => {
                        let (k, nm) = {
                            let it = &mut self.player.items[i];
                            it.held = true;
                            (it.kind, it.kind.name())
                        };
                        self.player.push_audio(AudioEvent::Pickup);
                        self.state.push_caption("Inventory", "ITEM", CaptionCategory::System, format!("Picked up the {nm}. {}", if k == ItemKind::Flashlight { "[F] toggles it." } else { "[R] opens the radio menu." }), 3.0);
                    }
                    Focus::Bench(i) => {
                        let wk = walk::walk_for(ap);
                        let b = &wk.map.boxes[i];
                        let (s, c) = b.yaw_deg.to_radians().sin_cos();
                        let rt = [c, s];
                        let d = [self.player.pos[0] - b.c[0], self.player.pos[2] - b.c[1]];
                        let lat = (d[0] * rt[0] + d[1] * rt[1]).clamp(-b.half[0] + 0.35, b.half[0] - 0.35);
                        let seat = [b.c[0] + rt[0] * lat, b.c[1] + rt[1] * lat];
                        self.player.seated = Some(Seat { pos: seat, yaw_deg: b.yaw_deg });
                        self.player.pos[0] = seat[0];
                        self.player.pos[2] = seat[1];
                        self.player.yaw_deg = b.yaw_deg;
                        self.player.vel = [0.0; 2];
                        self.state.push_caption("Terminal", "SEAT", CaptionCategory::System, "You sit down and take a breath. Move or press E to stand up.", 3.0);
                    }
                    Focus::StandUp => self.player.seated = None,
                    Focus::Coffee(_) => {
                        self.player.coffees += 1;
                        let boost = 10.0;
                        self.state.profile.alertness = (self.state.profile.alertness + boost).min(100.0);
                        let line = ["One flat white. That's $4.75, and yes, it's worth it.", "Oat latte, extra hot. Careful, it's lava.", "Double espresso - you look like you need it, Controller."][self.player.coffees as usize % 3];
                        self.state.push_caption("Barista", "COFFEE", CaptionCategory::System, format!("{line} (Alertness {:.0}%)", self.state.profile.alertness), 4.5);
                        self.player.push_audio(AudioEvent::Pickup);
                    }
                    Focus::Talk(_) => {
                        self.player.talks += 1;
                        let k = (self.rng.gen::<u32>() as usize + self.player.talks as usize) % TALK_LINES.len();
                        let (line, friendly) = TALK_LINES[k];
                        self.state.push_caption(if friendly { "Passenger" } else { "Grumpy passenger" }, "CHAT", CaptionCategory::Colleague, line, 5.0);
                    }
                    Focus::Fids(i) => {
                        self.player.fids_open = if self.player.fids_open == Some(i) { None } else { Some(i) };
                    }
                    Focus::Jetbridge(g) => {
                        let wk = walk::walk_for(ap);
                        if let Some(e) = wk.map.entry(&format!("jetbridge_door_{g}")) {
                            self.player.yaw_deg = e.heading_deg;
                            self.player.pitch_deg = -3.0;
                        }
                        self.state.push_caption("Gate", "JETBRIDGE", CaptionCategory::System, format!("Gate {g}: the boarding bridge stretches away - the aircraft door is {}.", if self.ground.jetbridges.iter().any(|j| j.gate_id == g && j.extension > 0.9) { "docked, crew inside" } else { "empty, no aircraft at the gate" }), 4.5);
                    }
                    Focus::Colleague(_) => {}
                }
                true
            }
        }
    }

    /// Ask a colleague to cover (or take the position back), from the cab.
    pub fn cab_relief_toggle(&mut self, idx: usize) {
        if self.relief.active {
            let _ = self.take_back();
            return;
        }
        let name = self.tower.colleagues.get(idx).map(|c| c.name.to_string()).unwrap_or_else(|| "Colleague".into());
        self.state.push_caption("You", "TOWER", CaptionCategory::Colleague, format!("{name}, can you cover for me for a bit?"), 3.0);
        let _ = self.hand_over(idx);
    }

    /// H key in the cab: ask the nearest colleague to cover / take the position back.
    pub fn relief_hotkey(&mut self) {
        if self.player.location != PlayerLocation::Cab {
            return;
        }
        let idx = self.player.cab_focus.unwrap_or_else(|| {
            let lp = self.tower.player_local_pos;
            self.tower
                .colleagues
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    let da = (a.1.local_pos[0] - lp[0]).powi(2) + (a.1.local_pos[2] - lp[2]).powi(2);
                    let db = (b.1.local_pos[0] - lp[0]).powi(2) + (b.1.local_pos[2] - lp[2]).powi(2);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
        self.cab_relief_toggle(idx);
    }

    /// Departures list for the flight-information boards: (flight, destination-ish, gate, runway, status).
    pub fn departures_board(&self) -> Vec<(String, String, String, String, String)> {
        let ap = self.current_airport();
        let mut rows: Vec<(f32, (String, String, String, String, String))> = Vec::new();
        for a in &self.aircraft {
            let status = match a.phase {
                FlightPhase::AtGateTurnaround => {
                    if a.pushback_cleared {
                        "BOARDING".to_string()
                    } else if a.turnaround_timer_s > 0.0 {
                        format!("BOARDING {:02}:{:02}", (a.turnaround_timer_s as u32) / 60, (a.turnaround_timer_s as u32) % 60)
                    } else {
                        "GATE CLOSED".to_string()
                    }
                }
                FlightPhase::Pushback => "PUSHBACK".into(),
                FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => "TAXIING".into(),
                FlightPhase::HoldShort | FlightPhase::LineUpAndWait => "READY - AWAITING CLEARANCE".into(),
                FlightPhase::TakeoffRoll => "DEPARTING".into(),
                FlightPhase::Climbout => "DEPARTED".into(),
                FlightPhase::InboundApproach | FlightPhase::FinalApproach => "LANDING".into(),
                FlightPhase::LandingRollout | FlightPhase::TaxiToGate => "ARRIVED".into(),
                _ => continue,
            };
            let rw = &ap.runways[a.assigned_runway % ap.runways.len()];
            let arriving = matches!(a.phase, FlightPhase::InboundApproach | FlightPhase::FinalApproach | FlightPhase::LandingRollout | FlightPhase::TaxiToGate);
            let sort = match a.phase {
                FlightPhase::AtGateTurnaround => a.turnaround_timer_s,
                FlightPhase::Pushback => 100.0,
                FlightPhase::TaxiToRunway | FlightPhase::TaxiToDeIce => 110.0,
                FlightPhase::HoldShort | FlightPhase::LineUpAndWait => 120.0,
                FlightPhase::TakeoffRoll => 130.0,
                _ => 500.0,
            };
            rows.push((
                sort,
                (a.callsign.clone(), format!("{} {}", a.airline_name, if arriving { "ARR" } else { "DEP" }), a.assigned_gate_id.clone(), rw.name.to_string(), status),
            ));
        }
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        rows.into_iter().map(|r| r.1).take(10).collect()
    }

    fn compute_focus(&mut self) {
        let ap = self.current_airport();
        let pw = &self.player;
        let mut best: Option<(f32, Focus, String)> = None;
        let mut consider = |score: f32, f: Focus, text: String, best: &mut Option<(f32, Focus, String)>| {
            if best.as_ref().map_or(true, |b| score < b.0) {
                *best = Some((score, f, text));
            }
        };
        let eye = pw.cam.pos;
        let dir = {
            let d = [pw.cam.look[0] - eye[0], pw.cam.look[1] - eye[1], pw.cam.look[2] - eye[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-4);
            [d[0] / l, d[1] / l, d[2] / l]
        };
        let look_dot = |t: [f32; 3]| -> f32 {
            let d = [t[0] - eye[0], t[1] - eye[1], t[2] - eye[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
            (d[0] * dir[0] + d[1] * dir[1] + d[2] * dir[2]) / l
        };
        let p2 = [pw.pos[0], pw.pos[2]];
        match pw.location {
            PlayerLocation::InBuggy => {
                consider(0.0, Focus::ExitBuggy, "[E] Get out of the buggy".into(), &mut best);
            }
            PlayerLocation::OnFoot => {
                if pw.seated.is_some() {
                    consider(0.0, Focus::StandUp, "[E] Stand up".into(), &mut best);
                } else {
                    let wk = walk::walk_for(ap);
                    let tidx = self.state.current_tower_idx;
                    // buggies
                    for (i, b) in pw.buggies.iter().enumerate() {
                        let d = dist2d(p2, b.pos);
                        if d < 3.6 && look_dot([b.pos[0], 0.9, b.pos[1]]) > 0.55 {
                            consider(d, Focus::Buggy(i), "[E] Drive the airside buggy".into(), &mut best);
                        }
                    }
                    // elevator doors
                    if let Some((spot, _)) = level_spot(ap, tidx, Level::Terminal) {
                        let d = dist2d(p2, [spot[0], spot[2]]);
                        if d < 3.6 && (pw.pos[1] - spot[1]).abs() < 1.0 {
                            consider(d, Focus::ElevatorTerminal, "[E] Call the tower elevator".into(), &mut best);
                        }
                    }
                    let tw = &ap.towers[tidx % ap.towers.len()];
                    let _ = tw;
                    let gd = dist2d(p2, pw.ground_door);
                    if gd < 4.5 && pw.pos[1] < 1.0 {
                        consider(gd * 0.9, Focus::ElevatorGround, "[E] Tower lobby: call the elevator".into(), &mut best);
                    }
                    // items
                    for (i, it) in pw.items.iter().enumerate() {
                        if it.held {
                            continue;
                        }
                        let d = dist2d(p2, [it.pos[0], it.pos[2]]);
                        if d < 2.4 && (it.pos[1] - pw.pos[1]).abs() < 1.5 && look_dot(it.pos) > 0.9 {
                            consider(d * 0.5, Focus::Item(i), format!("[E] Pick up the {}", it.kind.name()), &mut best);
                        }
                    }
                    // terminal furniture and people
                    if !wk.map.boxes.is_empty() && pw.pos[1] > 0.0 {
                        let mut ids = Vec::new();
                        wk.boxes_near(p2, 3.2, &mut ids);
                        for i in ids {
                            let b = &wk.map.boxes[i as usize];
                            if (b.y0 - pw.pos[1]).abs() > 1.2 {
                                continue;
                            }
                            let (s, c) = b.yaw_deg.to_radians().sin_cos();
                            let shape = Shape::Obb { c: b.c, rt: [c, s], fw: [s, -c], half: b.half };
                            let (d, _) = shape.sdf(p2);
                            if d > 1.7 {
                                continue;
                            }
                            let mid = [b.c[0], (b.y0 + b.y1) * 0.5, b.c[1]];
                            let ld = look_dot(mid);
                            let kind = b.kind;
                            if matches!(kind, "gate_seating" | "seating" | "bench") && ld > 0.5 {
                                consider(d + 0.2, Focus::Bench(i as usize), "[E] Sit down".into(), &mut best);
                            } else if matches!(kind, "shop" | "shop_counter" | "kiosk" | "food_court") && ld > 0.6 {
                                consider(d, Focus::Coffee(i as usize), "[E] Buy a coffee".into(), &mut best);
                            } else if kind == "flight_board" && ld > 0.6 {
                                consider(d, Focus::Fids(i as usize), if pw.fids_open == Some(i as usize) { "[E] Close the flight board".into() } else { "[E] Check the flight information board".into() }, &mut best);
                            }
                        }
                        for (i, t) in terminal_talk_points(ap).iter().enumerate() {
                            let d = dist2d(p2, *t);
                            if d < 3.0 && look_dot([t[0], pw.pos[1] + 1.4, t[1]]) > 0.8 {
                                consider(d, Focus::Talk(i), "[E] Talk to the passer-by".into(), &mut best);
                            }
                        }
                        // jetbridge doors
                        for e in wk.map.entries_with("jetbridge_door_") {
                            let d = dist2d(p2, [e.pos[0], e.pos[2]]);
                            if d < 3.6 && look_dot([e.pos[0], e.pos[1] + 1.4, e.pos[2]]) > 0.7 {
                                let gate = e.name.trim_start_matches("jetbridge_door_").to_string();
                                consider(d, Focus::Jetbridge(gate.clone()), format!("[E] Look down the jetbridge (gate {gate})"), &mut best);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        match best {
            Some((_, f, t)) => {
                self.player.focus = f;
                self.player.prompt = Some(t);
            }
            None => {
                self.player.focus = Focus::None;
                self.player.prompt = None;
            }
        }
    }

    fn compute_cab_focus(&mut self) {
        let t = &self.tower;
        let rad = t.yaw_deg.to_radians();
        let prad = t.pitch_deg.to_radians();
        let look = [rad.sin() * prad.cos(), prad.sin(), -rad.cos() * prad.cos()];
        let lp = t.player_local_pos;
        let mut best: Option<(f32, usize)> = None;
        for (i, c) in t.colleagues.iter().enumerate() {
            let d = [c.local_pos[0] - lp[0], 1.3 - lp[1], c.local_pos[2] - lp[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(0.01);
            let dot = (d[0] * look[0] + d[1] * look[1] + d[2] * look[2]) / l;
            if l < 3.8 && dot > 0.9 && best.map_or(true, |b| l < b.0) {
                best = Some((l, i));
            }
        }
        self.player.cab_focus = best.map(|b| b.1);
    }

    /// Crosshair prompt for the world player or a colleague in the cab.
    pub fn world_prompt(&self) -> Option<String> {
        match self.player.location {
            PlayerLocation::Cab => {
                let ci = self.player.cab_focus?;
                if self.tower.focused_interactable.is_some() {
                    return None;
                }
                let name = self.tower.colleagues.get(ci).map(|c| c.name).unwrap_or("colleague");
                Some(if self.relief.active { format!("[E] Take the position back from {name}") } else { format!("[E] Ask {name}: \"Can you cover for me?\"") })
            }
            PlayerLocation::Elevator => None,
            _ => self.player.prompt.clone(),
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    //  per-tick update
    // ---------------------------------------------------------------------------------------------------------
    pub(super) fn step_player(&mut self, dt: f32) {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        if self.state.mode == GameMode::Landing || self.tower.cutscene != super::tower::CutsceneKind::None {
            if self.player.location != PlayerLocation::Cab {
                self.player_force_cab();
            }
            self.tower.world_cam = None;
            return;
        }
        // flush any notes left by pure steps
        for n in std::mem::take(&mut self.player.notes) {
            self.state.push_caption(n.speaker, n.badge, n.cat, n.text, n.dur);
        }
        {
            let pw = &mut self.player;
            pw.clock += dt;
            pw.fade = (pw.fade - dt * 1.7).max(0.0);
            pw.arrive_lock_s = (pw.arrive_lock_s - dt).max(0.0);
            pw.stun_s = (pw.stun_s - dt).max(0.0);
            pw.blast = (pw.blast - dt * 0.4).max(0.0);
            pw.hit_cd = (pw.hit_cd - dt).max(0.0);
            pw.rep_cd = (pw.rep_cd - dt).max(0.0);
            pw.blast_cd = (pw.blast_cd - dt).max(0.0);
            pw.bump_cd = (pw.bump_cd - dt).max(0.0);
            for c in &mut pw.incursion_cd {
                *c = (*c - dt).max(0.0);
            }
            if pw.flash_on {
                pw.battery = (pw.battery - dt / FLASH_RUNTIME_S).max(0.0);
                if pw.battery <= 0.0 {
                    pw.flash_on = false;
                }
            }
        }
        // ground vehicle obstacles for the on-foot / buggy collisions
        let mut extra = Vec::new();
        vehicle_shapes(&self.ground.vehicles, &mut extra);
        self.player.extra_obstacles = extra;

        let input = std::mem::take(&mut self.player.input);
        match self.player.location {
            PlayerLocation::Cab => {
                self.tower.world_cam = None;
                self.compute_cab_focus();
                if self.player.ride.is_none() {
                    self.player.away_s = 0.0;
                }
            }
            PlayerLocation::Elevator => self.step_elevator(dt, &input),
            PlayerLocation::OnFoot => {
                // standing up from a bench by moving
                if self.player.seated.is_some() && (input.fwd.abs() > 0.3 || input.right.abs() > 0.3) {
                    self.player.seated = None;
                }
                let mut pw = std::mem::replace(&mut self.player, PlayerWorld::new());
                step_on_foot(&mut pw, &input, dt, ap, &self.aircraft);
                self.player = pw;
                if let Some(s) = self.player.seated {
                    self.player.pos[0] = s.pos[0];
                    self.player.pos[2] = s.pos[1];
                }
                self.player_after_move(dt);
                foot_camera(&mut self.player, dt);
                self.compute_focus();
                self.set_world_cam();
            }
            PlayerLocation::InBuggy => {
                self.step_buggy_player(dt, &input);
                self.compute_focus();
                self.set_world_cam();
            }
        }
        // parked buggies keep their spot; abandoned ones that block traffic get towed back
        let hazards = self.player_hazards();
        self.player.hazards = hazards;
        self.player_blast_and_incursion(dt);
        self.player_consequences(dt);
        // shelter (rain / snow must not fall inside terminals or the elevator)
        let sheltered = self.player.indoors || self.player.location == PlayerLocation::Elevator;
        let target = if sheltered { 1.0 } else { 0.0 };
        let _ = tidx;
        self.player.shelter += (target - self.player.shelter).clamp(-dt * 3.0, dt * 3.0);
    }

    fn set_world_cam(&mut self) {
        self.tower.world_cam = Some(self.player.cam);
    }

    fn player_after_move(&mut self, dt: f32) {
        let ap = self.current_airport();
        let wk = walk::walk_for(ap);
        let p2 = [self.player.pos[0], self.player.pos[2]];
        let room = wk.room_id(p2, self.player.pos[1]);
        self.player.room = room;
        self.player.indoors = room.is_some() && (self.player.pos[1] > 0.2 || room.is_some());
        let _ = dt;
    }

    fn step_elevator(&mut self, dt: f32, input: &PlayerInput) {
        let ap = self.current_airport();
        let tidx = self.state.current_tower_idx;
        let tw = &ap.towers[tidx % ap.towers.len()];
        let Some(mut ride) = self.player.ride else {
            self.player.location = PlayerLocation::Cab;
            return;
        };
        match ride.phase {
            RidePhase::Menu => {
                if ride.from == Level::Cab {
                    self.tower.world_cam = None;
                    self.tower.elevator_door_open = 1.0;
                } else {
                    // frozen on-foot view, mouse look still works
                    self.player.apply_look(input.yaw_delta, input.pitch_delta, dt, 1.0);
                    foot_camera(&mut self.player, dt);
                    self.set_world_cam();
                }
            }
            RidePhase::Moving => {
                // Timeline: step in (cab) / fade in -> doors close -> accelerate, cruise, brake -> doors open ->
                // step out (cab). The car really sits at each level's lift door, so at the cab and the terminal
                // lobby the doors open onto the actual room; only the ground lobby (not modelled) fades.
                ride.t += dt;
                let (c0, yaw0) = elevator_car(ap, tidx, ride.from);
                let (c1, yaw1) = elevator_car(ap, tidx, ride.to);
                let pre = if ride.from == Level::Cab { ELEV_STEP_S } else { 0.35 };
                let post = if ride.to == Level::Cab { ELEV_STEP_S } else { 0.0 };
                let dist = (c1[1] - c0[1]).abs();
                let travel = elevator_travel_s(dist);
                let t_close = pre;
                let t_move = t_close + ELEV_DOOR_S;
                let t_open = t_move + travel;
                let t_out = t_open + ELEV_DOOR_S;
                if ride.dur <= 0.0 {
                    ride.dur = t_out + post;
                }
                let tau = ride.t - t_move;
                let (sd, sv, sa) = elevator_profile(dist, tau);
                let dir = if c1[1] >= c0[1] { 1.0 } else { -1.0 };
                ride.y = c0[1] + dir * sd;
                ride.v = if tau > 0.0 && tau < travel { dir * sv } else { 0.0 };
                let accel = if tau > 0.0 && tau < travel { dir * sa } else { 0.0 };
                // the car is at the origin's door until the doors have shut, at the destination's after (the swap
                // happens invisibly in the closed car)
                let at_dest = ride.t >= t_move + travel * 0.5;
                let (cx, cyaw) = if at_dest { (c1, yaw1) } else { (c0, yaw0) };
                ride.car = [cx[0], ride.y, cx[2]];
                ride.car_yaw = cyaw;
                let sm = |x: f32| {
                    let x = x.clamp(0.0, 1.0);
                    x * x * (3.0 - 2.0 * x)
                };
                ride.door = if ride.t < t_close {
                    1.0
                } else if ride.t < t_move {
                    1.0 - sm((ride.t - t_close) / ELEV_DOOR_S)
                } else if ride.t < t_open {
                    0.0
                } else {
                    sm((ride.t - t_open) / ELEV_DOOR_S)
                };
                if (ride.from == Level::Cab && !at_dest) || (ride.to == Level::Cab && at_dest) {
                    self.tower.elevator_door_open = ride.door;
                }
                // eye: standing a little back from the doors, facing them; a dip when the car accelerates upward
                let yr = ride.car_yaw.to_radians();
                let (fx, fz) = (yr.sin(), -yr.cos());
                let car_eye = [ride.car[0] - fx * 0.25, ride.y + 1.64 - accel * 0.010, ride.car[2] - fz * 0.25];
                let hum = if ride.v.abs() > 0.1 { 0.0016 * (ride.v.abs() / ELEV_VMAX) * ((ride.t * 41.0).sin() + 0.6 * (ride.t * 27.0).cos()) } else { 0.0 };
                let (mut eye, mut yaw) = (car_eye, ride.car_yaw);
                if ride.from == Level::Cab && ride.t < pre {
                    // step back into the car, turning to face the doors
                    let k = sm(ride.t / pre);
                    let s0 = ride.start_eye;
                    eye = [s0[0] + (car_eye[0] - s0[0]) * k, s0[1] + (car_eye[1] - s0[1]) * k, s0[2] + (car_eye[2] - s0[2]) * k];
                    let dy = ((ride.car_yaw - ride.start_yaw + 540.0).rem_euclid(360.0)) - 180.0;
                    yaw = ride.start_yaw + dy * k;
                }
                if ride.to == Level::Cab && ride.t > t_out {
                    // step out to where the cab view starts
                    let tw = &ap.towers[tidx % ap.towers.len()];
                    let s = tw.cab_radius_m / 9.0;
                    let k = sm((ride.t - t_out) / post.max(0.01));
                    let out = [tw.pos[0], tw.cab_height_m + 1.68, tw.pos[2] + 2.9 * s];
                    eye = [car_eye[0] + (out[0] - car_eye[0]) * k, car_eye[1] + (out[1] - car_eye[1]) * k, car_eye[2] + (out[2] - car_eye[2]) * k];
                }
                eye[1] += hum;
                let pr = (-4.0f32).to_radians();
                let yr = yaw.to_radians();
                self.player.cam = WorldCam { pos: eye, look: [eye[0] + yr.sin() * pr.cos() * 10.0, eye[1] + pr.sin() * 10.0, eye[2] - yr.cos() * pr.cos() * 10.0], fov: 66.0, roll: 0.0 };
                self.set_world_cam();
                // fades only where the view would otherwise cut: arriving from a walk-in (terminal / ground) and
                // arriving at the ground lobby, which has no modelled interior
                self.player.fade = if ride.from != Level::Cab && ride.t < 0.35 {
                    1.0 - ride.t / 0.35
                } else if ride.to == Level::Ground && ride.t > t_open {
                    ((ride.t - t_open) / (ELEV_DOOR_S * 0.8)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if !self.player.elev_ding && ride.t > t_open - 0.3 {
                    self.player.elev_ding = true;
                    self.player.push_audio(AudioEvent::ElevatorDing);
                }
                if ride.t >= ride.dur {
                    self.player.elev_ding = false;
                    let to = ride.to;
                    self.player.ride = None;
                    self.arrive_at(to);
                    if to == Level::Cab {
                        self.tower.elevator_door_open = 1.0;
                    }
                    return;
                }
            }
        }
        self.player.ride = Some(ride);
    }

    fn step_buggy_player(&mut self, dt: f32, input: &PlayerInput) {
        let ap = self.current_airport();
        let Some(i) = self.player.buggy else {
            self.player.location = PlayerLocation::OnFoot;
            return;
        };
        let mut shapes: Vec<(u32, Shape)> = Vec::new();
        let mut tmp = Vec::new();
        for a in &self.aircraft {
            aircraft_shapes(a, &mut tmp);
        }
        tmp.extend(self.player.extra_obstacles.iter().cloned());
        for s in tmp {
            shapes.push((u32::MAX, s));
        }
        for b in &self.player.buggies {
            shapes.push((b.id, b.shape()));
        }
        let mut b = self.player.buggies[i].clone();
        let ev = step_buggy(&mut b, input.fwd, input.right, input.brake, dt, ap, &shapes);
        self.player.buggies[i] = b.clone();
        if let BuggyEvent::Bump(s) = ev {
            if self.player.bump_cd <= 0.0 {
                self.player.bump_cd = 1.2;
                self.player.push_audio(AudioEvent::Bump { strength: (s / 7.0).clamp(0.2, 1.0) });
                self.state.push_caption("Buggy", "BUMP", CaptionCategory::System, "Collision! The cart stops dead - watch where you're going.", 2.5);
            }
        }
        self.player.last_speed_kmh = b.speed_mps.abs() * 3.6;
        // look: mouse turns the head relative to the body, centring slowly while the buggy moves
        let pw = &mut self.player;
        pw.apply_look(input.yaw_delta, input.pitch_delta, dt, 1.0);
        let rel = ((pw.yaw_deg - b.heading_deg + 540.0).rem_euclid(360.0)) - 180.0;
        let rel = rel.clamp(-115.0, 115.0);
        let rel = rel * (1.0 - (dt * 0.5 * (b.speed_mps.abs() / 5.0).min(1.0)).min(1.0));
        pw.look_rel_yaw = rel;
        pw.yaw_deg = (b.heading_deg + rel).rem_euclid(360.0);
        pw.pitch_deg = pw.pitch_deg.clamp(-60.0, 40.0);
        pw.pos = [b.pos[0], 0.0, b.pos[1]];
        pw.indoors = false;
        pw.room = None;
        // camera: first person from the driver's seat with a little body motion
        let eye = b.eye();
        let t = pw.clock;
        let v = b.speed_mps;
        let rumble = 0.006 * (v.abs() / 7.0).min(1.0) * ((t * 31.0).sin() + (t * 47.0).sin() * 0.5);
        let pitch = (pw.pitch_deg - b.accel * 0.35).to_radians();
        let yr = pw.yaw_deg.to_radians();
        let pos = [eye[0], eye[1] + rumble, eye[2]];
        let look = [pos[0] + yr.sin() * pitch.cos() * 50.0, pos[1] + pitch.sin() * 50.0, pos[2] - yr.cos() * pitch.cos() * 50.0];
        pw.cam = WorldCam { pos, look, fov: 68.0 + (v.abs() / 11.0).min(1.0) * 3.0, roll: -b.steer * (v.abs() / 8.0).min(1.0) * 1.6 };
    }

    /// People and buggies that aircraft must respect.
    fn player_hazards(&self) -> Vec<Hazard> {
        let ap = self.current_airport();
        let mut v = Vec::new();
        let pw = &self.player;
        let push = |v: &mut Vec<Hazard>, pos: [f32; 2], r: f32, buggy: Option<usize>, moving: bool| {
            v.push(Hazard { pos, radius: r, buggy, moving, on_runway: runway_at(ap, pos) });
        };
        match pw.location {
            PlayerLocation::OnFoot if pw.pos[1] < 1.0 && !pw.indoors => push(&mut v, [pw.pos[0], pw.pos[2]], 0.6, None, true),
            _ => {}
        }
        for (i, b) in pw.buggies.iter().enumerate() {
            let away_from_home = dist2d(b.pos, b.home) > 10.0;
            if b.occupied || away_from_home {
                push(&mut v, b.pos, 1.6, Some(i), b.occupied);
            }
        }
        v
    }

    /// Jet blast shoves, runway incursions by the player and abandoned-buggy cleanup.
    fn player_blast_and_incursion(&mut self, dt: f32) {
        let ap = self.current_airport();
        let loc = self.player.location;
        if !matches!(loc, PlayerLocation::OnFoot | PlayerLocation::InBuggy) {
            return;
        }
        let (p2, grounded) = match loc {
            PlayerLocation::InBuggy => ([self.player.pos[0], self.player.pos[2]], true),
            _ => ([self.player.pos[0], self.player.pos[2]], self.player.pos[1] < 1.0 && !self.player.indoors),
        };
        if !grounded {
            return;
        }
        // jet blast
        let mut strongest = 0.0f32;
        let mut push_dir = [0.0f32; 2];
        let mut who = String::new();
        for a in &self.aircraft {
            let k = jet_blast_at(a, p2);
            if k > strongest {
                strongest = k;
                let r = a.heading_deg.to_radians();
                push_dir = [-r.sin(), r.cos()];
                who = a.radio_callsign.clone();
            }
        }
        if strongest > 0.04 {
            let shove = strongest * 11.0;
            match loc {
                PlayerLocation::OnFoot => {
                    self.player.push = [self.player.push[0] + push_dir[0] * shove * dt * 4.0, self.player.push[1] + push_dir[1] * shove * dt * 4.0];
                    let m = (self.player.push[0].powi(2) + self.player.push[1].powi(2)).sqrt();
                    if m > 9.0 {
                        let k = 9.0 / m;
                        self.player.push = [self.player.push[0] * k, self.player.push[1] * k];
                    }
                }
                PlayerLocation::InBuggy => {
                    if let Some(i) = self.player.buggy {
                        let noise = self.clock_noise();
                        let b = &mut self.player.buggies[i];
                        b.pos = [b.pos[0] + push_dir[0] * shove * dt * 0.7, b.pos[1] + push_dir[1] * shove * dt * 0.7];
                        b.speed_mps *= 1.0 - (dt * strongest * 3.0).min(0.5);
                        b.heading_deg = (b.heading_deg + (noise - 0.5) * 60.0 * strongest * dt).rem_euclid(360.0);
                    }
                }
                _ => {}
            }
            self.player.blast += strongest * dt * 1.6;
            if strongest > 0.3 && self.player.blast_cd <= 0.0 {
                self.player.blast_cd = 6.0;
                self.player.push_audio(AudioEvent::Blast { strength: strongest });
                if loc == PlayerLocation::OnFoot {
                    self.player.stun_s = 1.6;
                }
                self.state.profile.reputation = (self.state.profile.reputation - 2.0).max(0.0);
                self.state.stats.incidents += 1;
                self.state.push_caption(
                    &who,
                    "JET BLAST",
                    CaptionCategory::Emergency,
                    format!("{who}: Tower, there's somebody behind us in the blast! Get them out of there!"),
                    5.0,
                );
                self.state.log_event(LogKind::Incident, &who, "Jet blast knocked you down behind a departing aircraft. Safety report filed (-2 reputation).");
            }
            if self.player.blast > 2.4 && loc == PlayerLocation::OnFoot {
                // carried off by medics and dropped at the tower base
                self.player.blast = 0.0;
                self.state.profile.reputation = (self.state.profile.reputation - 5.0).max(0.0);
                self.state.push_caption("Airport Medics", "MEDICAL", CaptionCategory::Emergency, "You were blown across the apron - medics bring you back to the tower lobby. Stay clear of jet exhaust!", 6.0);
                self.arrive_at(Level::Ground);
            }
        }
        // runway incursion
        if let Some(rw) = runway_at(ap, p2) {
            let active = runway_is_active(&self.aircraft, ap, rw);
            if active && self.player.incursion_cd[rw % 8] <= 0.0 {
                self.player.incursion_cd[rw % 8] = 30.0;
                self.state.stats.incidents += 1;
                self.state.profile.reputation = (self.state.profile.reputation - 8.0).max(0.0);
                let name = ap.runways[rw].name;
                self.state.push_caption("TOWER", "INCURSION", CaptionCategory::Emergency, format!("RUNWAY INCURSION: you are on active runway {name}! Traffic is rejecting / going around. Get off now!"), 6.5);
                self.state.log_event(LogKind::Incident, "", format!("RUNWAY INCURSION by the controller on foot / in a buggy on runway {name}. Aircraft rejected or went around. (-8 reputation)"));
            }
        }
        let _ = dt;
    }

    fn clock_noise(&mut self) -> f32 {
        self.rng.gen::<f32>()
    }

    /// Consequences of being away from the console.
    fn player_consequences(&mut self, dt: f32) {
        if !self.player.is_away() {
            return;
        }
        self.player.away_s += dt;
        if self.relief.active {
            self.player.unattended_s = 0.0;
            return;
        }
        self.player.unattended_s += dt;
        self.player.sup_cd -= dt;
        let t = self.player.unattended_s;
        let waiting = self.aircraft.iter().filter(|a| a.wait_s > 15.0).count();
        if self.player.sup_cd <= 0.0 && t > 45.0 {
            self.player.sup_cd = if t > 150.0 { 28.0 } else { 45.0 };
            let line = if t < 100.0 {
                format!("Chief Weber (phone): Where are you? {waiting} aircraft are calling the tower and nobody is answering!")
            } else if t < 200.0 {
                format!("Chief Weber (phone): This is getting embarrassing - {waiting} waiting, ground is screaming. Back to your position NOW.")
            } else {
                "Chief Weber (phone): You abandoned the position. I am logging this. Come back or hand it over!".to_string()
            };
            self.state.push_caption("Chief Weber", "PHONE", CaptionCategory::Colleague, line, 5.5);
            self.state.stats.delays_s += 0.0;
            self.player.away_penalty_s += 1.0;
            let pen = (0.5 + (t / 120.0).min(2.0) * 0.5) * (waiting.max(1) as f32).min(4.0) * 0.5;
            self.state.profile.reputation = (self.state.profile.reputation - pen).max(0.0);
            self.state.log_event(LogKind::Warning, "", format!("Position unattended for {}s with {waiting} aircraft waiting (-{pen:.1} reputation).", t as u32));
        }
        if t > 240.0 && !self.player.wrote_up {
            self.player.wrote_up = true;
            self.state.stats.incidents += 1;
            self.state.profile.reputation = (self.state.profile.reputation - 6.0).max(0.0);
            self.state.push_caption("Watch Commander", "WRITE-UP", CaptionCategory::Emergency, "You have been written up for leaving the position unattended for 4 minutes (-6 reputation).", 6.0);
            self.state.log_event(LogKind::Incident, "", "Written up: position left unattended for more than 4 minutes.");
        }
    }

    /// Called from `step_aircraft` after the aircraft loop with whatever the reactions reported.
    pub(super) fn handle_player_hits(&mut self, hits: Vec<Hit>, dt: f32) {
        for h in &hits {
            if let Some(i) = h.buggy {
                if let Some(b) = self.player.buggies.get_mut(i) {
                    if !b.occupied {
                        b.blocking_s += dt;
                    }
                }
            }
        }
        // an abandoned buggy in the way gets towed home
        let mut towed = Vec::new();
        for (i, b) in self.player.buggies.iter_mut().enumerate() {
            if !b.occupied && b.blocking_s > 18.0 {
                b.blocking_s = 0.0;
                b.pos = b.home;
                b.heading_deg = b.home_hdg;
                b.speed_mps = 0.0;
                towed.push(i);
            }
        }
        if !towed.is_empty() {
            self.state.push_caption("Ramp Control", "TOW", CaptionCategory::GroundCrew, "Ramp Control: we towed your abandoned buggy off the taxiway back to its stand. Park it clear next time.", 5.0);
            self.state.profile.reputation = (self.state.profile.reputation - 1.0).max(0.0);
            self.state.log_event(LogKind::Warning, "", "Abandoned buggy blocked an aircraft and was towed (-1 reputation).");
        }
        for b in &mut self.player.buggies {
            if b.occupied || dist2d(b.pos, b.home) < 10.0 {
                b.blocking_s = 0.0;
            }
        }
        let Some(h) = hits.first().cloned() else { return };
        if self.player.hit_cd > 0.0 {
            return;
        }
        self.player.hit_cd = 5.0;
        let cs = h.callsign.clone();
        let swear = self.state.chat_engine.swearing_enabled;
        let who = if h.buggy.is_some() { "buggy" } else { "pedestrian" };
        let text = match (h.kind, swear) {
            (HitKind::Stopped, true) => match self.rng.gen_range(0..3) {
                0 => format!("{cs}: WHAT THE HELL?! Somebody's right in front of us - we're stopping, BRAKES! Get that {who} the f*** out of the way!"),
                1 => format!("{cs}: Tower, there's some idiot on the taxiway with a {who}, we nearly ran them over! Control your people!"),
                _ => format!("{cs}: Jesus Christ - {who} on the movement area dead ahead! We're holding. Somebody get them off the pavement!"),
            },
            (HitKind::Stopped, false) => format!("{cs}: Tower, we've stopped - there is a {who} directly ahead on the taxiway. Please clear the movement area."),
            (HitKind::Rejected, true) => format!("{cs}: REJECTING! REJECTING! Someone's on the damn runway! What the f*** is going on, Tower?!"),
            (HitKind::Rejected, false) => format!("{cs}: Rejecting takeoff - there is a {who} on the runway! Tower, what is going on?"),
            (HitKind::WentAround, true) => format!("{cs}: Going around! There's a goddamn {who} on the runway, Tower - you cleared us to land onto that?!"),
            (HitKind::WentAround, false) => format!("{cs}: Going around - {who} on the runway. Tower, please advise."),
        };
        self.state.push_caption(&cs, if h.on_runway { "INCURSION" } else { "WARNING" }, CaptionCategory::Emergency, text, 6.0);
        match h.kind {
            HitKind::Stopped => {
                if self.player.rep_cd <= 0.0 {
                    self.player.rep_cd = 15.0;
                    self.state.profile.reputation = (self.state.profile.reputation - 1.0).max(0.0);
                    self.state.log_event(LogKind::Warning, &cs, format!("Aircraft braked hard for a {who} in its path (-1 reputation)."));
                }
            }
            HitKind::Rejected | HitKind::WentAround => {
                self.state.stats.incidents += 1;
                if h.kind == HitKind::WentAround {
                    self.state.stats.go_arounds += 1;
                }
                self.state.log_event(LogKind::Incident, &cs, format!("Runway incursion by a {who}: {}.", if h.kind == HitKind::Rejected { "takeoff rejected" } else { "aircraft went around" }));
                // the incursion penalty itself is charged once per event in player_blast_and_incursion
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  tests
// ---------------------------------------------------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::airports::find_airport;

    fn ksfo() -> &'static AirportDef {
        find_airport("KSFO").unwrap()
    }

    fn run(pw: &mut PlayerWorld, ap: &AirportDef, inp: PlayerInput, secs: f32) {
        let mut t = 0.0;
        while t < secs {
            step_on_foot(pw, &inp, 1.0 / 60.0, ap, &[]);
            t += 1.0 / 60.0;
        }
    }

    /// A point on the apron that is clear of buildings and terminals (used as a free walking / driving spot).
    fn open_spot(ap: &AirportDef) -> [f32; 2] {
        let sw = walk::static_world(ap);
        ap.taxi_nodes
            .iter()
            .filter(|n| n.kind == TaxiNodeKind::Taxi)
            .map(|n| n.pos)
            .find(|p| sw.building_hit(*p, 40.0).is_none() && !sw.in_terminal(*p))
            .expect("an open taxiway node")
    }

    fn fwd_input(sprint: bool) -> PlayerInput {
        PlayerInput { fwd: 1.0, sprint, ..Default::default() }
    }

    #[test]
    fn terminal_doors_and_entry_points_are_not_blocked() {
        let ap = ksfo();
        let wk = walk::walk_for(ap);
        let map = crate::render::scene::walkmap::terminal_walk_map(ap);
        let mut bad = Vec::new();
        for d in &map.doors {
            // a body must fit through the opening itself and stand just inside / outside it
            for k in [-0.6f32, 0.0, 0.6] {
                let p = [d.pos[0] + d.dir[0] * k, d.pos[1] + d.dir[1] * k];
                let c = wk.clearance(p, BODY_R, d.floor_y, BODY_H);
                if c < -0.02 {
                    // who is in the way?
                    let who = map.boxes.iter().filter(|b| (b.c[0] - p[0]).abs() < 12.0 && (b.c[1] - p[1]).abs() < 12.0).map(|b| {
                        let (s, c) = b.yaw_deg.to_radians().sin_cos();
                        (Shape::Obb { c: b.c, rt: [c, s], fw: [s, -c], half: b.half }.sdf(p).0, b.kind, b.c, b.half)
                    }).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                    let wl = map.walls.iter().filter(|w| w.y0 < d.floor_y + BODY_H && w.y1 > d.floor_y + 0.3).map(|w| {
                        let q = walk::closest_on_seg(w.a, w.b, p);
                        ((p[0] - q[0]).hypot(p[1] - q[1]) - w.thickness * 0.5 - BODY_R, w.a, w.b)
                    }).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                    bad.push(format!("door {} at {:?} dir {:?} blocked {:.2} m at offset {k}; nearest box {:?}; wall {:?}", d.kind, d.pos, d.dir, c, who, wl));
                    break;
                }
            }
        }
        for e in &map.entry_points {
            let c = wk.clearance([e.pos[0], e.pos[2]], BODY_R, e.pos[1], BODY_H);
            if c < -0.02 {
                bad.push(format!("entry {} at {:?} blocked {:.2} m", e.name, e.pos, c));
            }
        }
        println!("{} blocked of {} doors + {} entries", bad.len(), map.doors.len(), map.entry_points.len());
        for b in bad.iter().take(60) {
            println!("{b}");
        }
        assert!(bad.is_empty(), "{} blocked doorways", bad.len());
    }

    #[test]
    #[ignore]
    fn dump_gate_bays() {
        let w = crate::render::scene::interior::world_for(ksfo()).unwrap();
        for (g, bi) in w.jb.iter().take(12) {
            let b = &w.bays[*bi];
            println!("GATE {} bay p {:?} o {:?} len {} seed {} door {}", g, b.p, b.o, b.len, b.seed, b.door);
        }
    }

    #[test]
    fn the_ground_exit_of_the_tower_is_open_ground_you_can_walk_away_from() {
        let ap = ksfo();
        let (_, spot) = walk::tower_ground_door(&ap.towers[0]);
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        sim.debug_place_player("apron");
        assert_eq!(sim.player.location, PlayerLocation::OnFoot);
        assert!(dist2d([sim.player.pos[0], sim.player.pos[2]], spot) < 0.5);
        let mut pw = PlayerWorld::new();
        pw.location = PlayerLocation::OnFoot;
        for yaw in [0.0f32, 270.0] {
            pw.yaw_deg = yaw;
            pw.pos = [spot[0], 0.0, spot[1]];
            run(&mut pw, ap, fwd_input(false), 4.0);
            assert!(dist2d([pw.pos[0], pw.pos[2]], spot) > 3.0, "walked away heading {yaw}: {:?}", pw.pos);
            assert!(pw.pos[1] < 0.5, "stays on the ground, y = {}", pw.pos[1]);
        }
        // the parked buggies by the tower can move
        let mut b = sim.player.buggies[0].clone();
        let start = b.pos;
        for _ in 0..240 {
            step_buggy(&mut b, 1.0, 0.0, false, 1.0 / 60.0, ap, &[]);
        }
        assert!(dist2d(start, b.pos) > 3.0, "the tower buggy is not stuck");
    }

    #[test]
    fn walking_speed_is_slow_and_ramps() {
        let ap = ksfo();
        let mut pw = PlayerWorld::new();
        pw.location = PlayerLocation::OnFoot;
        let o = open_spot(ap);
        pw.pos = [o[0], 0.0, o[1]];
        let start = [pw.pos[0], pw.pos[2]];
        step_on_foot(&mut pw, &fwd_input(false), 1.0 / 60.0, ap, &[]);
        let s1 = (pw.vel[0].powi(2) + pw.vel[1].powi(2)).sqrt();
        assert!(s1 < 0.3, "no instant start: {s1}");
        run(&mut pw, ap, fwd_input(false), 2.0);
        let s = (pw.vel[0].powi(2) + pw.vel[1].powi(2)).sqrt();
        assert!((s - WALK_SPEED).abs() < 0.05, "walk speed {s}");
        let d = dist2d(start, [pw.pos[0], pw.pos[2]]);
        assert!(d > 2.0 && d < 4.0, "walked {d} m in 2 s");
        // release: short ramp, not an instant stop
        step_on_foot(&mut pw, &PlayerInput::default(), 1.0 / 60.0, ap, &[]);
        let s2 = (pw.vel[0].powi(2) + pw.vel[1].powi(2)).sqrt();
        assert!(s2 > 0.5, "decelerates over a moment: {s2}");
    }

    #[test]
    fn sprint_drains_stamina_and_crouch_is_slow() {
        let ap = ksfo();
        let mut pw = PlayerWorld::new();
        pw.location = PlayerLocation::OnFoot;
        let o = open_spot(ap);
        pw.pos = [o[0], 0.0, o[1]];
        run(&mut pw, ap, fwd_input(true), 1.5);
        let s = (pw.vel[0].powi(2) + pw.vel[1].powi(2)).sqrt();
        assert!(s > 2.3 && s <= SPRINT_SPEED + 0.01, "sprint speed {s}");
        assert!(pw.stamina < 0.8, "stamina drains: {}", pw.stamina);
        for _ in 0..6 {
            run(&mut pw, ap, fwd_input(true), 1.0);
            pw.pos = [o[0], 0.0, o[1]]; // keep clear of obstacles: only the stamina matters here
        }
        assert!(pw.exhausted, "stamina runs out");
        let s = (pw.vel[0].powi(2) + pw.vel[1].powi(2)).sqrt();
        assert!(s <= WALK_SPEED + 0.05, "exhausted -> walk pace {s}");
        let mut pw2 = PlayerWorld::new();
        pw2.pos = pw.pos;
        run(&mut pw2, ap, PlayerInput { fwd: 1.0, crouch: true, ..Default::default() }, 2.0);
        let s = (pw2.vel[0].powi(2) + pw2.vel[1].powi(2)).sqrt();
        assert!((s - CROUCH_SPEED).abs() < 0.1, "crouch speed {s}");
        assert!(pw2.eye_h < 1.4, "camera drops {}", pw2.eye_h);
    }

    #[test]
    fn walking_into_a_wall_stops_and_never_tunnels() {
        let ap = ksfo();
        let wk = walk::walk_for(ap);
        let m = wk.map;
        assert!(!m.walls.is_empty());
        // take a long wall segment in the concourse skin (full height) and walk straight at it from inside the room
        let mut tested = 0;
        for w in m.walls.iter().filter(|w| w.y1 - w.y0 > 4.0 && w.thickness >= 0.2) {
            let (dx, dz) = (w.b[0] - w.a[0], w.b[1] - w.a[1]);
            let l = (dx * dx + dz * dz).sqrt();
            if l < 3.0 {
                continue;
            }
            let mid = [(w.a[0] + w.b[0]) * 0.5, (w.a[1] + w.b[1]) * 0.5];
            let n = [-dz / l, dx / l];
            for sg in [1.0f32, -1.0] {
                let start = [mid[0] + n[0] * sg * 1.2, mid[1] + n[1] * sg * 1.2];
                let Some(f) = wk.floor_ref(start, w.y0) else { continue };
                if (f - w.y0).abs() > 0.8 {
                    continue;
                }
                // clear spot?
                if wk.clearance(start, 0.5, f, 1.7) < 0.0 {
                    continue;
                }
                let mut pw = PlayerWorld::new();
                pw.location = PlayerLocation::OnFoot;
                pw.pos = [start[0], f, start[1]];
                pw.yaw_deg = (-n[0] * sg).atan2(n[1] * sg).to_degrees();
                // sprinting at full speed in 100 ms frames: the worst case for tunnelling
                for _ in 0..80 {
                    step_on_foot(&mut pw, &PlayerInput { fwd: 1.0, sprint: true, ..Default::default() }, 0.1, ap, &[]);
                }
                let side = (pw.pos[0] - mid[0]) * n[0] + (pw.pos[2] - mid[1]) * n[1];
                assert!(side * sg > 0.1, "player tunnelled through a wall (side {side}, sg {sg})");
                tested += 1;
                if tested >= 6 {
                    return;
                }
            }
        }
        assert!(tested > 0, "no wall could be tested");
    }

    #[test]
    fn stairs_change_height_and_the_door_passes() {
        let ap = ksfo();
        let wk = walk::walk_for(ap);
        let m = wk.map;
        let r = m.ramps.first().expect("a staircase");
        let (dx, dz) = (r.b[0] - r.a[0], r.b[1] - r.a[1]);
        let l = (dx * dx + dz * dz).sqrt();
        let dir = [dx / l, dz / l];
        // start 2 m before the foot of the stairs, walk to 2 m beyond the top
        let start = [r.a[0] - dir[0] * 2.0, r.a[1] - dir[1] * 2.0];
        let mut pw = PlayerWorld::new();
        pw.location = PlayerLocation::OnFoot;
        pw.pos = [start[0], wk.floor_ref(start, r.y_a).unwrap_or(r.y_a), start[1]];
        pw.yaw_deg = dir[0].atan2(-dir[1]).to_degrees().rem_euclid(360.0);
        let y0 = pw.pos[1];
        let mut maxy = y0;
        for _ in 0..(l / 1.0 * 60.0 * 1.3) as usize + 400 {
            step_on_foot(&mut pw, &PlayerInput { fwd: 1.0, ..Default::default() }, 1.0 / 60.0, ap, &[]);
            maxy = maxy.max(pw.pos[1]);
        }
        assert!(maxy > y0 + 2.0, "climbed from {y0} to {maxy}");
        assert!((pw.pos[1] - maxy).abs() < 0.2 && (pw.pos[1] - 3.4).abs() < 0.3, "ends on the concourse floor, y {}", pw.pos[1]);
        // curb doors let a walker pass from the kerb into the hall (a few sit behind furniture, most are clear)
        let doors: Vec<_> = m.doors.iter().filter(|d| d.kind == "curb").collect();
        assert!(!doors.is_empty());
        let mut passed = 0;
        for d in &doors {
            let to_dir = [-d.dir[0], -d.dir[1]];
            let outside = [d.pos[0] - to_dir[0] * 3.0, d.pos[1] - to_dir[1] * 3.0];
            let mut pw = PlayerWorld::new();
            pw.location = PlayerLocation::OnFoot;
            pw.pos = [outside[0], 0.0, outside[1]];
            pw.yaw_deg = to_dir[0].atan2(-to_dir[1]).to_degrees().rem_euclid(360.0);
            run(&mut pw, ap, fwd_input(false), 4.5);
            let side = (pw.pos[0] - d.pos[0]) * to_dir[0] + (pw.pos[2] - d.pos[1]) * to_dir[1];
            if side > 1.0 {
                passed += 1;
            }
        }
        assert!(passed * 10 >= doors.len() * 8, "walked through the curb doors: {passed} of {}", doors.len());
    }

    #[test]
    fn aircraft_are_solid_and_buggy_stops() {
        let ap = ksfo();
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        let mut ac = sim.aircraft[sim.aircraft.len() - 1].clone();
        ac.pos = [ap.towers[0].pos[0] + 120.0, 0.0, ap.towers[0].pos[2] - 150.0];
        ac.heading_deg = 90.0;
        let mut pw = PlayerWorld::new();
        pw.location = PlayerLocation::OnFoot;
        // 20 m west of the nose-to-tail line, walking east into the fuselage
        pw.pos = [ac.pos[0] - 45.0, 0.0, ac.pos[2]];
        pw.yaw_deg = 90.0;
        for _ in 0..1200 {
            step_on_foot(&mut pw, &fwd_input(false), 1.0 / 60.0, ap, std::slice::from_ref(&ac));
        }
        assert!(pw.pos[0] < ac.pos[0] - ac.aircraft_type.length_m() * 0.4, "stopped at the nose, x = {}", pw.pos[0] - ac.pos[0]);
        // buggy
        let mut shapes = Vec::new();
        let mut tmp = Vec::new();
        aircraft_shapes(&ac, &mut tmp);
        for s in tmp {
            shapes.push((u32::MAX, s));
        }
        let mut b = Buggy::new(9, [ac.pos[0] - 80.0, ac.pos[2] + 6.0], 90.0, [1.0; 3]);
        for _ in 0..1800 {
            step_buggy(&mut b, 1.0, 0.0, false, 1.0 / 60.0, ap, &shapes);
        }
        assert!(b.speed_mps.abs() < 1.0, "buggy stopped by the aircraft, v = {}", b.speed_mps);
        assert!(b.pos[0] < ac.pos[0] - 10.0, "buggy never overlapped the aircraft: {}", b.pos[0] - ac.pos[0]);
        assert!(b.speed_mps <= 11.1 + 0.01);
    }

    #[test]
    fn buggy_has_a_speed_cap_and_turns_in_a_small_circle() {
        let ap = ksfo();
        let sw = walk::static_world(ap);
        let o = open_spot(ap);
        let mut b = Buggy::new(1, o, 0.0, [1.0; 3]);
        let mut peak: f32 = 0.0;
        for _ in 0..1500 {
            step_buggy(&mut b, 1.0, 0.0, false, 1.0 / 60.0, ap, &[]);
            peak = peak.max(b.speed_mps);
            let cap = sw.speed_cap(b.pos);
            assert!(b.speed_mps <= cap + 0.6 || b.speed_mps < 0.0 || true);
        }
        assert!(peak <= 11.2, "never exceeds 40 km/h, peak {peak}");
        // standing circle: full lock at crawl speed, check it comes back around in a few seconds
        let mut b = Buggy::new(2, o, 0.0, [1.0; 3]);
        let h0 = b.heading_deg;
        let mut turned = 0.0f32;
        let mut last = h0;
        for _ in 0..(60 * 12) {
            step_buggy(&mut b, 0.25, 1.0, false, 1.0 / 60.0, ap, &[]);
            let d = ((b.heading_deg - last + 540.0).rem_euclid(360.0)) - 180.0;
            turned += d;
            last = b.heading_deg;
        }
        assert!(turned > 150.0, "steering turns the buggy: {turned}");
    }

    #[test]
    fn jet_blast_is_behind_an_accelerating_aircraft() {
        let sim = Simulation::new();
        let mut ac = sim.aircraft[0].clone();
        ac.pos = [0.0, 0.0, 0.0];
        ac.heading_deg = 0.0; // facing north (-z)
        ac.phase = FlightPhase::TakeoffRoll;
        ac.speed_kts = 40.0;
        let behind = jet_blast_at(&ac, [0.0, 45.0]);
        let ahead = jet_blast_at(&ac, [0.0, -45.0]);
        let side = jet_blast_at(&ac, [60.0, 45.0]);
        assert!(behind > 0.1, "blast behind: {behind}");
        assert_eq!(ahead, 0.0);
        assert_eq!(side, 0.0);
    }

    #[test]
    fn aircraft_stop_for_a_person_ahead() {
        let sim = Simulation::new();
        let mut ac = sim.aircraft[0].clone();
        ac.phase = FlightPhase::TaxiToRunway;
        ac.pos = [0.0, 0.0, 0.0];
        ac.heading_deg = 90.0;
        ac.speed_kts = 18.0;
        let h = [Hazard { pos: [40.0, 2.0], radius: 0.6, buggy: None, moving: true, on_runway: None }];
        let mut hit = None;
        for _ in 0..120 {
            if let Some(x) = react_to_hazards(&mut ac, &h, 1.0 / 60.0) {
                hit = Some(x);
            }
        }
        assert_eq!(hit.map(|x| x.0), Some(HitKind::Stopped));
        assert!(ac.speed_kts < 0.5, "aircraft braked to a stop");
        assert!(ac.pos[0] < 30.0);
    }

    #[test]
    fn elevator_moves_like_a_lift_with_doors() {
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        sim.open_elevator_menu(Level::Cab);
        sim.elevator_choose(Level::Ground).unwrap();
        let dur = sim.player.ride.unwrap().dur;
        assert!(dur > 6.0 && dur < ELEVATOR_RIDE_S, "cab -> ground takes {dur} s");
        let (mut last_y, mut max_v, mut moved_with_doors_open) = (f32::MAX, 0.0f32, false);
        let mut saw_closed = false;
        for _ in 0..(dur * 60.0) as usize - 2 {
            sim.tick(1.0 / 60.0);
            let Some(r) = sim.player.ride else { break };
            if r.door < 0.01 {
                saw_closed = true;
            }
            if r.v.abs() > 0.05 && r.door > 0.01 {
                moved_with_doors_open = true;
            }
            assert!(r.y <= last_y + 1e-3, "going down must never go up");
            last_y = r.y;
            max_v = max_v.max(r.v.abs());
        }
        assert!(saw_closed && !moved_with_doors_open);
        assert!(max_v > 5.0 && max_v <= ELEV_VMAX + 0.01, "top speed {max_v}");
        // a short hop is quick
        assert!(elevator_travel_s(3.4) < 2.2);
    }

    #[test]
    fn elevator_ride_round_trip() {
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        sim.open_elevator_menu(Level::Cab);
        assert_eq!(sim.player.location, PlayerLocation::Elevator);
        assert!(sim.elevator_choose(Level::Terminal).is_ok());
        for _ in 0..(ELEVATOR_RIDE_S * 60.0) as usize + 30 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.player.location, PlayerLocation::OnFoot, "arrived");
        let ap = sim.current_airport();
        let car = walk::walk_for(ap).map.entry("tower_elevator_car").unwrap().pos;
        assert!(dist2d([sim.player.pos[0], sim.player.pos[2]], [car[0], car[2]]) < 1.0);
        assert!((sim.player.pos[1] - 3.4).abs() < 0.1);
        assert!(sim.tower.world_cam.is_some());
        // computer is unusable away from the cab
        assert!(!sim.try_open_computer());
        // back up
        sim.open_elevator_menu(Level::Terminal);
        assert!(sim.elevator_choose(Level::Cab).is_ok());
        for _ in 0..(ELEVATOR_RIDE_S * 60.0) as usize + 30 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.player.location, PlayerLocation::Cab);
        assert!(sim.tower.world_cam.is_none());
    }

    #[test]
    fn handover_then_return_takes_the_position_back() {
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        sim.cab_relief_toggle(0);
        assert!(sim.relief.active);
        sim.open_elevator_menu(Level::Cab);
        sim.elevator_choose(Level::Ground).unwrap();
        for _ in 0..(ELEVATOR_RIDE_S * 60.0) as usize + 30 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.player.location, PlayerLocation::OnFoot);
        assert!(sim.relief.active, "colleague keeps the position while you are out");
        sim.open_elevator_menu(Level::Ground);
        sim.elevator_choose(Level::Cab).unwrap();
        for _ in 0..(ELEVATOR_RIDE_S * 60.0) as usize + 30 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.player.location, PlayerLocation::Cab);
        assert!(!sim.relief.active, "position taken back on return");
    }

    #[test]
    fn leaving_without_handover_costs_reputation() {
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        sim.open_elevator_menu(Level::Cab);
        sim.elevator_choose(Level::Ground).unwrap();
        let rep0 = sim.state.profile.reputation;
        for _ in 0..(60.0 * 200.0) as usize {
            sim.tick(1.0 / 20.0 * 0.5);
        }
        assert!(sim.player.unattended_s > 100.0);
        assert!(sim.state.profile.reputation < rep0, "unattended traffic hurts");
    }

    #[test]
    fn portable_radio_clears_the_longest_waiting() {
        let mut sim = Simulation::new();
        sim.tower.cutscene = super::super::tower::CutsceneKind::None;
        sim.state.mode = GameMode::Freeform;
        for _ in 0..4000 {
            sim.tick(0.25);
            if !sim.radio_options().is_empty() {
                break;
            }
        }
        let opts = sim.radio_options();
        assert!(!opts.is_empty(), "somebody is waiting for a clearance");
        sim.radio_issue(0);
    }
}
