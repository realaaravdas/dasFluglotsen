use crate::data::airports::AirportDef;
use serde::{Deserialize, Serialize};

/// Axis-aligned solid footprints in the cab (centre x, centre z, half x, half z) in cab-local metres; mirrors the
/// layout in `push_tower_cab_interior`.
pub fn cab_obstacles(r: f32) -> Vec<[f32; 4]> {
    let s = r / 9.0;
    let mut v = vec![
        // elevator core on the back wall
        [0.0, 5.0 * s, 2.05 * s, 1.1 * s],
        // supervisor desk and strip island (+ their chairs' zone)
        [-3.3 * s, -0.9 * s + 0.3, 1.4, 0.75],
        [3.3 * s, -0.9 * s + 0.3, 1.1, 0.6],
        // coffee island
        [-r * 0.38 - 0.5, r * 0.34, 1.7, 0.75],
        // briefing podium and utility pillar
        [2.05, r * 0.46 - 1.35, 0.6, 0.5],
        [r * 0.42, r * 0.32, 0.35, 0.35],
    ];
    // equipment racks
    for a_deg in [118.0_f32, 142.0, 218.0, 242.0] {
        let a = a_deg.to_radians();
        v.push([a.sin() * r * 0.86, -a.cos() * r * 0.86, 0.6, 0.6]);
    }
    v
}

/// Balcony: door bearing (degrees from north, 90 = east) and how far the catwalk extends beyond the glass line.
pub const BALCONY_DOOR_DEG: f32 = 105.0;
pub const BALCONY_OUT_M: f32 = 1.9;

/// Walkable area of the cab: the room, a narrow door corridor through the glass on the east side, and the outer balcony ring.
pub fn balcony_walkable(cab_radius: f32, x: f32, z: f32) -> bool {
    let edge_r = (cab_radius * 0.84).max(4.4);
    let max_r = (cab_radius - 1.4).max(3.5);
    let r = (x * x + z * z).sqrt();
    if r <= max_r {
        return true;
    }
    let d = BALCONY_DOOR_DEG.to_radians();
    let (dx, dz) = (d.sin(), -d.cos());
    let along = x * dx + z * dz;
    let across = (x * dz - z * dx).abs();
    if r <= edge_r + 0.15 {
        // door corridor
        return along > 0.0 && across < 0.55;
    }
    r <= edge_r + BALCONY_OUT_M - 0.35
}

fn in_door_corridor(x: f32, z: f32) -> bool {
    let d = BALCONY_DOOR_DEG.to_radians();
    let (dx, dz) = (d.sin(), -d.cos());
    x * dx + z * dz > 0.0 && (x * dz - z * dx).abs() < 0.62
}

/// Free-flying camera drone launched from the tower.
#[derive(Debug, Clone, Default)]
pub struct DroneState {
    pub active: bool,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub boost: bool,
    pub up: f32,
}

/// True when the player (radius 0.35 m) at cab-local (x, z) would overlap furniture, a console bay or a colleague.
pub fn cab_blocked(r: f32, x: f32, z: f32, people: &[[f32; 2]]) -> bool {
    const PR: f32 = 0.35;
    for o in cab_obstacles(r) {
        if (x - o[0]).abs() < o[2] + PR && (z - o[1]).abs() < o[3] + PR {
            return true;
        }
    }
    // controller consoles hug the glass on the front arc
    let edge_r = (r * 0.84).max(4.4);
    if z < 1.0 && (x * x + z * z).sqrt() > edge_r - 1.25 && !in_door_corridor(x, z) {
        return true;
    }
    people.iter().any(|p| (x - p[0]).hypot(z - p[1]) < 0.55 + PR)
}

#[inline]
fn smootherstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn quad_bezier3(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], t: f32) -> [f32; 3] {
    let u = 1.0 - t;
    [
        u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
        u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
        u * u * p0[2] + 2.0 * u * t * p1[2] + t * t * p2[2],
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteractableId {
    Elevator,
    CoffeeMachine,
    OfficeChair,
    AtcComputer,
    Binoculars,
    LightGun,
    WindowBlinds,
    EmergencyAlarm,
    DeskPlant,
    PaperAirplane,
    WallClock,
    DonutBox,
    StickyNotes,
    ShuttleCall,
}

impl InteractableId {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "elevator" => Some(Self::Elevator),
            "coffee" => Some(Self::CoffeeMachine),
            "chair" => Some(Self::OfficeChair),
            "computer" => Some(Self::AtcComputer),
            "binoculars" => Some(Self::Binoculars),
            "light_gun" => Some(Self::LightGun),
            "blinds" => Some(Self::WindowBlinds),
            "alarm" => Some(Self::EmergencyAlarm),
            "plant" => Some(Self::DeskPlant),
            "paper_plane" => Some(Self::PaperAirplane),
            "clock" => Some(Self::WallClock),
            "donuts" => Some(Self::DonutBox),
            "notes" => Some(Self::StickyNotes),
            "shuttle" => Some(Self::ShuttleCall),
            _ => None,
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::Elevator => "[E] Ride Tower Elevator (Lobby Preview / Cab)",
            Self::CoffeeMachine => "[E] Brew Fresh Espresso (+Alertness)",
            Self::OfficeChair => "[E] Sit / Stand & Spin Office Chair",
            Self::AtcComputer => "[E] Use Yosemite ATC Computer",
            Self::Binoculars => "[E] Toggle ATC Binoculars (3.5x Zoom)",
            Self::LightGun => "[E] Flash ATC Light Gun (Green/Red/White)",
            Self::WindowBlinds => "[E] Adjust Cab Anti-Glare Blinds",
            Self::EmergencyAlarm => "[E] Sound ARFF Alarm / Backup Generator",
            Self::DeskPlant => "[E] Water Lucky Tower Fern",
            Self::PaperAirplane => "[E] Throw Paper Airplane Across Cab!",
            Self::WallClock => "[E] Check Zulu Shift Clock",
            Self::DonutBox => "[E] Grab a Glazed Donut (+Morale)",
            Self::StickyNotes => "[E] Read Runway Sticky Notes",
            Self::ShuttleCall => "[E] Board Airside Shuttle to Other Tower",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightGunColor {
    Green,
    Red,
    White,
}

impl LightGunColor {
    pub fn next(self) -> Self {
        match self {
            Self::Green => Self::Red,
            Self::Red => Self::White,
            Self::White => Self::Green,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Green => "STEADY GREEN (Cleared Land/Takeoff)",
            Self::Red => "STEADY RED (Hold/Give Way)",
            Self::White => "FLASHING WHITE (Return to Ramp)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CabInteractable {
    pub id: InteractableId,
    pub local_pos: [f32; 3], // offset from tower center & cab floor y
    pub radius: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colleague {
    pub name: &'static str,
    pub role: &'static str,
    pub local_pos: [f32; 3],
    pub base_pos: [f32; 3],
    pub yaw_deg: f32,
    pub anim_phase: f32,
    pub shirt_rgb: [f32; 3],
    pub callout_timer_s: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutsceneKind {
    None,
    TowerEntry,
    TowerShuttle,
    StoryEnding,
}

#[derive(Debug, Clone)]
pub struct CutsceneMeta {
    pub progress: f32,
    pub fade: f32,
    pub shot_idx: u8,
    pub shot_tag: &'static str,
    pub title: String,
    pub subtitle: String,
    /// Total number of shots in the active cutscene (0 when none).
    pub shot_count: u8,
    /// Linear 0..1 progress inside the current shot.
    pub shot_k: f32,
    /// Seconds (nominal) since the current shot began, and its nominal length.
    pub shot_time_s: f32,
    pub shot_dur_s: f32,
    /// Normalised (0..1) timeline positions of every cut, for the progress ticks.
    pub cuts: Vec<f32>,
    /// Airport-specific lower-third lines for the current shot.
    pub lower_third: Vec<String>,
    /// Show the big animated title card for this shot.
    pub title_card: bool,
    /// Show the closing stats end card for this shot.
    pub end_card: bool,
    /// 0..1 strength of the heat-haze overlay.
    pub shimmer: f32,
}

/// Live sim conditions captured each tick so lower-thirds can quote real local time / weather.
#[derive(Debug, Clone, Default)]
pub struct CutsceneEnv {
    pub local_time: String,
    pub weather: String,
    pub wind_dir: i32,
    pub wind_kts: i32,
    pub vis_m: i32,
    pub atis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperAirplaneState {
    pub active: bool,
    pub local_pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw_deg: f32,
}

#[derive(Debug, Clone)]
pub struct TowerSim {
    pub player_local_pos: [f32; 3], // relative to cab floor center
    pub yaw_deg: f32,
    pub default_yaw_deg: f32,
    pub pitch_deg: f32,
    pub seated_in_chair: bool,
    pub chair_spin_deg: f32,
    pub binoculars_zoom: bool,
    /// aircraft the camera is currently following ("Track in 3D"); None = free look
    pub tracking_ac: Option<u32>,
    pub drone: DroneState,
    pub computer_open: bool,
    pub computer_zoom: f32, // 0.0 normal cab view .. 1.0 zoomed into center iMac monitor
    pub blinds_tint: f32,   // 0.0 clear .. 0.65 tinted
    pub coffee_brewing_s: f32,
    pub elevator_door_open: f32, // 0..1
    pub elevator_riding_s: f32,
    pub light_gun_color: LightGunColor,
    pub light_gun_flash_s: f32,
    pub alarm_flash_s: f32,
    pub plant_watered: u32,
    pub donuts_remaining: u8,
    pub paper_plane: PaperAirplaneState,

    pub focused_interactable: Option<InteractableId>,
    pub interactables: Vec<CabInteractable>,
    pub colleagues: Vec<Colleague>,

    pub cutscene: CutsceneKind,
    pub cutscene_t: f32,
    pub cutscene_duration: f32,
    pub cutscene_last_shot: u8,
    pub shuttle_from_tower: usize,
    pub shuttle_target_tower: usize,
    pub shuttle_cam_pos: [f32; 3],
    pub shuttle_cam_look: [f32; 3],
    pub shuttle_cam_fov: f32,
    pub shuttle_cam_roll: f32,
    pub cutscene_env: CutsceneEnv,
}

impl Default for TowerSim {
    fn default() -> Self {
        let interactables = vec![
            CabInteractable { id: InteractableId::AtcComputer, local_pos: [0.0, 1.05, -4.4], radius: 2.3 },
            CabInteractable { id: InteractableId::OfficeChair, local_pos: [0.0, 0.7, -3.1], radius: 1.8 },
            CabInteractable { id: InteractableId::CoffeeMachine, local_pos: [-4.2, 1.1, 2.2], radius: 2.0 },
            CabInteractable { id: InteractableId::DonutBox, local_pos: [-3.3, 1.05, 2.5], radius: 1.8 },
            CabInteractable { id: InteractableId::Elevator, local_pos: [0.0, 1.2, 5.2], radius: 2.3 },
            CabInteractable { id: InteractableId::Binoculars, local_pos: [2.6, 1.3, -4.2], radius: 2.0 },
            CabInteractable { id: InteractableId::LightGun, local_pos: [-2.4, 1.25, -4.1], radius: 2.0 },
            CabInteractable { id: InteractableId::WindowBlinds, local_pos: [4.2, 1.5, -2.5], radius: 2.1 },
            CabInteractable { id: InteractableId::EmergencyAlarm, local_pos: [4.0, 1.4, 2.2], radius: 2.1 },
            CabInteractable { id: InteractableId::DeskPlant, local_pos: [-1.4, 1.15, -4.2], radius: 1.7 },
            CabInteractable { id: InteractableId::PaperAirplane, local_pos: [1.3, 1.05, -4.1], radius: 1.7 },
            CabInteractable { id: InteractableId::WallClock, local_pos: [2.5, 2.1, 4.2], radius: 2.4 },
            CabInteractable { id: InteractableId::StickyNotes, local_pos: [-0.8, 1.2, -4.45], radius: 1.6 },
            CabInteractable { id: InteractableId::ShuttleCall, local_pos: [-1.6, 1.25, 4.9], radius: 2.2 },
        ];

        let colleagues = vec![
            Colleague {
                name: "Elena",
                role: "Ground Controller",
                local_pos: [-3.4, 0.0, -2.6],
                base_pos: [-3.4, 0.0, -2.6],
                yaw_deg: -25.0,
                anim_phase: 0.4,
                shirt_rgb: [0.18, 0.36, 0.62],
                callout_timer_s: 16.0,
            },
            Colleague {
                name: "Marcus",
                role: "Local Controller",
                local_pos: [3.2, 0.0, -2.5],
                base_pos: [3.2, 0.0, -2.5],
                yaw_deg: 22.0,
                anim_phase: 2.1,
                shirt_rgb: [0.22, 0.48, 0.38],
                callout_timer_s: 24.0,
            },
            Colleague {
                name: "Chief Weber",
                role: "Watch Supervisor",
                local_pos: [2.2, 0.0, 1.4],
                base_pos: [2.2, 0.0, 1.4],
                yaw_deg: -135.0,
                anim_phase: 4.0,
                shirt_rgb: [0.76, 0.78, 0.82],
                callout_timer_s: 34.0,
            },
        ];

        Self {
            player_local_pos: [0.0, 1.68, -2.0],
            yaw_deg: 0.0,
            default_yaw_deg: 0.0,
            pitch_deg: -11.5,
            seated_in_chair: false,
            chair_spin_deg: 0.0,
            binoculars_zoom: false,
            tracking_ac: None,
            drone: DroneState::default(),
            computer_open: false,
            computer_zoom: 0.0,
            blinds_tint: 0.0,
            coffee_brewing_s: 0.0,
            elevator_door_open: 0.0,
            elevator_riding_s: 0.0,
            light_gun_color: LightGunColor::Green,
            light_gun_flash_s: 0.0,
            alarm_flash_s: 0.0,
            plant_watered: 0,
            donuts_remaining: 6,
            paper_plane: PaperAirplaneState {
                active: false,
                local_pos: [1.3, 1.15, -4.1],
                vel: [0.0, 0.0, 0.0],
                yaw_deg: 0.0,
            },
            focused_interactable: None,
            interactables,
            colleagues,
            cutscene: CutsceneKind::None,
            cutscene_t: 0.0,
            cutscene_duration: 1.0,
            cutscene_last_shot: 0,
            shuttle_from_tower: 0,
            shuttle_target_tower: 0,
            shuttle_cam_pos: [0.0, 20.0, 0.0],
            shuttle_cam_look: [0.0, 0.0, 0.0],
            shuttle_cam_fov: 56.0,
            shuttle_cam_roll: 0.0,
            cutscene_env: CutsceneEnv::default(),
        }
    }
}

impl TowerSim {
    pub fn sync_to_cab_radius(&mut self, cab_radius: f32) {
        let edge_r = (cab_radius * 0.84).max(4.4);
        self.player_local_pos = [0.0, 1.68, -(edge_r - 2.35)];
        self.pitch_deg = -11.5;

        for item in &mut self.interactables {
            item.local_pos = match item.id {
                InteractableId::AtcComputer => [0.0, 1.02, -edge_r],
                InteractableId::OfficeChair => [0.0, 0.7, -(edge_r - 1.15)],
                InteractableId::Binoculars => [edge_r * 0.48, 1.15, -edge_r * 0.87],
                InteractableId::LightGun => [-edge_r * 0.48, 1.15, -edge_r * 0.87],
                InteractableId::DeskPlant => [-1.25, 1.05, -edge_r + 0.15],
                InteractableId::PaperAirplane => [1.25, 1.02, -edge_r + 0.15],
                InteractableId::StickyNotes => [-0.65, 1.08, -edge_r - 0.05],
                InteractableId::Elevator => [0.0, 1.2, cab_radius * 0.46],
                InteractableId::CoffeeMachine => [-cab_radius * 0.42, 1.1, cab_radius * 0.34],
                InteractableId::DonutBox => [-cab_radius * 0.30, 1.05, cab_radius * 0.36],
                InteractableId::EmergencyAlarm => [cab_radius * 0.42, 1.4, cab_radius * 0.32],
                InteractableId::WindowBlinds => [edge_r * 0.82, 1.5, -edge_r * 0.45],
                InteractableId::WallClock => [cab_radius * 0.25, 2.1, cab_radius * 0.42],
                InteractableId::ShuttleCall => [-1.6, 1.25, cab_radius * 0.44],
            };
        }

        // Stand each colleague just behind their workstation, clear of every obstacle, facing the glass.
        let stations = [(-0.5_f32, -0.78_f32), (0.5, -0.78), (-0.24 * cab_radius / edge_r.max(0.1), 0.16 * cab_radius / edge_r.max(0.1))];
        for (i, st) in stations.iter().enumerate() {
            let len = (st.0 * st.0 + st.1 * st.1).sqrt().max(0.01);
            let (dx, dz) = (st.0 / len, st.1 / len);
            let mut dist = if i < 2 { edge_r - 1.75 } else { len * edge_r };
            let mut pos = [dx * dist, dz * dist];
            let mut guard = 0;
            while cab_blocked(cab_radius, pos[0], pos[1], &[]) && guard < 40 {
                dist -= 0.15;
                pos = [dx * dist, dz * dist];
                guard += 1;
            }
            if let Some(c) = self.colleagues.get_mut(i) {
                c.base_pos = [pos[0], 0.0, pos[1]];
                c.local_pos = c.base_pos;
                if i < 2 {
                    // face the console / window (outward from centre)
                    c.yaw_deg = dx.atan2(-dz).to_degrees();
                }
            }
        }
        self.paper_plane.local_pos = [1.25, 1.08, -edge_r + 0.15];
    }

    pub fn sync_to_airport(&mut self, ap: &AirportDef, tower_idx: usize) {
        let tw = &ap.towers[tower_idx % ap.towers.len()];
        self.sync_to_cab_radius(tw.cab_radius_m);

        let mut target_x = 0.0_f32;
        let mut target_z = 0.0_f32;
        let mut weight = 0.0_f32;
        if let Some(rw) = ap.runways.first() {
            target_x += rw.center[0] * 0.65;
            target_z += rw.center[1] * 0.65;
            weight += 0.65;
        }
        if let Some(tm) = ap.terminals.first() {
            target_x += tm.center[0] * 0.35;
            target_z += tm.center[1] * 0.35;
            weight += 0.35;
        }
        let target_yaw = if weight > 0.1 {
            let cx = target_x / weight;
            let cz = target_z / weight;
            let dx = cx - tw.pos[0];
            let dz = cz - tw.pos[2];
            if dx * dx + dz * dz > 1.0 {
                // face the airfield exactly (previously clamped to +/-55 deg, which left some towers looking away)
                dx.atan2(-dz).to_degrees().rem_euclid(360.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.default_yaw_deg = target_yaw;
        self.yaw_deg = target_yaw;
        self.pitch_deg = -10.5;
    }

    pub fn start_tower_entry_cutscene(&mut self) {
        self.cutscene = CutsceneKind::TowerEntry;
        self.cutscene_t = 0.0;
        self.cutscene_duration = shot_total(ENTRY_SHOTS);
        self.cutscene_last_shot = 0;
        self.elevator_door_open = 0.0;
        self.yaw_deg = self.default_yaw_deg;
        self.pitch_deg = -10.5;
        self.computer_open = false;
    }

    pub fn start_shuttle_cutscene(&mut self, ap: &AirportDef, from_idx: usize, to_idx: usize) {
        self.cutscene = CutsceneKind::TowerShuttle;
        self.cutscene_t = 0.0;
        self.cutscene_duration = shot_total(SHUTTLE_SHOTS);
        self.cutscene_last_shot = 0;
        self.shuttle_from_tower = from_idx;
        self.shuttle_target_tower = to_idx;
        let t0 = &ap.towers[from_idx % ap.towers.len()];
        let t1 = &ap.towers[to_idx % ap.towers.len()];
        self.shuttle_cam_pos = [t0.pos[0], t0.cab_height_m + 3.0, t0.pos[2] + t0.cab_radius_m * 1.9];
        self.shuttle_cam_look = [t1.pos[0], 3.0, t1.pos[2]];
        self.shuttle_cam_fov = 48.0;
        self.shuttle_cam_roll = 0.0;
        self.computer_open = false;
    }

    pub fn start_story_ending_cutscene(&mut self) {
        self.cutscene = CutsceneKind::StoryEnding;
        self.cutscene_t = 0.0;
        self.cutscene_duration = shot_total(ENDING_SHOTS);
        self.cutscene_last_shot = 0;
        self.computer_open = false;
    }

    pub fn shuttle_van_pose(&self, ap: &AirportDef) -> Option<([f32; 3], f32)> {
        if self.cutscene != CutsceneKind::TowerShuttle || ap.towers.is_empty() {
            return None;
        }
        let n = ap.towers.len();
        let from_t = &ap.towers[self.shuttle_from_tower % n];
        let to_t = &ap.towers[self.shuttle_target_tower % n];
        let tt = self.nominal_time(SHUTTLE_SHOTS);
        Some(van_pose_at(from_t, to_t, tt))
    }

    pub fn ending_formation_poses(&self, ap: &AirportDef, tower_idx: usize) -> Vec<([f32; 3], f32, f32)> {
        if self.cutscene != CutsceneKind::StoryEnding || ap.towers.is_empty() {
            return Vec::new();
        }
        let t = &ap.towers[tower_idx % ap.towers.len()];
        formation_at(t, self.nominal_time(ENDING_SHOTS))
    }

    /// Ambient 3D props (aircraft on approach, kerbside traffic, ramp crews) for the active cutscene.
    pub fn cutscene_props(&self, ap: &AirportDef, tower_idx: usize) -> CutsceneProps {
        let mut props = CutsceneProps::default();
        if self.cutscene == CutsceneKind::None || ap.towers.is_empty() {
            return props;
        }
        let t = &ap.towers[tower_idx % ap.towers.len()];
        let st = Stage::new(ap, t);
        match self.cutscene {
            CutsceneKind::TowerEntry => {
                let tt = self.nominal_time(ENTRY_SHOTS);
                let (s0, d0) = shot_window(ENTRY_SHOTS, ENTRY_RUNWAY_SHOT);
                let t_td = s0 + d0 * 0.60;
                props.aircraft.push(landing_plane(&st, tt, t_td));
                props.aircraft.push(departing_plane(&st, tt));
                kerb_traffic(&st, tt, &mut props);
                apron_crew(&st, tt, false, &mut props);
            }
            CutsceneKind::TowerShuttle => {
                let from_t = &ap.towers[self.shuttle_from_tower % ap.towers.len()];
                let to_t = &ap.towers[self.shuttle_target_tower % ap.towers.len()];
                let tt = self.nominal_time(SHUTTLE_SHOTS);
                let (vp, _) = van_pose_at(from_t, to_t, SHUTTLE_OVERHEAD_T);
                let hdg = st.rw_hdg;
                let dir = [hdg.to_radians().sin(), -hdg.to_radians().cos()];
                let dt = tt - SHUTTLE_OVERHEAD_T;
                props.aircraft.push(PropAircraft {
                    pos: [vp[0] + dir[0] * dt * 62.0, 46.0 + (dt * 0.4).max(-2.0), vp[2] + dir[1] * dt * 62.0],
                    hdg,
                    pitch: 3.0,
                    bank: 0.0,
                    gear_down: true,
                    heavy: true,
                    seed: 11,
                    rollout: false,
                });
                apron_crew(&st, tt, false, &mut props);
            }
            CutsceneKind::StoryEnding => {
                let tt = self.nominal_time(ENDING_SHOTS);
                apron_crew(&st, tt, true, &mut props);
            }
            CutsceneKind::None => {}
        }
        props
    }

    /// Nominal (table) seconds elapsed in the active cutscene; independent of speed-ups.
    fn nominal_time(&self, table: &[ShotDef]) -> f32 {
        let p = (self.cutscene_t / self.cutscene_duration.max(0.1)).clamp(0.0, 1.0);
        p * shot_total(table)
    }

    fn active_table(&self) -> &'static [ShotDef] {
        match self.cutscene {
            CutsceneKind::TowerEntry => ENTRY_SHOTS,
            CutsceneKind::TowerShuttle => SHUTTLE_SHOTS,
            CutsceneKind::StoryEnding => ENDING_SHOTS,
            CutsceneKind::None => &[],
        }
    }

    /// Camera pose for the active cutscene, evaluated from the shot table (no shake applied beyond the shot's own).
    fn director_pose(&self, ap: &AirportDef, tower_idx: usize) -> ([f32; 3], [f32; 3], f32, f32) {
        let table = self.active_table();
        let n = ap.towers.len();
        let t = &ap.towers[tower_idx % n];
        let tt = self.nominal_time(table);
        let loc = locate_shot(table, tt);
        let shot = &table[loc.idx];
        let st = Stage::new(ap, t);
        let from_t = &ap.towers[self.shuttle_from_tower % n];
        let to_t = &ap.towers[self.shuttle_target_tower % n];
        let ctx = Ctx {
            ap,
            t,
            tw0: from_t,
            tw1: to_t,
            tower: self,
            st: &st,
            env: &self.cutscene_env,
            tt,
            k: loc.k,
            ks: smootherstep(loc.k),
            dur: loc.dur,
            start: loc.start,
            idx: loc.idx,
        };
        let mut pose = (shot.cam)(&ctx);
        apply_handheld(&mut pose, tt, shot.shake);
        if pose.pos[1] < 0.35 {
            pose.pos[1] = 0.35;
        }
        (pose.pos, pose.look, pose.fov.clamp(6.0, 85.0), pose.roll)
    }

    pub fn cutscene_meta(&self, ap: &AirportDef, tower_idx: usize) -> CutsceneMeta {
        let table = self.active_table();
        if self.cutscene == CutsceneKind::None || table.is_empty() || ap.towers.is_empty() {
            return CutsceneMeta {
                progress: 0.0,
                fade: 0.0,
                shot_idx: 0,
                shot_tag: "",
                title: String::new(),
                subtitle: String::new(),
                shot_count: 0,
                shot_k: 0.0,
                shot_time_s: 0.0,
                shot_dur_s: 0.0,
                cuts: Vec::new(),
                lower_third: Vec::new(),
                title_card: false,
                end_card: false,
                shimmer: 0.0,
            };
        }
        let n = ap.towers.len();
        let p = (self.cutscene_t / self.cutscene_duration.max(0.1)).clamp(0.0, 1.0);
        let total = shot_total(table);
        let tt = p * total;
        let loc = locate_shot(table, tt);
        let shot = &table[loc.idx];
        let t = &ap.towers[tower_idx % n];
        let st = Stage::new(ap, t);
        let ctx = Ctx {
            ap,
            t,
            tw0: &ap.towers[self.shuttle_from_tower % n],
            tw1: &ap.towers[self.shuttle_target_tower % n],
            tower: self,
            st: &st,
            env: &self.cutscene_env,
            tt,
            k: loc.k,
            ks: smootherstep(loc.k),
            dur: loc.dur,
            start: loc.start,
            idx: loc.idx,
        };
        let (title, subtitle) = (shot.text)(&ctx);
        // dip-to-black envelope: fade up from black, dip at every `Dip` cut, optional fade-out
        let mut fade = if tt < 1.0 { smootherstep(1.0 - tt / 1.0) } else { 0.0 };
        let mut acc = 0.0;
        let mut cuts = Vec::with_capacity(table.len());
        for (i, sd) in table.iter().enumerate() {
            if i > 0 {
                cuts.push(acc / total);
                if sd.cut == Cut::Dip {
                    let d = (tt - acc).abs();
                    if d < 0.30 {
                        let k = 1.0 - d / 0.30;
                        fade = fade.max(k * k * 0.9);
                    }
                }
            }
            acc += sd.dur;
        }
        let fade_out_s = match self.cutscene {
            CutsceneKind::StoryEnding => 1.6,
            CutsceneKind::TowerShuttle => 0.5,
            _ => 0.0,
        };
        if fade_out_s > 0.0 && tt > total - fade_out_s {
            fade = fade.max(smootherstep((tt - (total - fade_out_s)) / fade_out_s) * 0.8);
        }
        CutsceneMeta {
            progress: p,
            fade: fade.clamp(0.0, 1.0),
            shot_idx: (loc.idx + 1) as u8,
            shot_tag: shot.tag,
            title,
            subtitle,
            shot_count: table.len() as u8,
            shot_k: loc.k,
            shot_time_s: tt - loc.start,
            shot_dur_s: loc.dur,
            cuts,
            lower_third: info_lines(&ctx, shot.info),
            title_card: shot.title_card,
            end_card: shot.end_card,
            shimmer: shot.shimmer,
        }
    }

    pub fn move_player(&mut self, fwd: f32, right: f32, yaw_delta: f32, pitch_delta: f32, cab_radius: f32, dt: f32) {
        if self.tracking_ac.is_some() && (yaw_delta.abs() > 0.01 || pitch_delta.abs() > 0.01) {
            // the player grabbed the view: release the tracking camera and its zoom
            self.tracking_ac = None;
            self.binoculars_zoom = false;
        }
        if self.drone.active {
            // the drone steals the controls: mouse looks, WASD flies, Space/Ctrl climb and descend
            self.drone.yaw_deg = (self.drone.yaw_deg + yaw_delta).rem_euclid(360.0);
            self.drone.pitch_deg = (self.drone.pitch_deg + pitch_delta).clamp(-85.0, 85.0);
            let sp = if self.drone.boost { 70.0 } else { 22.0 } * dt;
            let yr = self.drone.yaw_deg.to_radians();
            let pr = self.drone.pitch_deg.to_radians();
            let (fx, fz) = (yr.sin(), -yr.cos());
            self.drone.pos[0] += (fx * pr.cos() * fwd + yr.cos() * right) * sp;
            self.drone.pos[2] += (fz * pr.cos() * fwd + yr.sin() * right) * sp;
            self.drone.pos[1] += (pr.sin() * fwd + self.drone.up) * sp;
            self.drone.pos[1] = self.drone.pos[1].clamp(1.5, 450.0);
            return;
        }
        self.yaw_deg = (self.yaw_deg + yaw_delta).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg + pitch_delta).clamp(-78.0, 72.0);

        if self.seated_in_chair {
            if fwd.abs() > 0.1 || right.abs() > 0.1 {
                // Spin chair lightly with A/D!
                self.chair_spin_deg = (self.chair_spin_deg + right * 140.0 * dt) % 360.0;
            }
            return;
        }

        if self.cutscene != CutsceneKind::None || self.computer_open {
            return;
        }

        let rad = self.yaw_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();
        let speed = 4.2 * dt;
        let mut nx = self.player_local_pos[0] + (fx * fwd + rx * right) * speed;
        let mut nz = self.player_local_pos[2] + (fz * fwd + rz * right) * speed;

        let max_r = (cab_radius - 1.4).max(3.5);
        let edge_r = (cab_radius * 0.84).max(4.4);
        let (px, pz) = (self.player_local_pos[0], self.player_local_pos[2]);
        let was_out = (px * px + pz * pz).sqrt() > max_r - 0.001;
        if !balcony_walkable(cab_radius, nx, nz) {
            if was_out {
                // already in the door corridor / on the balcony: slide along the railing instead of snapping back inside
                if balcony_walkable(cab_radius, nx, pz) {
                    nz = pz;
                } else if balcony_walkable(cab_radius, px, nz) {
                    nx = px;
                } else {
                    nx = px;
                    nz = pz;
                }
            } else {
                let dist = (nx * nx + nz * nz).sqrt();
                nx = nx / dist * max_r;
                nz = nz / dist * max_r;
                if !balcony_walkable(cab_radius, nx, nz) {
                    nx = px;
                    nz = pz;
                }
            }
        }
        let outside = (nx * nx + nz * nz).sqrt() > edge_r - 0.3;
        // solid furniture, the elevator core and the watch team: slide along obstacles instead of walking through
        let (ox, oz) = (self.player_local_pos[0], self.player_local_pos[2]);
        let people: Vec<[f32; 2]> = self.colleagues.iter().map(|c| [c.local_pos[0], c.local_pos[2]]).collect();
        if !outside && cab_blocked(cab_radius, nx, nz, &people) {
            if !cab_blocked(cab_radius, nx, oz, &people) {
                nz = oz;
            } else if !cab_blocked(cab_radius, ox, nz, &people) {
                nx = ox;
            } else {
                nx = ox;
                nz = oz;
            }
        }
        self.player_local_pos[0] = nx;
        self.player_local_pos[2] = nz;
    }

    pub fn update_focus_raycast(&mut self, has_shuttle: bool) {
        let rad = self.yaw_deg.to_radians();
        let prad = self.pitch_deg.to_radians();
        let look_x = rad.sin() * prad.cos();
        let look_y = prad.sin();
        let look_z = -rad.cos() * prad.cos();

        let mut best: Option<(InteractableId, f32)> = None;
        for item in &self.interactables {
            if item.id == InteractableId::ShuttleCall && !has_shuttle {
                continue;
            }
            let dx = item.local_pos[0] - self.player_local_pos[0];
            let dy = item.local_pos[1] - self.player_local_pos[1];
            let dz = item.local_pos[2] - self.player_local_pos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > item.radius + 1.8 {
                continue;
            }
            let dot = (dx * look_x + dy * look_y + dz * look_z) / dist.max(0.01);
            if dot > 0.72 {
                let score = dist - dot * 1.4;
                if best.map(|b| score < b.1).unwrap_or(true) {
                    best = Some((item.id, score));
                }
            }
        }
        self.focused_interactable = best.map(|b| b.0);
    }

    pub fn tick(&mut self, ap: &AirportDef, current_tower_idx: &mut usize, dt: f32) {
        if self.coffee_brewing_s > 0.0 {
            self.coffee_brewing_s = (self.coffee_brewing_s - dt).max(0.0);
        }
        let target_zoom = if self.computer_open && self.cutscene == CutsceneKind::None {
            1.0
        } else {
            0.0
        };
        self.computer_zoom += (target_zoom - self.computer_zoom) * (dt * 7.5).min(1.0);
        if self.light_gun_flash_s > 0.0 {
            self.light_gun_flash_s = (self.light_gun_flash_s - dt).max(0.0);
        }
        if self.alarm_flash_s > 0.0 {
            self.alarm_flash_s = (self.alarm_flash_s - dt).max(0.0);
        }
        if self.elevator_riding_s > 0.0 {
            self.elevator_riding_s = (self.elevator_riding_s - dt).max(0.0);
            self.elevator_door_open = if self.elevator_riding_s < 0.8 { 1.0 } else { 0.0 };
        } else {
            self.elevator_door_open = (self.elevator_door_open - dt * 0.4).max(0.0);
        }

        // Paper airplane flight inside the cab!
        if self.paper_plane.active {
            self.paper_plane.local_pos[0] += self.paper_plane.vel[0] * dt;
            self.paper_plane.local_pos[1] += self.paper_plane.vel[1] * dt;
            self.paper_plane.local_pos[2] += self.paper_plane.vel[2] * dt;
            self.paper_plane.vel[1] -= 0.45 * dt;
            let r = (self.paper_plane.local_pos[0].powi(2) + self.paper_plane.local_pos[2].powi(2)).sqrt();
            if self.paper_plane.local_pos[1] <= 0.25 || r > 6.5 {
                self.paper_plane.active = false;
                self.paper_plane.local_pos = [1.3, 1.08, -4.1];
            }
        }

        // Animate colleagues subtly patrolling/gesturing at consoles
        for (i, c) in self.colleagues.iter_mut().enumerate() {
            c.anim_phase += dt * (1.2 + i as f32 * 0.2);
            // stay planted at the workstation: only a faint weight shift, no gliding around the room
            c.local_pos[0] = c.base_pos[0] + (c.anim_phase * 0.35).sin() * 0.02;
            c.local_pos[2] = c.base_pos[2] + (c.anim_phase * 0.28).cos() * 0.02;
        }

        // Cutscene progression
        if self.cutscene != CutsceneKind::None {
            self.cutscene_t += dt;
            let p = (self.cutscene_t / self.cutscene_duration.max(0.1)).clamp(0.0, 1.0);
            let table = self.active_table();
            let tt = p * shot_total(table);
            let loc = locate_shot(table, tt);
            let [d0, d1, ramp] = table[loc.idx].door;
            self.elevator_door_open = lerp(d0, d1, smootherstep(loc.k / ramp.max(0.01)));
            if self.cutscene == CutsceneKind::TowerShuttle {
                let (pos, look, fov, roll) = self.director_pose(ap, *current_tower_idx);
                self.shuttle_cam_pos = pos;
                self.shuttle_cam_look = look;
                self.shuttle_cam_fov = fov;
                self.shuttle_cam_roll = roll;
            }
            if p >= 1.0 {
                match self.cutscene {
                    CutsceneKind::TowerEntry => {
                        self.elevator_door_open = 0.0;
                    }
                    CutsceneKind::TowerShuttle => {
                        let to_t = &ap.towers[self.shuttle_target_tower % ap.towers.len()];
                        *current_tower_idx = self.shuttle_target_tower % ap.towers.len();
                        self.sync_to_cab_radius(to_t.cab_radius_m);
                    }
                    _ => {}
                }
                self.cutscene = CutsceneKind::None;
            }
        }

        self.update_focus_raycast(ap.has_shuttle());
    }

    pub fn camera_world_pose(&self, ap: &AirportDef, tower_idx: usize) -> ([f32; 3], [f32; 3], f32, f32) {
        let t = &ap.towers[tower_idx % ap.towers.len()];
        let cab_y = t.cab_height_m;
        let cab_r = t.cab_radius_m.max(4.8);
        if self.drone.active && self.cutscene == CutsceneKind::None {
            let yr = self.drone.yaw_deg.to_radians();
            let pr = self.drone.pitch_deg.to_radians();
            let p = self.drone.pos;
            let look = [p[0] + yr.sin() * pr.cos() * 100.0, p[1] + pr.sin() * 100.0, p[2] - yr.cos() * pr.cos() * 100.0];
            return (p, look, 74.0, 0.0);
        }
        match self.cutscene {
            CutsceneKind::TowerEntry | CutsceneKind::TowerShuttle | CutsceneKind::StoryEnding => {
                self.director_pose(ap, tower_idx)
            }
            CutsceneKind::None => {
                let elev_y_offset = if self.elevator_riding_s > 0.0 {
                    let s = (self.elevator_riding_s / 3.0 * std::f32::consts::PI).sin();
                    -s * (cab_y * 0.72)
                } else {
                    0.0
                };
                let eye_y = if self.seated_in_chair { 1.28 } else { 1.68 };
                let pos = [
                    t.pos[0] + self.player_local_pos[0],
                    cab_y + eye_y + elev_y_offset,
                    t.pos[2] + self.player_local_pos[2],
                ];
                let rad = (self.yaw_deg + if self.seated_in_chair { self.chair_spin_deg } else { 0.0 }).to_radians();
                let prad = self.pitch_deg.to_radians();
                let look = [
                    pos[0] + rad.sin() * prad.cos() * 100.0,
                    pos[1] + prad.sin() * 100.0,
                    pos[2] - rad.cos() * prad.cos() * 100.0,
                ];
                let fov = if self.binoculars_zoom { 18.0 } else { 62.0 };
                if self.computer_zoom > 0.001 {
                    let z = self.computer_zoom.clamp(0.0, 1.0);
                    let k = z * z * (3.0 - 2.0 * z);
                    let edge_r = (t.cab_radius_m * 0.84).max(4.4);
                    let pc_pos = [t.pos[0], cab_y + 1.08, t.pos[2] - (edge_r - 0.88)];
                    let pc_look = [t.pos[0], cab_y + 1.02, t.pos[2] - (edge_r + 0.05)];
                    (lerp3(pos, pc_pos, k), lerp3(look, pc_look, k), fov + (42.0 - fov) * k, 0.0)
                } else {
                    (pos, look, fov, 0.0)
                }
            }
        }
    }
}

// ======================================================================================
// Cinematic director: data-driven shot tables, stage geometry, camera moves, ambient props
// ======================================================================================

type V3 = [f32; 3];

#[inline]
fn v_add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn v_sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn v_mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn v_len(a: V3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
#[inline]
fn v_norm(a: V3) -> V3 {
    let l = v_len(a);
    if l < 1e-5 {
        [0.0, 0.0, -1.0]
    } else {
        v_mul(a, 1.0 / l)
    }
}
#[inline]
fn v_cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
#[inline]
fn p3(xz: [f32; 2], y: f32) -> V3 {
    [xz[0], y, xz[1]]
}
#[inline]
fn xz_add(a: [f32; 2], b: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] + b[0] * s, a[1] + b[1] * s]
}
/// Unit forward vector on the ground plane for a compass heading (0 = -z/north, 90 = +x/east).
#[inline]
fn hdg_fwd(h: f32) -> [f32; 2] {
    let r = h.to_radians();
    [r.sin(), -r.cos()]
}
#[inline]
fn hdg_rgt(h: f32) -> [f32; 2] {
    let r = h.to_radians();
    [r.cos(), r.sin()]
}
#[inline]
fn hdg_of(d: [f32; 2]) -> f32 {
    d[0].atan2(-d[1]).to_degrees()
}

#[derive(Debug, Clone, Copy)]
pub struct CamPose {
    pub pos: V3,
    pub look: V3,
    pub fov: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// Quick dip through black.
    Dip,
    /// Straight cut (matched action / continuous move).
    Hard,
}

#[derive(Debug, Clone, Copy)]
enum Info {
    Airport,
    Field,
    Runways,
    Conditions,
    Tower,
    Terminal,
    Gates,
}

type CamFn = fn(&Ctx) -> CamPose;
type TextFn = fn(&Ctx) -> (String, String);

/// One entry of a cutscene's shot list. Everything about a shot lives here.
struct ShotDef {
    tag: &'static str,
    /// Nominal length in seconds; real playback is rescaled to `cutscene_duration`.
    dur: f32,
    cut: Cut,
    cam: CamFn,
    text: TextFn,
    info: &'static [Info],
    /// Handheld micro-shake amplitude (0 = locked off).
    shake: f32,
    /// Heat-haze overlay strength 0..1.
    shimmer: f32,
    /// Elevator door open value at shot start, at ramp end, and the fraction of the shot the ramp takes.
    door: [f32; 3],
    title_card: bool,
    end_card: bool,
}

struct Ctx<'a> {
    ap: &'a AirportDef,
    t: &'a crate::data::airports::TowerDef,
    tw0: &'a crate::data::airports::TowerDef,
    tw1: &'a crate::data::airports::TowerDef,
    tower: &'a TowerSim,
    st: &'a Stage,
    env: &'a CutsceneEnv,
    /// Nominal seconds since the cutscene began.
    tt: f32,
    /// Linear 0..1 within the shot, and its smootherstep.
    k: f32,
    ks: f32,
    dur: f32,
    start: f32,
    idx: usize,
}

struct ShotLoc {
    idx: usize,
    start: f32,
    dur: f32,
    k: f32,
}

fn shot_total(table: &[ShotDef]) -> f32 {
    table.iter().map(|s| s.dur).sum::<f32>().max(0.1)
}

fn shot_window(table: &[ShotDef], idx: usize) -> (f32, f32) {
    let start: f32 = table.iter().take(idx).map(|s| s.dur).sum();
    (start, table[idx].dur)
}

fn locate_shot(table: &[ShotDef], tt: f32) -> ShotLoc {
    let mut acc = 0.0;
    for (i, s) in table.iter().enumerate() {
        if tt < acc + s.dur || i + 1 == table.len() {
            let k = ((tt - acc) / s.dur.max(0.01)).clamp(0.0, 1.0);
            return ShotLoc { idx: i, start: acc, dur: s.dur, k };
        }
        acc += s.dur;
    }
    ShotLoc { idx: 0, start: 0.0, dur: 1.0, k: 0.0 }
}

/// Layered-sine handheld camera: small angular jitter on the look point, tiny positional drift, and roll.
fn apply_handheld(pose: &mut CamPose, tt: f32, amp: f32) {
    if amp <= 0.0 {
        return;
    }
    let n = |f: f32, ph: f32| (tt * f + ph).sin();
    let sx = n(1.7, 0.0) + 0.45 * n(3.1, 1.3);
    let sy = n(1.3, 2.1) + 0.40 * n(3.7, 0.7);
    let sr = n(0.9, 0.5) + 0.40 * n(3.7, 2.4);
    let fwd = v_sub(pose.look, pose.pos);
    let dist = v_len(fwd).max(1.0);
    let fwd = v_norm(fwd);
    let mut right = v_cross(fwd, [0.0, 1.0, 0.0]);
    if v_len(right) < 1e-3 {
        right = [1.0, 0.0, 0.0];
    }
    let right = v_norm(right);
    let up = v_cross(right, fwd);
    // ~0.22 degrees of angular wobble at amp 1
    let ang = 0.0038 * amp * dist;
    pose.look = v_add(pose.look, v_add(v_mul(right, sx * ang), v_mul(up, sy * ang)));
    pose.pos = v_add(pose.pos, v_add(v_mul(right, sx * 0.012 * amp), v_mul(up, sy * 0.016 * amp)));
    pose.roll += sr * 0.32 * amp;
}

// ---------------------------------------------------------------- stage geometry ----

/// Key airport geometry the camera rigs are laid out against (all derived from the AirportDef).
struct Stage {
    icao: &'static str,
    tw: V3,
    cab_y: f32,
    cab_r: f32,
    apt: [f32; 2],
    term_c: [f32; 2],
    term_u: [f32; 2],
    term_land: [f32; 2],
    term_len: f32,
    term_depth: f32,
    term_name: &'static str,
    gate: [f32; 2],
    gate_fwd: [f32; 2],
    gate_count: usize,
    rw_a: [f32; 2],
    rw_dir: [f32; 2],
    rw_perp: [f32; 2],
    rw_len: f32,
    rw_hdg: f32,
}

impl Stage {
    /// True when no surveyed building wall lies within `r` metres of the ground point (always true for synthetic airports).
    fn clear(&self, p: [f32; 2], r: f32) -> bool {
        crate::data::airports::nearest_wall(self.icao, p, r).is_none()
    }

    fn new(ap: &AirportDef, t: &crate::data::airports::TowerDef) -> Stage {
        use crate::data::airports::TerminalStyle;
        let tw2 = [t.pos[0], t.pos[2]];
        // longest runway
        let rw = ap.runways.iter().max_by(|a, b| a.length_m.partial_cmp(&b.length_m).unwrap_or(std::cmp::Ordering::Equal));
        let (rw_a, rw_dir, rw_len, rw_hdg, rw_center) = match rw {
            Some(r) => {
                let d = hdg_fwd(r.heading_deg);
                (xz_add(r.center, d, -r.length_m * 0.5), d, r.length_m, r.heading_deg, r.center)
            }
            None => {
                let c = [tw2[0] + 420.0, tw2[1]];
                (xz_add(c, [0.0, -1.0], 1500.0), [0.0, -1.0], 3000.0, 0.0, c)
            }
        };
        let rw_perp = hdg_rgt(rw_hdg);
        // best "concourse-like" terminal: long, reasonably close to the tower (def footprints can be huge blobs)
        let term = ap
            .terminals
            .iter()
            .filter(|tm| !matches!(tm.style, TerminalStyle::ThemeBuilding))
            .max_by(|a, b| {
                let score = |tm: &crate::data::airports::TerminalDef| {
                    let d = ((tm.center[0] - tw2[0]).powi(2) + (tm.center[1] - tw2[1]).powi(2)).sqrt();
                    tm.size[0] * tm.size[2].min(140.0) / (1.0 + d / 700.0)
                };
                score(a).partial_cmp(&score(b)).unwrap_or(std::cmp::Ordering::Equal)
            });
        let (term_c, term_u, term_n, term_len, term_depth, term_name) = match term {
            Some(tm) => {
                let r = tm.yaw_deg.to_radians();
                (tm.center, [r.cos(), r.sin()], [-r.sin(), r.cos()], tm.size[0].max(30.0), tm.size[2].clamp(14.0, 110.0), tm.name)
            }
            None => (xz_add(tw2, [1.0, 0.0], -260.0), [0.0, 1.0], [1.0, 0.0], 220.0, 40.0, "MAIN TERMINAL"),
        };
        // apron side faces the runway; landside is the opposite face
        let to_rw = [rw_center[0] - term_c[0], rw_center[1] - term_c[1]];
        let side = if to_rw[0] * term_n[0] + to_rw[1] * term_n[1] >= 0.0 { 1.0 } else { -1.0 };
        let term_land = [-term_n[0] * side, -term_n[1] * side];
        // gate nearest to the terminal
        let mut best: Option<(f32, [f32; 2], f32)> = None;
        let mut gate_count = 0;
        for g in ap.gate_nodes() {
            gate_count += 1;
            let d = (g.pos[0] - term_c[0]).powi(2) + (g.pos[1] - term_c[1]).powi(2);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, g.pos, g.heading_deg));
            }
        }
        let (gate, gate_fwd) = match best {
            Some((_, p, h)) => (p, hdg_fwd(h)),
            None => (xz_add(term_c, term_land, -(term_depth * 0.5 + 55.0)), [-term_land[0], -term_land[1]]),
        };
        let apt = [(tw2[0] + term_c[0] + rw_center[0]) / 3.0, (tw2[1] + term_c[1] + rw_center[1]) / 3.0];
        Stage {
            icao: ap.icao,
            tw: t.pos,
            cab_y: t.cab_height_m,
            cab_r: t.cab_radius_m.max(4.8),
            apt,
            term_c,
            term_u,
            term_land,
            term_len,
            term_depth,
            term_name,
            gate,
            gate_fwd,
            gate_count,
            rw_a,
            rw_dir,
            rw_perp,
            rw_len,
            rw_hdg,
        }
    }
}

// ----------------------------------------------------------------- ambient props ----

#[derive(Debug, Clone)]
pub struct PropAircraft {
    pub pos: V3,
    pub hdg: f32,
    pub pitch: f32,
    pub bank: f32,
    pub gear_down: bool,
    pub heavy: bool,
    pub seed: u32,
    pub rollout: bool,
}

#[derive(Debug, Clone)]
pub struct PropVehicle {
    pub model: &'static str,
    pub pos: V3,
    pub hdg: f32,
    pub paint: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct PropPerson {
    pub pos: V3,
    pub hdg: f32,
    pub shirt: [f32; 3],
    pub bob: f32,
    pub carrying: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CutsceneProps {
    pub aircraft: Vec<PropAircraft>,
    pub vehicles: Vec<PropVehicle>,
    pub crew: Vec<PropPerson>,
}

/// Arrival that flares and lands on the shot's runway; touches down at `t_td` nominal seconds.
fn landing_plane(st: &Stage, tt: f32, t_td: f32) -> PropAircraft {
    let v = 68.0;
    let dt = tt - t_td;
    let touch_s = 380.0_f32.min(st.rw_len * 0.2);
    let (s, alt, pitch, rollout) = if dt < 0.0 {
        let x = -dt * v;
        let flare = 0.35 + 0.65 * (x / 220.0).min(1.0);
        (touch_s - x, x * 0.0524 * flare, if x < 220.0 { 4.2 } else { 2.6 }, false)
    } else {
        let tb = dt.min(15.6);
        let s = touch_s + v * tb - 1.6 * tb * tb + (dt - tb) * 18.0;
        (s, 0.0, -0.4 * (1.0 - (dt / 2.0).min(1.0)), true)
    };
    PropAircraft {
        pos: [st.rw_a[0] + st.rw_dir[0] * s, alt, st.rw_a[1] + st.rw_dir[1] * s],
        hdg: st.rw_hdg,
        pitch,
        bank: if rollout { 0.0 } else { (tt * 0.8).sin() * 1.2 },
        gear_down: true,
        heavy: false,
        seed: 3,
        rollout,
    }
}

/// Departure that rolls and climbs out during the opening shots.
fn departing_plane(st: &Stage, tt: f32) -> PropAircraft {
    let a = 3.0;
    let v_rot = 74.0;
    let t_rot = v_rot / a;
    let start_s = st.rw_len * 0.10;
    let (s, alt, pitch, gear) = if tt < t_rot {
        (start_s + 0.5 * a * tt * tt, 0.0, 0.0, true)
    } else {
        let dt = tt - t_rot;
        let s = start_s + 0.5 * a * t_rot * t_rot + v_rot * dt + 1.2 * dt * dt;
        let alt = (dt * dt * 1.6).min(dt * 9.0);
        (s, alt, (dt * 6.0).min(11.0), alt < 16.0)
    };
    PropAircraft {
        pos: [st.rw_a[0] + st.rw_dir[0] * s, alt, st.rw_a[1] + st.rw_dir[1] * s],
        hdg: st.rw_hdg,
        pitch,
        bank: 0.0,
        gear_down: gear,
        heavy: true,
        seed: 29,
        rollout: false,
    }
}

/// Kerbside traffic streaming along the landside face of the main terminal.
fn kerb_traffic(st: &Stage, tt: f32, props: &mut CutsceneProps) {
    const MODELS: [&str; 8] = ["car_taxi", "car_sedan", "bus_city", "car_suv", "car_hatch", "car_taxi", "car_sedan", "car_suv"];
    const PAINT: [[f32; 3]; 8] = [
        [0.95, 0.74, 0.08],
        [0.10, 0.10, 0.12],
        [0.12, 0.38, 0.74],
        [0.85, 0.85, 0.88],
        [0.62, 0.12, 0.12],
        [0.95, 0.74, 0.08],
        [0.20, 0.30, 0.55],
        [0.30, 0.32, 0.34],
    ];
    let span = st.term_len + 260.0;
    for i in 0..MODELS.len() {
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let lane = st.term_depth * 0.5 + 15.0 + (i % 4) as f32 * 3.6;
        let speed = 7.0 + (i as f32 * 1.7) % 5.0;
        let s = ((i as f32 * 61.0 + dir * speed * tt + 4000.0) % span) - span * 0.5;
        let c = xz_add(xz_add(st.term_c, st.term_u, s), st.term_land, lane);
        let hdg = hdg_of([st.term_u[0] * dir, st.term_u[1] * dir]);
        props.vehicles.push(PropVehicle { model: MODELS[i], pos: p3(c, 0.0), hdg, paint: PAINT[i] });
    }
}

/// Ramp crew, a bag tractor train and a few wavers around the gate.
fn apron_crew(st: &Stage, tt: f32, wave: bool, props: &mut CutsceneProps) {
    let g = st.gate;
    let f = st.gate_fwd;
    let r = [-f[1], f[0]];
    let spots = [(14.0, 6.0), (6.0, -8.0), (-4.0, 10.0), (20.0, -4.0), (30.0, 12.0)];
    let shirts = [[1.0, 0.55, 0.05], [0.95, 0.85, 0.10], [0.95, 0.40, 0.10], [0.92, 0.90, 0.20], [1.0, 0.6, 0.1]];
    for (i, &(along, side)) in spots.iter().enumerate() {
        let w = (tt * 1.4 + i as f32 * 1.1).sin();
        let p = xz_add(xz_add(g, f, along + w * 0.6), r, side);
        props.crew.push(PropPerson {
            pos: p3(p, 0.0),
            hdg: hdg_of([-f[0] * 0.8 + r[0] * 0.2, -f[1] * 0.8 + r[1] * 0.2]) + if wave { 180.0 } else { 0.0 },
            shirt: shirts[i % shirts.len()],
            bob: if wave { w.abs() * 0.25 } else { 0.0 },
            carrying: !wave && i == 2,
        });
    }
    // bag train rolling along the stand lead-in
    let lane = ((tt * 4.2) % 120.0) - 60.0;
    let tractor = xz_add(xz_add(g, f, 38.0), r, lane);
    let hdg = hdg_of(r);
    props.vehicles.push(PropVehicle { model: "bag_tractor", pos: p3(tractor, 0.0), hdg, paint: [0.9, 0.9, 0.92] });
    for c in 1..=2 {
        let p = xz_add(tractor, r, -4.6 * c as f32);
        props.vehicles.push(PropVehicle { model: "bag_cart", pos: p3(p, 0.0), hdg, paint: [0.8, 0.8, 0.85] });
    }
}

// ------------------------------------------------------------------ shuttle / ending ----

const SHUTTLE_VAN_T0: f32 = 6.5;
const SHUTTLE_VAN_T1: f32 = 20.5;
const SHUTTLE_OVERHEAD_T: f32 = 12.5;
const ENTRY_RUNWAY_SHOT: usize = 3;
const ENDING_PASS_T: f32 = 20.5;
const FORMATION_SPEED: f32 = 90.0;

fn van_pose_at(from_t: &crate::data::airports::TowerDef, to_t: &crate::data::airports::TowerDef, tt: f32) -> (V3, f32) {
    let p0 = [from_t.pos[0], 0.0, from_t.pos[2] + from_t.cab_radius_m + 5.5];
    let p2 = [to_t.pos[0], 0.0, to_t.pos[2] + to_t.cab_radius_m + 5.5];
    let dx = p2[0] - p0[0];
    let dz = p2[2] - p0[2];
    let len = (dx * dx + dz * dz).sqrt().max(1.0);
    let nx = -dz / len;
    let nz = dx / len;
    let arc_offset = 48.0_f32.min(len * 0.25);
    let p1 = [0.5 * (p0[0] + p2[0]) + nx * arc_offset, 0.0, 0.5 * (p0[2] + p2[2]) + nz * arc_offset];
    let k = smootherstep((tt - SHUTTLE_VAN_T0) / (SHUTTLE_VAN_T1 - SHUTTLE_VAN_T0));
    let pos = quad_bezier3(p0, p1, p2, k);
    let next = quad_bezier3(p0, p1, p2, (k + 0.015).min(1.0));
    let prev = quad_bezier3(p0, p1, p2, (k - 0.015).max(0.0));
    let tx = next[0] - prev[0];
    let tz = next[2] - prev[2];
    let hdg = if tx * tx + tz * tz > 0.0001 { tx.atan2(-tz).to_degrees() } else { dx.atan2(-dz).to_degrees() };
    (pos, hdg)
}

/// Heritage three-ship: straight, constant-speed pass 105 m east of the tower, abeam at `ENDING_PASS_T`.
fn formation_at(t: &crate::data::airports::TowerDef, tt: f32) -> Vec<(V3, f32, f32)> {
    let d = {
        let l = (0.07f32 * 0.07 + 1.0).sqrt();
        [-0.07 / l, -1.0 / l]
    };
    let hdg = hdg_of(d);
    let r = hdg_rgt(hdg);
    let s = (tt - ENDING_PASS_T) * FORMATION_SPEED;
    let alt = (t.cab_height_m + 24.0 + (tt - ENDING_PASS_T) * 1.1).max(22.0);
    let lead = [t.pos[0] + r[0] * 105.0 + d[0] * s, alt, t.pos[2] + r[1] * 105.0 + d[1] * s];
    let bank = (tt * 0.7).sin() * 10.0;
    let breathe = (tt * 1.3).sin() * 1.5;
    let wing = |side: f32| -> V3 {
        [
            lead[0] + r[0] * (27.0 + breathe) * side - d[0] * 22.0,
            lead[1] - 3.2 + (tt * 1.1 + side).sin() * 0.6,
            lead[2] + r[1] * (27.0 + breathe) * side - d[1] * 22.0,
        ]
    };
    vec![(lead, hdg, bank), (wing(-1.0), hdg, bank * 0.85), (wing(1.0), hdg, bank * 0.85)]
}

fn lead_of(c: &Ctx, tt: f32) -> (V3, f32) {
    let f = formation_at(c.t, tt);
    (f[0].0, f[0].1)
}

// ------------------------------------------------------------------ info lines ----

fn info_lines(c: &Ctx, info: &[Info]) -> Vec<String> {
    let ap = c.ap;
    let mut out = Vec::new();
    for i in info {
        match i {
            Info::Airport => out.push(format!("{} / {}   {}, {}", ap.icao, ap.iata, ap.city, ap.country)),
            Info::Field => out.push(format!(
                "ELEV {} ft ({:.0} m)   LAT {:.2}\u{b0}{}   {} RWY   {} TWR",
                ap.elevation_ft,
                ap.elevation_ft as f32 * 0.3048,
                ap.latitude_deg.abs(),
                if ap.latitude_deg >= 0.0 { "N" } else { "S" },
                ap.runways.len(),
                ap.towers.len()
            )),
            Info::Runways => {
                let list: Vec<String> = ap
                    .runways
                    .iter()
                    .take(3)
                    .map(|r| format!("{}/{} {} m", r.designator_a, r.designator_b, r.length_m as i32))
                    .collect();
                if list.is_empty() {
                    out.push("NO PUBLISHED RUNWAYS".to_string());
                } else {
                    out.push(format!("RWY {}", list.join("   ")));
                }
            }
            Info::Conditions => {
                let e = c.env;
                if !e.local_time.is_empty() {
                    out.push(format!(
                        "LOCAL {}   {}   WIND {:03}/{} KT   VIS {} m   ATIS {}",
                        e.local_time,
                        e.weather.to_uppercase(),
                        e.wind_dir.rem_euclid(360),
                        e.wind_kts,
                        e.vis_m,
                        e.atis
                    ));
                }
            }
            Info::Tower => out.push(format!("{}   CAB {:.0} m AGL   RADIUS {:.1} m", c.t.name, c.t.cab_height_m, c.t.cab_radius_m)),
            Info::Terminal => out.push(format!("{}   {:.0} m CONCOURSE   {} TERMINALS", c.st.term_name, c.st.term_len, ap.terminals.len())),
            Info::Gates => out.push(format!("{} STANDS ON FIELD   {} TAXI NODES", c.st.gate_count, ap.taxi_nodes.len())),
        }
    }
    out
}

// ------------------------------------------------------------------ shot tables ----

macro_rules! shot {
    ($tag:expr, $dur:expr, $cut:expr, $cam:expr, $text:expr, $info:expr, shake: $shake:expr, shimmer: $shim:expr, door: $door:expr, title: $title:expr, end: $end:expr) => {
        ShotDef {
            tag: $tag,
            dur: $dur,
            cut: $cut,
            cam: $cam,
            text: $text,
            info: $info,
            shake: $shake,
            shimmer: $shim,
            door: $door,
            title_card: $title,
            end_card: $end,
        }
    };
}

const D0: [f32; 3] = [0.0, 0.0, 1.0];

const ENTRY_SHOTS: &[ShotDef] = &[
    shot!("AERIAL ESTABLISHING ORBIT \u{2022} 35MM", 5.5, Cut::Dip, entry_aerial,
        |c| (format!("{} ({})", c.ap.name.to_uppercase(), c.ap.icao), format!("{}, {} \u{2014} {}", c.ap.city, c.ap.country, c.ap.famous_for)),
        &[Info::Airport, Info::Field, Info::Conditions], shake: 0.25, shimmer: 0.0, door: D0, title: true, end: false),
    shot!("LANDSIDE CRANE PASS \u{2022} 40MM", 4.0, Cut::Dip, entry_landside,
        |c| ("LANDSIDE \u{2014} TERMINAL FORECOURT".to_string(), format!("Kerbside traffic streams past {} as the next bank builds.", c.st.term_name)),
        &[Info::Terminal], shake: 0.35, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("APRON TRACKING SHOT \u{2022} 32MM", 4.5, Cut::Dip, entry_apron,
        |_| ("APRON \u{2014} GATE ROW".to_string(), "Ground crews turn the aircraft while bag trains roll along the stand lead-ins.".to_string()),
        &[Info::Gates], shake: 0.45, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("RUNWAY LONG LENS \u{2022} 400MM", 5.0, Cut::Dip, entry_runway,
        |c| (format!("RUNWAY {} \u{2014} TOUCHDOWN ZONE", c.ap.runways.first().map(|r| r.designator_a).unwrap_or("--")),
             "Heat haze boils off the concrete as an arrival flares and settles onto the numbers.".to_string()),
        &[Info::Runways, Info::Conditions], shake: 0.55, shimmer: 0.8, door: D0, title: false, end: false),
    shot!("TOWER BASE LOOK-UP \u{2022} 18MM", 3.5, Cut::Dip, entry_base,
        |c| (c.t.name.to_uppercase(), format!("{:.0} m of concrete shaft separate the apron from the glass cab.", c.t.cab_height_m)),
        &[Info::Tower], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("SHAFT HELIX CRANE \u{2022} 50MM", 4.0, Cut::Hard, entry_helix,
        |_| ("THE ASCENT".to_string(), "Past perimeter louvers and radar housings, up to the 360\u{b0} cab.".to_string()),
        &[], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CAB GLASS RACK FOCUS \u{2022} 85\u{2192}35MM", 3.5, Cut::Hard, entry_glass,
        |_| ("THE CAB".to_string(), "Controllers already on position behind the glass \u{2014} the watch never stops.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("ELEVATOR DOOR REVEAL \u{2022} 24MM", 4.5, Cut::Dip, entry_elevator,
        |_| ("CONTROL TOWER CAB \u{2014} SHIFT CHANGE".to_string(), "Elevator doors open. Watch Supervisor & controllers waiting on position.".to_string()),
        &[Info::Conditions], shake: 0.45, shimmer: 0.0, door: [0.0, 1.0, 0.35], title: false, end: false),
    shot!("OVER-THE-SHOULDER HANDOFF \u{2022} 45MM", 4.5, Cut::Dip, entry_handoff,
        |c| (format!("{} TOWER \u{2014} POSITION ACTIVE", c.ap.icao), "Shift briefed. STARS+ workstation online \u{2014} you have the tower.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: [1.0, 1.0, 1.0], title: false, end: false),
    shot!("STEADICAM INTO POSITION \u{2022} 55MM", 3.0, Cut::Hard, entry_glide,
        |c| (format!("{} \u{2014} {}", c.ap.icao, c.ap.name.to_uppercase()), "Cleared in. Good luck, controller.".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: [1.0, 0.0, 1.0], title: true, end: false),
];

const SHUTTLE_SHOTS: &[ShotDef] = &[
    shot!("DEPARTURE DESCENT \u{2022} 48MM", 3.5, Cut::Hard, shuttle_descent,
        |c| (format!("AIRSIDE SHUTTLE DISPATCH \u{2014} {}", c.ap.icao), format!("Descending {} to board the waiting airside crew van.", c.tw0.name)),
        &[Info::Tower], shake: 0.25, shimmer: 0.0, door: D0, title: true, end: false),
    shot!("VAN BOARDING ORBIT \u{2022} 35MM", 3.0, Cut::Dip, shuttle_boarding,
        |c| ("CREW VAN \u{2014} BOARDING".to_string(), format!("Badge check at the gate, then out across the ramp toward {}.", c.tw1.name)),
        &[Info::Conditions], shake: 0.35, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("APRON LOW CHASE \u{2022} 40MM", 4.5, Cut::Dip, shuttle_chase,
        |c| (format!("APRON TRANSFER \u{2192} {}", c.tw1.name.to_uppercase()), format!("Crossing active apron service lanes toward {}.", c.tw1.name)),
        &[Info::Gates], shake: 0.5, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("HEAVY OVERHEAD PASS \u{2022} 24MM", 3.0, Cut::Dip, shuttle_overhead,
        |_| ("HEAVY OVERHEAD".to_string(), "A widebody thunders low over the service road \u{2014} windows rattle.".to_string()),
        &[Info::Runways], shake: 0.6, shimmer: 0.3, door: D0, title: false, end: false),
    shot!("WINDSHIELD POV \u{2022} 64MM", 3.5, Cut::Dip, shuttle_windshield,
        |_| ("CLEAR OF ACTIVE TAXIWAYS".to_string(), "Rolling beneath the approach path toward the destination tower base.".to_string()),
        &[], shake: 0.4, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("FRONT BUMPER TRACK \u{2022} 28MM", 3.0, Cut::Dip, shuttle_front_track,
        |_| ("FINAL APPROACH TO THE BASE".to_string(), "Tyres hum on wet concrete; the shaft fills the windscreen.".to_string()),
        &[], shake: 0.5, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("DESTINATION ASCENSION \u{2022} 52MM", 3.5, Cut::Dip, shuttle_ascent,
        |c| (format!("ARRIVING \u{2014} {}", c.tw1.name.to_uppercase()), format!("Express lift ascending {:.0} m to assume tower control.", c.tw1.cab_height_m)),
        &[], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
];

const ENDING_SHOTS: &[ShotDef] = &[
    shot!("HERITAGE FORMATION INBOUND \u{2022} 600MM", 4.5, Cut::Dip, ending_inbound,
        |_| ("CHIEF AIR TRAFFIC CONTROLLER".to_string(), "Three-ship formation inbound along the final corridor in your honor.".to_string()),
        &[Info::Airport, Info::Conditions], shake: 0.55, shimmer: 0.9, door: D0, title: true, end: false),
    shot!("RUNWAY-LEVEL HEAD-ON \u{2022} 24MM", 5.5, Cut::Dip, ending_headon,
        |_| ("LOW PASS".to_string(), "Tower, Heritage flight \u{2014} the whole ramp feels this one.".to_string()),
        &[], shake: 0.5, shimmer: 0.2, door: D0, title: false, end: false),
    shot!("WINGMAN AIR-TO-AIR \u{2022} 50MM", 4.5, Cut::Dip, ending_wingman,
        |_| ("GRAND FINALE FLYOVER".to_string(), "Lead One: 'Tower, thank you for keeping every soul safe. Wings level!'".to_string()),
        &[], shake: 0.4, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("HIGH REAR CHASE \u{2022} 35MM", 3.5, Cut::Dip, ending_rear_chase,
        |c| (format!("{} \u{2014} FROM ABOVE", c.ap.icao), "Three ships, one heading \u{2014} the airport laid out beneath them.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CONTROL CAB WIDE \u{2022} 24MM", 3.0, Cut::Dip, ending_cab_wide,
        |c| (format!("{} \u{2014} MISSION ACCOMPLISHED", c.ap.icao), "The watch team gathers at the glass as the jets thunder past the cab.".to_string()),
        &[Info::Tower], shake: 0.35, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CAB SALUTE CLOSE-UP \u{2022} 85MM", 2.5, Cut::Hard, ending_salute,
        |c| (c.tower.colleagues.first().map(|x| x.name.to_uppercase()).unwrap_or_else(|| "WATCH TEAM".to_string()),
             "A silent salute as the formation rolls abeam.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("RAMP CREWS LOOK UP \u{2022} 35MM", 3.0, Cut::Dip, ending_ramp,
        |_| ("RAMP SALUTE".to_string(), "Headsets off and hands raised \u{2014} the apron stops for a moment.".to_string()),
        &[Info::Gates], shake: 0.4, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("FORMATION RECEDING \u{2022} 800MM", 4.0, Cut::Dip, ending_recede,
        |_| ("WINGS LEVEL".to_string(), "Afterburners flare to gold as the heritage flight climbs into the haze.".to_string()),
        &[Info::Runways], shake: 0.5, shimmer: 1.0, door: D0, title: false, end: false),
    shot!("HORIZON PULL-BACK ORBIT \u{2022} 28MM", 6.0, Cut::Dip, ending_pullback,
        |c| (format!("{} \u{2014} ALL 28 GLOBAL AIRPORTS UNLOCKED", c.ap.icao), "From Arctic Pajala to Atlanta's five runways \u{2014} the skies are yours.".to_string()),
        &[], shake: 0.15, shimmer: 0.0, door: D0, title: false, end: true),
];

// ------------------------------------------------------------------ entry cameras ----

fn pose(pos: V3, look: V3, fov: f32, roll: f32) -> CamPose {
    CamPose { pos, look, fov, roll }
}

fn entry_aerial(c: &Ctx) -> CamPose {
    let st = c.st;
    let ang = lerp(0.5, 2.3, c.ks);
    let rad = lerp(760.0, 430.0, c.ks);
    let h = lerp(320.0, 150.0, c.ks);
    let pos = [st.apt[0] + ang.sin() * rad, h, st.apt[1] - ang.cos() * rad];
    let focus = [lerp(st.apt[0], st.tw[0], 0.4), lerp(20.0, st.cab_y * 0.5, c.ks), lerp(st.apt[1], st.tw[2], 0.4)];
    pose(pos, focus, lerp(56.0, 40.0, c.ks), (c.k * std::f32::consts::PI).sin() * -3.4)
}

fn entry_landside(c: &Ctx) -> CamPose {
    let st = c.st;
    let along = lerp(-0.5, 0.5, c.ks) * st.term_len.min(420.0);
    let mut stand = st.term_depth * 0.5 + lerp(150.0, 100.0, c.ks);
    // push out until the camera line is clear of surveyed walls
    for extra in [0.0_f32, 30.0, 60.0, 100.0] {
        let p = xz_add(xz_add(st.term_c, st.term_u, along), st.term_land, stand + extra);
        if st.clear(p, 18.0) {
            stand += extra;
            break;
        }
    }
    let base = xz_add(xz_add(st.term_c, st.term_u, along), st.term_land, stand);
    let y = lerp(60.0, 20.0, c.ks);
    let aim = xz_add(xz_add(st.term_c, st.term_u, along + 90.0), st.term_land, st.term_depth * 0.35);
    pose(p3(base, y), p3(aim, lerp(8.0, 7.0, c.ks)), lerp(32.0, 42.0, c.ks), lerp(2.5, -1.0, c.ks))
}

fn entry_apron(c: &Ctx) -> CamPose {
    let st = c.st;
    let f = st.gate_fwd;
    let u = [-f[1], f[0]];
    let run = lerp(-95.0, 95.0, c.k);
    // stand off from the gate on whichever side is free of surveyed buildings
    let mut stand = 78.0;
    'search: for &d in &[78.0_f32, 55.0, 110.0, -78.0, -55.0, 140.0] {
        for &r in &[-95.0_f32, 0.0, 95.0] {
            if !st.clear(xz_add(xz_add(st.gate, f, d), u, r), 20.0) {
                continue 'search;
            }
        }
        stand = d;
        break;
    }
    let pos = xz_add(xz_add(st.gate, f, stand), u, run);
    let aim = xz_add(xz_add(st.gate, f, -14.0), u, run * 0.45 + 30.0);
    pose(p3(pos, lerp(2.6, 4.2, c.ks)), p3(aim, 5.2), lerp(34.0, 40.0, c.ks), (c.k * std::f32::consts::TAU).sin() * 0.8)
}

fn entry_runway(c: &Ctx) -> CamPose {
    let st = c.st;
    let (s0, d0) = shot_window(ENTRY_SHOTS, ENTRY_RUNWAY_SHOT);
    let t_td = s0 + d0 * 0.60;
    let touch_s = 380.0_f32.min(st.rw_len * 0.2);
    let cam_s = touch_s + 110.0;
    let base = xz_add(xz_add(st.rw_a, st.rw_dir, cam_s), st.rw_perp, 150.0);
    let pos = p3(base, 2.3);
    // lag the tracking slightly so the aircraft drifts through frame like a real long lens operator
    let plane = landing_plane(st, c.tt - 0.12, t_td);
    let look = [plane.pos[0], plane.pos[1] + 3.0, plane.pos[2]];
    // rack: start wide-ish, then compress on the flare
    let fov = lerp(15.0, 8.0, smootherstep((c.k / 0.7).min(1.0)));
    pose(pos, look, fov, 0.0)
}

fn entry_base(c: &Ctx) -> CamPose {
    let st = c.st;
    let toward = v_norm([st.apt[0] - st.tw[0], 0.0, st.apt[1] - st.tw[2]]);
    let base_ang = toward[0].atan2(toward[2]);
    let r0 = (st.cab_r * 4.5).max(58.0);
    // pick the first approach direction/radius with a clear line-in (no building right in front of the lens)
    let mut best = (base_ang, r0);
    'search: for &r in &[r0, r0 + 14.0, r0 + 30.0] {
        for &da in &[0.0_f32, 0.7, -0.7, 1.4, -1.4, 2.1, -2.1, 3.1] {
            let a = base_ang + da;
            let p = [st.tw[0] + a.sin() * r, st.tw[2] + a.cos() * r];
            if st.clear(p, 24.0) {
                best = (a, r);
                break 'search;
            }
        }
    }
    let r = best.1 - lerp(0.0, 8.0, c.ks);
    let pos = [st.tw[0] + best.0.sin() * r, lerp(10.0, 18.0, c.ks), st.tw[2] + best.0.cos() * r];
    let look = [st.tw[0], lerp(st.cab_y * 0.12, st.cab_y + 3.0, c.ks), st.tw[2]];
    pose(pos, look, lerp(70.0, 54.0, c.ks), lerp(-4.0, 0.0, c.ks))
}

fn entry_helix(c: &Ctx) -> CamPose {
    let st = c.st;
    let ang = lerp(0.6, 2.6, c.ks);
    let cr = (st.cab_r * 3.1).max(22.0);
    let pos = [st.tw[0] + ang.sin() * cr, lerp(st.cab_y * 0.1, st.cab_y + 2.8, c.ks), st.tw[2] - ang.cos() * cr];
    let look = [st.tw[0], lerp(st.cab_y * 0.5, st.cab_y + 1.8, c.ks), st.tw[2]];
    pose(pos, look, lerp(50.0, 38.0, c.ks), lerp(4.5, 0.0, c.ks))
}

fn entry_glass(c: &Ctx) -> CamPose {
    let st = c.st;
    let ang = lerp(2.6, 4.0, c.ks);
    let cr = st.cab_r * lerp(3.8, 2.6, c.ks);
    let pos = [st.tw[0] + ang.sin() * cr, st.cab_y + lerp(2.6, 1.7, c.ks), st.tw[2] - ang.cos() * cr];
    let look = [st.tw[0], st.cab_y + 1.5, st.tw[2]];
    // rack-focus feel: long lens compresses to a normal lens as focus pulls onto the glass
    pose(pos, look, lerp(24.0, 52.0, c.ks), lerp(-1.5, 1.0, c.ks))
}

fn entry_elevator(c: &Ctx) -> CamPose {
    let st = c.st;
    let bob = (c.k * std::f32::consts::PI * 5.0).sin() * 0.02;
    let z = lerp(st.cab_r * 0.30, 0.35, c.ks);
    let pos = [st.tw[0], st.cab_y + 1.68 + bob, st.tw[2] + z];
    // start looking back at the doors, then whip round across the watch team to the panorama
    let e = smootherstep(((c.k - 0.30) / 0.70).clamp(0.0, 1.0));
    let a = lerp(std::f32::consts::PI, std::f32::consts::TAU, e);
    let look = [pos[0] + a.sin() * 30.0, st.cab_y + lerp(1.55, 1.25, e), pos[2] - a.cos() * 30.0];
    pose(pos, look, lerp(40.0, 54.0, c.ks), (e * std::f32::consts::PI).sin() * 1.4)
}

fn handoff_pose(c: &Ctx, ks: f32) -> CamPose {
    let st = c.st;
    let ply = c.tower.player_local_pos;
    let yaw = c.tower.default_yaw_deg.to_radians();
    let f = [yaw.sin(), -yaw.cos()];
    let r = [yaw.cos(), yaw.sin()];
    let back = lerp(-1.9, -0.4, ks);
    let side = lerp(-0.85, -0.3, ks);
    let pos = [
        st.tw[0] + ply[0] + f[0] * back + r[0] * side,
        st.cab_y + lerp(1.95, 1.72, ks),
        st.tw[2] + ply[2] + f[1] * back + r[1] * side,
    ];
    let look = [st.tw[0] + ply[0] + f[0] * 4.0, st.cab_y + lerp(1.0, 1.2, ks), st.tw[2] + ply[2] + f[1] * 4.0];
    pose(pos, look, lerp(48.0, 58.0, ks), 0.0)
}

fn entry_handoff(c: &Ctx) -> CamPose {
    handoff_pose(c, c.ks)
}

fn entry_glide(c: &Ctx) -> CamPose {
    let st = c.st;
    let from = handoff_pose(c, 1.0);
    let target = [st.tw[0] + c.tower.player_local_pos[0], st.cab_y + 1.68, st.tw[2] + c.tower.player_local_pos[2]];
    let yaw = c.tower.yaw_deg.to_radians();
    let pit = c.tower.pitch_deg.to_radians();
    let final_look = [target[0] + yaw.sin() * pit.cos() * 100.0, target[1] + pit.sin() * 100.0, target[2] - yaw.cos() * pit.cos() * 100.0];
    pose(lerp3(from.pos, target, c.ks), lerp3(from.look, final_look, c.ks), lerp(from.fov, 62.0, c.ks), 0.0)
}

// ---------------------------------------------------------------- shuttle cameras ----

fn van_frame(c: &Ctx) -> (V3, [f32; 2], [f32; 2]) {
    let (vp, vh) = van_pose_at(c.tw0, c.tw1, c.tt);
    (vp, hdg_fwd(vh), hdg_rgt(vh))
}

fn shuttle_descent(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c);
    let (from_t, k) = (c.tw0, c.ks);
    let start = [from_t.pos[0] + from_t.cab_radius_m * 1.4, from_t.cab_height_m + 3.0, from_t.pos[2] + from_t.cab_radius_m * 1.6];
    let end = [vp[0] + vr[0] * 9.5 - vf[0] * 7.0, 4.6, vp[2] + vr[1] * 9.5 - vf[1] * 7.0];
    let look = lerp3(
        [from_t.pos[0], from_t.cab_height_m * 0.72, from_t.pos[2]],
        [vp[0] + vf[0] * 6.0, 1.5, vp[2] + vf[1] * 6.0],
        k,
    );
    pose(lerp3(start, end, k), look, lerp(48.0, 40.0, k), lerp(2.2, -1.5, k))
}

fn shuttle_boarding(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c);
    let a = lerp(-0.7, 1.6, c.ks);
    let r = lerp(10.5, 7.5, c.ks);
    let dx = vr[0] * a.sin() + vf[0] * a.cos();
    let dz = vr[1] * a.sin() + vf[1] * a.cos();
    let pos = [vp[0] + dx * r, lerp(1.3, 2.5, c.ks), vp[2] + dz * r];
    let look = [vp[0] + vf[0] * 0.5, 1.5, vp[2] + vf[1] * 0.5];
    pose(pos, look, lerp(34.0, 44.0, c.ks), lerp(-2.0, 1.5, c.ks))
}

fn shuttle_chase(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c);
    let k = c.ks;
    let bounce = (c.tt * 9.0).sin() * 0.05;
    let side = lerp(6.8, -5.2, k);
    let pos = [vp[0] - vf[0] * 11.5 + vr[0] * side, 2.55 + bounce, vp[2] - vf[1] * 11.5 + vr[1] * side];
    let look = lerp3(
        [vp[0] + vf[0] * 14.0, 1.8, vp[2] + vf[1] * 14.0],
        [c.tw1.pos[0], 14.0, c.tw1.pos[2]],
        k * 0.55,
    );
    pose(pos, look, lerp(40.0, 46.0, k), -3.8 * (1.0 - k * 0.6))
}

fn shuttle_overhead(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c);
    let st = c.st;
    let hdg = st.rw_hdg;
    let dir = hdg_fwd(hdg);
    let dt = c.tt - SHUTTLE_OVERHEAD_T;
    let (op, _) = van_pose_at(c.tw0, c.tw1, SHUTTLE_OVERHEAD_T);
    let plane = [op[0] + dir[0] * dt * 62.0, 46.0 + (dt * 0.4).max(-2.0), op[2] + dir[1] * dt * 62.0];
    // camera rides alongside the van, offset from the flight line so we never look straight up
    let pos = [vp[0] + vr[0] * 20.0 - vf[0] * 6.0, 1.2, vp[2] + vr[1] * 20.0 - vf[1] * 6.0];
    pose(pos, plane, lerp(34.0, 52.0, c.ks), lerp(4.0, -2.0, c.ks))
}

fn shuttle_windshield(c: &Ctx) -> CamPose {
    let (vp, vf, _) = van_frame(c);
    let k = c.ks;
    let bounce = (c.tt * 12.0).sin() * 0.035;
    let pos = [vp[0] + vf[0] * 1.4, 2.15 + bounce, vp[2] + vf[1] * 1.4];
    let look = [c.tw1.pos[0], lerp(10.0, c.tw1.cab_height_m * 0.85, k), c.tw1.pos[2]];
    pose(pos, look, lerp(64.0, 56.0, k), (k * std::f32::consts::PI).sin() * 1.8)
}

fn shuttle_front_track(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c);
    let k = c.ks;
    let pos = [vp[0] + vf[0] * 9.5 + vr[0] * lerp(3.0, -2.2, k), 0.7, vp[2] + vf[1] * 9.5 + vr[1] * lerp(3.0, -2.2, k)];
    let look = [vp[0] + vf[0] * 0.5, 1.5, vp[2] + vf[1] * 0.5];
    pose(pos, look, lerp(28.0, 38.0, k), lerp(-2.5, 2.5, k))
}

fn shuttle_ascent(c: &Ctx) -> CamPose {
    let to_t = c.tw1;
    let k = c.ks;
    let ang = lerp(0.55, -0.35, k);
    let cr = to_t.cab_radius_m.max(4.8) * 1.65;
    let h = lerp(4.2, to_t.cab_height_m + 3.2, k);
    let pos = [to_t.pos[0] + ang.sin() * cr, h, to_t.pos[2] + ang.cos() * cr];
    let look = [to_t.pos[0], lerp(to_t.cab_height_m + 1.0, to_t.cab_height_m * 0.8, k), to_t.pos[2]];
    pose(pos, look, lerp(52.0, 62.0, k), lerp(-2.5, 0.0, k))
}

// ----------------------------------------------------------------- ending cameras ----

fn ending_inbound(c: &Ctx) -> CamPose {
    let (lead, _) = lead_of(c, c.tt);
    let pos = [c.st.tw[0] - 110.0, lerp(10.0, 22.0, c.ks), c.st.tw[2] + 215.0];
    pose(pos, lead, lerp(9.0, 13.0, c.ks), -1.5)
}

fn ending_headon(c: &Ctx) -> CamPose {
    let t = c.t;
    let f = formation_at(t, ENDING_PASS_T);
    let d = {
        let h = f[0].1;
        hdg_fwd(h)
    };
    let r = hdg_rgt(f[0].1);
    // camera sits on the flight line, 900 m before the abeam point, a little to the west
    let anchor = [t.pos[0] + r[0] * 105.0, t.pos[2] + r[1] * 105.0];
    let cam = [anchor[0] - d[0] * 900.0 - r[0] * 32.0, anchor[1] - d[1] * 900.0 - r[1] * 32.0];
    let (lead, _) = lead_of(c, c.tt - 0.1);
    pose(p3(cam, 1.8), lead, lerp(26.0, 52.0, c.ks), lerp(-1.5, 1.5, c.ks))
}

fn ending_wingman(c: &Ctx) -> CamPose {
    let (lead, hdg) = lead_of(c, c.tt);
    let f = hdg_fwd(hdg);
    let r = hdg_rgt(hdg);
    let side = lerp(38.0, 46.0, c.ks);
    let pos = [lead[0] + r[0] * side - f[0] * lerp(24.0, 10.0, c.ks), lead[1] + lerp(5.0, 9.0, c.ks), lead[2] + r[1] * side - f[1] * lerp(24.0, 10.0, c.ks)];
    let tower = [c.st.tw[0], c.st.cab_y + 3.0, c.st.tw[2]];
    let look = lerp3(lead, tower, 0.30 + 0.25 * c.ks);
    pose(pos, look, lerp(50.0, 56.0, c.ks), 7.5 * (1.0 - c.ks * 0.4))
}

fn ending_rear_chase(c: &Ctx) -> CamPose {
    let (lead, hdg) = lead_of(c, c.tt);
    let f = hdg_fwd(hdg);
    let r = hdg_rgt(hdg);
    let side = lerp(-34.0, 34.0, c.ks);
    let pos = [lead[0] - f[0] * 135.0 + r[0] * side, lead[1] + lerp(70.0, 48.0, c.ks), lead[2] - f[1] * 135.0 + r[1] * side];
    let look = [lead[0] + f[0] * 10.0, lead[1] - 6.0, lead[2] + f[1] * 10.0];
    pose(pos, look, lerp(42.0, 36.0, c.ks), lerp(-3.0, 3.0, c.ks))
}

fn ending_cab_wide(c: &Ctx) -> CamPose {
    let (lead, _) = lead_of(c, c.tt);
    let pos = [c.st.tw[0], c.st.cab_y + 1.72, c.st.tw[2] - 1.2];
    pose(pos, lead, lerp(58.0, 46.0, c.ks), 0.0)
}

fn ending_salute(c: &Ctx) -> CamPose {
    let st = c.st;
    let n = c.tower.colleagues.len().max(1);
    let col = c.tower.colleagues.get(1 % n);
    let (lx, lz) = col.map(|x| (x.local_pos[0], x.local_pos[2])).unwrap_or((-3.0, -2.0));
    let who = [st.tw[0] + lx, st.cab_y + 1.62, st.tw[2] + lz];
    // camera stands to the colleague's side, slowly pushing in; the roaring jets stay in the glass behind
    let toward = v_norm([-lx, 0.0, -lz]);
    let perp = [-toward[2], 0.0, toward[0]];
    let d = lerp(1.9, 1.35, c.ks);
    let pos = [who[0] + toward[0] * 0.9 + perp[0] * d, st.cab_y + 1.55, who[2] + toward[2] * 0.9 + perp[2] * d];
    pose(pos, who, lerp(30.0, 24.0, c.ks), lerp(1.5, -0.5, c.ks))
}

fn ending_ramp(c: &Ctx) -> CamPose {
    let st = c.st;
    let (lead, _) = lead_of(c, c.tt);
    let g = xz_add(st.gate, st.gate_fwd, 22.0);
    pose(p3(g, 1.3), lead, lerp(44.0, 30.0, c.ks), lerp(-3.0, 0.0, c.ks))
}

fn ending_recede(c: &Ctx) -> CamPose {
    let t = c.t;
    let f = formation_at(t, ENDING_PASS_T);
    let d = hdg_fwd(f[0].1);
    let r = hdg_rgt(f[0].1);
    let anchor = [t.pos[0] + r[0] * 105.0, t.pos[2] + r[1] * 105.0];
    let cam = [anchor[0] - d[0] * 120.0 - r[0] * 60.0, anchor[1] - d[1] * 120.0 - r[1] * 60.0];
    let (lead, _) = lead_of(c, c.tt);
    pose(p3(cam, 2.2), lead, lerp(16.0, 7.0, c.ks), 0.0)
}

fn ending_pullback(c: &Ctx) -> CamPose {
    let st = c.st;
    let ang = lerp(-0.5, 0.95, c.ks);
    let rad = lerp(150.0, 560.0, c.ks);
    let pos = [st.tw[0] + ang.cos() * rad, st.cab_y + lerp(36.0, 190.0, c.ks), st.tw[2] + ang.sin() * rad];
    let look = [st.tw[0], st.cab_y * 0.55, st.tw[2]];
    pose(pos, look, lerp(48.0, 60.0, c.ks), lerp(2.0, 0.0, c.ks))
}

