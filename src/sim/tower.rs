use crate::data::airports::AirportDef;
use serde::{Deserialize, Serialize};

/// Axis-aligned solid footprints in the cab (centre x, centre z, half x, half z) in cab-local metres; mirrors the
/// layout in `push_tower_cab_interior`.
pub fn cab_obstacles(r: f32) -> Vec<[f32; 4]> {
    let s = r / 9.0;
    let mut v = vec![
        // watch commander's double-L desk on the back wall (where the elevator core used to be), chair zone included
        [0.0, cmd_desk_z(r) + 0.68, 1.5, 1.1],
        // supervisor desk and strip island (+ their chairs' zone)
        [-3.3 * s, -0.9 * s + 0.3, 1.4, 0.75],
        [3.3 * s, -0.9 * s + 0.3, 1.1, 0.6],
        // coffee island
        [-r * 0.38 - 0.5, r * 0.34, 1.7, 0.75],
        // briefing podium and utility pillar
        [2.05, r * 0.46 - 1.35, 0.6, 0.5],
        [r * 0.42, r * 0.32, 0.35, 0.35],
        // security (CCTV) desk against the west glass line
        [-r * 0.84, r * 0.19, 0.5, 1.15],
        // stairwell head-house (stair enclosure, door facing the room)
        [stair_pos(r)[0], stair_pos(r)[1], STAIR_HALF[0] + 0.05, STAIR_HALF[1] + 0.05],
    ];
    // equipment racks
    for a_deg in [152.0_f32, 172.0, 218.0, 242.0] {
        let a = a_deg.to_radians();
        v.push([a.sin() * r * 0.86, -a.cos() * r * 0.86, 0.5, 0.5]);
    }
    v
}

/// Cab-local z of the watch commander's desk (centre of its front run; the U opens towards +Z, the commander sits
/// at `cmd_desk_z + 0.95` facing the windows). Mirrors `tower_cmddesk` placement in `push_tower_cab_interior`.
pub fn cmd_desk_z(r: f32) -> f32 {
    3.7 * r / 9.0
}

/// Cab-local floor centre `[x, z]` of the stairwell head-house: a floor-to-ceiling enclosure east of the watch
/// commander's desk with a steel fire door on its -Z face (`tower_stairhouse.glb` + `tower_stair_door.glb`).
pub fn stair_pos(r: f32) -> [f32; 2] {
    let s = r / 9.0;
    [2.9 * s, 5.05 * s]
}
/// Half size `[x, z]` of the head-house (1.6 × 1.4 m); the door opening is 1.0 m wide, centred on the front face.
pub const STAIR_HALF: [f32; 2] = [0.8, 0.7];

/// Balcony: door bearing (degrees from north, 90 = east) and how far the catwalk extends beyond the glazing line.
pub const BALCONY_DOOR_DEG: f32 = 105.0;
pub const BALCONY_OUT_M: f32 = 3.0;
/// Half width of the walkable door corridor (the framed opening is 1.1 m wide).
pub const BALCONY_DOOR_HALF_W: f32 = 0.50;

/// Radius of the sloped cab glazing at floor-to-eye height (matches the pane placement in `push_tower_cab_interior`).
pub fn balcony_glass_r(cab_radius: f32) -> f32 {
    (8.5 + (2.0 - 0.85) * 8.0_f32.to_radians().tan()) * cab_radius / 9.0
}

/// Outer edge (railing line) of the catwalk.
pub fn balcony_outer_r(cab_radius: f32) -> f32 {
    balcony_glass_r(cab_radius) + BALCONY_OUT_M
}

/// Walkable area of the cab: the room, a narrow door corridor through the glass on the east side, and the outer balcony ring.
/// The ring is only reachable through the door: between the room and the glass line only the corridor is walkable.
pub fn balcony_walkable(cab_radius: f32, x: f32, z: f32) -> bool {
    let max_r = (cab_radius - 1.4).max(3.5);
    let r = (x * x + z * z).sqrt();
    if r <= max_r {
        return true;
    }
    let glass = balcony_glass_r(cab_radius);
    let d = BALCONY_DOOR_DEG.to_radians();
    let (dx, dz) = (d.sin(), -d.cos());
    let along = x * dx + z * dz;
    let across = (x * dz - z * dx).abs();
    if r <= glass + 0.60 {
        // door corridor (also the threshold just outside the glass)
        return along > 0.0 && across < BALCONY_DOOR_HALF_W;
    }
    r <= balcony_outer_r(cab_radius) - 0.40
}

/// Slide a blocked step from (px,pz) to (nx,nz) outside the room: on the balcony ring clamp the radius between the
/// glazing threshold and the railing standoff (keeping the tangential motion), in the door corridor clamp the sideways
/// offset to the opening.  The result still has to pass `balcony_walkable`.
pub fn balcony_glide(cab_radius: f32, px: f32, pz: f32, nx: f32, nz: f32) -> (f32, f32) {
    let glass = balcony_glass_r(cab_radius);
    let ring_in = glass + 0.60 + 1e-3;
    let ring_out = balcony_outer_r(cab_radius) - 0.40 - 1e-3;
    let r = (nx * nx + nz * nz).sqrt().max(1e-4);
    let d = BALCONY_DOOR_DEG.to_radians();
    let (dx, dz) = (d.sin(), -d.cos());
    let p_along = px * dx + pz * dz;
    let p_across = px * dz - pz * dx;
    let in_corridor = p_along > 0.0 && p_across.abs() < BALCONY_DOOR_HALF_W && (px * px + pz * pz).sqrt() <= glass + 0.60;
    if r > ring_out {
        return (nx / r * ring_out, nz / r * ring_out);
    }
    if in_corridor || r <= ring_in {
        // keep inside the opening: project the sideways offset back between the jambs
        let along = nx * dx + nz * dz;
        let across = (nx * dz - nz * dx).clamp(-(BALCONY_DOOR_HALF_W - 1e-3), BALCONY_DOOR_HALF_W - 1e-3);
        let (cx, cz) = (dx * along + dz * across, dz * along - dx * across);
        if balcony_walkable(cab_radius, cx, cz) {
            return (cx, cz);
        }
        if !in_corridor {
            return (nx / r * ring_in, nz / r * ring_in);
        }
    }
    (nx, nz)
}

fn in_door_corridor(x: f32, z: f32) -> bool {
    let d = BALCONY_DOOR_DEG.to_radians();
    let (dx, dz) = (d.sin(), -d.cos());
    x * dx + z * dz > 0.0 && (x * dz - z * dx).abs() < 0.62
}

/// Camera drone launched from the tower balcony and flown like a real quadcopter (flight model in `sim::drone`).
#[derive(Debug, Clone, Default)]
pub struct DroneState {
    pub active: bool,
    pub pos: [f32; 3],
    /// Body heading (the mouse turns it at up to 120 deg/s).
    pub yaw_deg: f32,
    /// Camera gimbal pitch (-90 straight down .. +25).
    pub pitch_deg: f32,
    /// Sport mode (Shift): steeper tilt, faster.
    pub boost: bool,
    /// Throttle stick -1..1 (Space / Ctrl).
    pub up: f32,
    /// Right stick: [forward, right] -1..1 (W/S, D/A).
    pub stick: [f32; 2],
    /// Mouse yaw not yet flown.
    pub yaw_cmd: f32,
    pub yaw_rate: f32,
    pub vel: [f32; 3],
    /// Body attitude [pitch forward, roll right] in degrees.
    pub tilt: [f32; 2],
    /// 0..1
    pub battery: f32,
    pub landed: bool,
    pub home: [f32; 3],
    /// `drone::WARN_*` bits for the HUD.
    pub warn: u8,
    /// Distance to the nearest airframe (m).
    pub prox_m: f32,
    /// Camera vibration amount.
    pub shake: f32,
    pub age_s: f32,
    /// Seconds until a replacement drone is ready after a loss.
    pub lost_cd: f32,
    /// Where the last drone came down and how long ago (for debris FX).
    pub crash: Option<([f32; 3], f32)>,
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
    // (only where bays actually stand: bearings -98..+70 deg; the glass strip east of the last bay is open floor)
    let bearing = x.atan2(-z).to_degrees();
    if z < 1.0 && (x * x + z * z).sqrt() > edge_r - 1.25 && (-98.0..70.0).contains(&bearing) && !in_door_corridor(x, z) {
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
    CoffeeMachine,
    OfficeChair,
    AtcComputer,
    Binoculars,
    LightGun,
    WindowBlinds,
    EmergencyAlarm,
    WallClock,
    DonutBox,
    StickyNotes,
    ShuttleCall,
    SecurityPc,
    /// The stairwell door. Opens an (empty, for now) stairwell menu; the stairs lead nowhere yet.
    Stairwell,
}

impl InteractableId {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "coffee" => Some(Self::CoffeeMachine),
            "chair" => Some(Self::OfficeChair),
            "computer" => Some(Self::AtcComputer),
            "binoculars" => Some(Self::Binoculars),
            "light_gun" => Some(Self::LightGun),
            "blinds" => Some(Self::WindowBlinds),
            "alarm" => Some(Self::EmergencyAlarm),
            "clock" => Some(Self::WallClock),
            "donuts" => Some(Self::DonutBox),
            "notes" => Some(Self::StickyNotes),
            "shuttle" => Some(Self::ShuttleCall),
            "security" => Some(Self::SecurityPc),
            "stairs" | "stairwell" => Some(Self::Stairwell),
            _ => None,
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::CoffeeMachine => "[E] Brew Fresh Espresso (+Alertness)",
            Self::OfficeChair => "[E] Sit / Stand & Spin Office Chair",
            Self::AtcComputer => "[E] Use Yosemite ATC Computer",
            Self::Binoculars => "[E] Toggle ATC Binoculars (3.5x Zoom)",
            Self::LightGun => "[E] Flash ATC Light Gun (Green/Red/White)",
            Self::WindowBlinds => "[E] Adjust Cab Anti-Glare Blinds",
            Self::EmergencyAlarm => "[E] Sound ARFF Alarm / Backup Generator",
            Self::WallClock => "[E] Check Zulu Shift Clock",
            Self::DonutBox => "[E] Grab a Glazed Donut (+Morale)",
            Self::StickyNotes => "[E] Read Runway Sticky Notes",
            Self::ShuttleCall => "[E] Board Airside Shuttle to Other Tower",
            Self::SecurityPc => "[E] Security cameras (CCTV)",
            Self::Stairwell => "[E] Stairwell door",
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
    /// Articulated person model (`assets/models/staff_*.glb`, see `tools/people.py`).
    pub model: &'static str,
    pub local_pos: [f32; 3],
    /// Seat (console / desk) position; the cutscene staging uses it.
    pub base_pos: [f32; 3],
    pub yaw_deg: f32,
    pub anim_phase: f32,
    pub shirt_rgb: [f32; 3],
    pub pants_rgb: [f32; 3],
    pub callout_timer_s: f32,
    // --- work behaviour (see `colwork.rs`) ---
    pub task: super::colwork::ColTask,
    pub pose: super::colwork::ColPose,
    pub arrived: bool,
    pub task_left_s: f32,
    pub path: Vec<[f32; 2]>,
    pub path_i: usize,
    pub spot_pos: [f32; 2],
    pub spot_yaw: f32,
    pub spot_pose: super::colwork::ColPose,
    pub spot_seated: bool,
    /// 0 = standing, 1 = fully seated (blended for the sit / stand transition).
    pub sit_k: f32,
    pub walk_phase: f32,
    pub pose_t: f32,
    pub wait_s: f32,
    pub rng: u32,
    /// Current walking speed (m/s): people accelerate, slow for turns and brake into their spot.
    #[serde(default)]
    pub speed: f32,
    /// Head turn (radians, + = left) the renderer applies: glance along the route / at someone passing close.
    #[serde(default)]
    pub glance: f32,
}

impl Colleague {
    fn new(name: &'static str, role: &'static str, model: &'static str, shirt: [f32; 3], pants: [f32; 3], callout: f32) -> Self {
        use super::colwork::{ColPose, ColTask};
        Self {
            name,
            role,
            model,
            local_pos: [0.0; 3],
            base_pos: [0.0; 3],
            yaw_deg: 0.0,
            anim_phase: 0.0,
            shirt_rgb: shirt,
            pants_rgb: pants,
            callout_timer_s: callout,
            task: ColTask::Console,
            pose: ColPose::Stand,
            arrived: true,
            task_left_s: 10.0,
            path: Vec::new(),
            path_i: 0,
            spot_pos: [0.0; 2],
            spot_yaw: 0.0,
            spot_pose: ColPose::Stand,
            spot_seated: false,
            sit_k: 0.0,
            walk_phase: 0.0,
            speed: 0.0,
            glance: 0.0,
            pose_t: 0.0,
            wait_s: 0.0,
            rng: 1,
        }
    }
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

#[derive(Debug, Clone)]
pub struct TowerSim {
    /// Cab radius the layout was last synced to (metres).
    pub cab_r: f32,
    pub player_local_pos: [f32; 3], // relative to cab floor center
    pub yaw_deg: f32,
    pub default_yaw_deg: f32,
    pub pitch_deg: f32,
    pub seated_in_chair: bool,
    pub chair_spin_deg: f32,
    /// Distance walked in the cab in strides (footstep foley fires on each whole stride) and the steps owed to the
    /// audio queue: (on the balcony grating?, count).  Drained by `Simulation::tick`.
    pub step_phase: f32,
    pub steps_due: (bool, u8),
    /// Shift held: brisk walk in the cab / on the balcony (set by the window loop before `move_player`)
    pub sprint: bool,
    /// eased walking velocity in the cab plane (m/s, x / z) and the head-bob strength that follows it (0..1)
    pub walk_vel: [f32; 2],
    pub bob_amp: f32,
    pub binoculars_zoom: bool,
    /// aircraft the camera is currently following ("Track in 3D"); None = free look
    pub tracking_ac: Option<u32>,
    pub drone: DroneState,
    pub computer_open: bool,
    pub computer_zoom: f32, // 0.0 normal cab view .. 1.0 zoomed into the player's STARS monitor
    /// The stairwell menu is open (opened from the stairwell door; empty for now).
    pub stair_menu_open: bool,
    /// Stairwell door swing, 0 closed .. 1 open (follows `stair_menu_open`).
    pub stair_door_open: f32,
    /// Set by the UI every frame: the tutorial coach card is up, so frame the monitor on the left of the view.
    pub computer_dock: bool,
    /// Smoothed `computer_dock` (0..1).
    pub computer_dock_k: f32,
    /// security-camera (CCTV) viewer open; `cctv_pose` is the selected feed's (eye, look-at, fov) or None = no signal
    pub cctv_open: bool,
    /// camera pose of the world player (elevator / on foot / buggy) set by `sim::player`; None = in the cab
    pub world_cam: Option<crate::sim::player::WorldCam>,
    pub cctv_pose: Option<([f32; 3], [f32; 3], f32)>,
    /// per-camera noise seed and whether the selected camera is inside a lit terminal (no night-vision gain)
    pub cctv_seed: f32,
    pub cctv_indoor: bool,
    pub blinds_tint: f32,   // 0.0 clear .. 0.65 tinted
    pub coffee_brewing_s: f32,
    pub elevator_door_open: f32, // 0..1
    pub elevator_riding_s: f32,
    pub light_gun_color: LightGunColor,
    pub light_gun_flash_s: f32,
    pub alarm_flash_s: f32,
    pub donuts_remaining: u8,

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
            CabInteractable { id: InteractableId::Binoculars, local_pos: [2.6, 1.3, -4.2], radius: 2.0 },
            CabInteractable { id: InteractableId::LightGun, local_pos: [-2.4, 1.25, -4.1], radius: 2.0 },
            CabInteractable { id: InteractableId::WindowBlinds, local_pos: [4.2, 1.5, -2.5], radius: 2.1 },
            CabInteractable { id: InteractableId::EmergencyAlarm, local_pos: [4.0, 1.4, 2.2], radius: 2.1 },
            CabInteractable { id: InteractableId::WallClock, local_pos: [2.5, 2.1, 4.2], radius: 2.4 },
            CabInteractable { id: InteractableId::StickyNotes, local_pos: [-0.8, 1.2, -4.45], radius: 1.6 },
            CabInteractable { id: InteractableId::ShuttleCall, local_pos: [-1.6, 1.25, 4.9], radius: 2.2 },
            CabInteractable { id: InteractableId::SecurityPc, local_pos: [-7.5, 1.1, 1.7], radius: 2.2 },
            CabInteractable { id: InteractableId::Stairwell, local_pos: [2.9, 1.2, 4.35], radius: 2.0 },
        ];

        let colleagues = vec![
            Colleague::new("Elena", "Ground Controller", "staff_a", [0.20, 0.40, 0.66], [0.10, 0.11, 0.15], 16.0),
            Colleague::new("Marcus", "Local Controller", "staff_b", [0.86, 0.87, 0.89], [0.09, 0.10, 0.13], 24.0),
            Colleague::new("Chief Weber", "Watch Commander", "staff_c", [0.90, 0.91, 0.93], [0.18, 0.19, 0.22], 34.0),
        ];

        Self {
            cab_r: 9.0,
            player_local_pos: [0.0, 1.68, -2.0],
            yaw_deg: 0.0,
            default_yaw_deg: 0.0,
            pitch_deg: -11.5,
            seated_in_chair: false,
            chair_spin_deg: 0.0,
            step_phase: 0.0,
            steps_due: (false, 0),
            sprint: false,
            walk_vel: [0.0, 0.0],
            bob_amp: 0.0,
            binoculars_zoom: false,
            tracking_ac: None,
            drone: DroneState::default(),
            computer_open: false,
            computer_zoom: 0.0,
            computer_dock: false,
            stair_menu_open: false,
            stair_door_open: 0.0,
            computer_dock_k: 0.0,
            cctv_open: false,
            world_cam: None,
            cctv_pose: None,
            cctv_seed: 0.0,
            cctv_indoor: false,
            blinds_tint: 0.0,
            coffee_brewing_s: 0.0,
            elevator_door_open: 0.0,
            elevator_riding_s: 0.0,
            light_gun_color: LightGunColor::Green,
            light_gun_flash_s: 0.0,
            alarm_flash_s: 0.0,
            donuts_remaining: 6,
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
                InteractableId::StickyNotes => [-0.65, 1.08, -edge_r - 0.05],
                InteractableId::CoffeeMachine => [-cab_radius * 0.42, 1.1, cab_radius * 0.34],
                InteractableId::DonutBox => [-cab_radius * 0.30, 1.05, cab_radius * 0.36],
                InteractableId::EmergencyAlarm => [cab_radius * 0.42, 1.4, cab_radius * 0.32],
                InteractableId::WindowBlinds => [edge_r * 0.82, 1.5, -edge_r * 0.45],
                InteractableId::WallClock => [1.2, 2.3, cmd_desk_z(cab_radius) - 0.5],
                InteractableId::ShuttleCall => [-1.1, 0.9, cmd_desk_z(cab_radius) - 0.5],
                InteractableId::SecurityPc => [-cab_radius * 0.835, 1.1, cab_radius * 0.19],
                InteractableId::Stairwell => {
                    let p = stair_pos(cab_radius);
                    [p[0], 1.2, p[1] - STAIR_HALF[1]]
                }
            };
        }

        // Seat each colleague at their console / desk and restart their shift routine.
        self.cab_r = cab_radius;
        for (i, c) in self.colleagues.iter_mut().enumerate() {
            super::colwork::init_colleague(c, i, cab_radius);
        }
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
        let tt = self.nominal_time(SHUTTLE_SHOTS);
        Some(van_pose_at(ap, self.shuttle_from_tower % n, self.shuttle_target_tower % n, tt))
    }

    pub fn ending_formation_poses(&self, ap: &AirportDef, tower_idx: usize) -> Vec<([f32; 3], f32, f32)> {
        if self.cutscene != CutsceneKind::StoryEnding || ap.towers.is_empty() {
            return Vec::new();
        }
        let st = Stage::get(ap, tower_idx % ap.towers.len());
        formation_at(&st, self.nominal_time(ENDING_SHOTS))
    }

    /// Ambient 3D props (aircraft on approach, the crew car, ramp crews) for the active cutscene.
    pub fn cutscene_props(&self, ap: &AirportDef, tower_idx: usize) -> CutsceneProps {
        let mut props = CutsceneProps::default();
        if self.cutscene == CutsceneKind::None || ap.towers.is_empty() {
            return props;
        }
        let n = ap.towers.len();
        let st = Stage::get(ap, tower_idx % n);
        match self.cutscene {
            CutsceneKind::TowerEntry => {
                let tt = self.nominal_time(ENTRY_SHOTS);
                let (s0, d0) = shot_window(ENTRY_SHOTS, ENTRY_TOUCHDOWN_SHOT);
                let t_td = s0 + d0 * 0.52;
                props.aircraft.push(landing_plane(&st, tt, t_td));
                props.aircraft.push(departing_plane(&st, tt));
                props.vehicles.push(car_prop(&st, tt));
                apron_crew(&st, tt, None, &mut props);
            }
            CutsceneKind::TowerShuttle => {
                let tt = self.nominal_time(SHUTTLE_SHOTS);
                let (_, ppos) = overhead_plane(ap, &st, self.shuttle_from_tower % n, self.shuttle_target_tower % n, tt);
                props.aircraft.push(PropAircraft { pos: ppos, hdg: st.rw_hdg, pitch: 3.0, bank: 0.0, gear_down: true, heavy: true, seed: 11, rollout: false });
                apron_crew(&st, tt, None, &mut props);
            }
            CutsceneKind::StoryEnding => {
                let tt = self.nominal_time(ENDING_SHOTS);
                let abeam = xz_add(st.tw2(), st.rw_to_tw, -(st.rw_off * 0.5).clamp(60.0, 380.0));
                apron_crew(&st, tt, Some(abeam), &mut props);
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

    /// Build the shot context for the current cutscene time and run `f` with it.
    fn with_ctx<R>(&self, ap: &AirportDef, tower_idx: usize, f: &dyn Fn(&Ctx, &ShotDef, &ShotLoc) -> R) -> R {
        let table = self.active_table();
        let n = ap.towers.len();
        let ti = tower_idx % n;
        let (fi, di) = (self.shuttle_from_tower % n, self.shuttle_target_tower % n);
        let tt = self.nominal_time(table);
        let loc = locate_shot(table, tt);
        let st = Stage::get(ap, ti);
        let st1 = Stage::get(ap, di);
        let ctx = Ctx {
            ap,
            t: &ap.towers[ti],
            tw0: &ap.towers[fi],
            tw1: &ap.towers[di],
            tower: self,
            st: &st,
            st1: &st1,
            from_idx: fi,
            to_idx: di,
            env: &self.cutscene_env,
            tt,
            k: loc.k,
            ks: smootherstep(loc.k),
            dur: loc.dur,
            start: loc.start,
            idx: loc.idx,
        };
        f(&ctx, &table[loc.idx], &loc)
    }

    /// Camera pose for the active cutscene, evaluated from the shot table (pure function of cutscene time).
    fn director_pose(&self, ap: &AirportDef, tower_idx: usize) -> ([f32; 3], [f32; 3], f32, f32) {
        self.with_ctx(ap, tower_idx, &|ctx, shot, _| {
            let mut pose = (shot.cam)(ctx);
            apply_handheld(&mut pose, ctx.tt, shot.shake, ctx.idx as f32 * 1.7);
            if pose.pos[1] < 0.35 {
                pose.pos[1] = 0.35;
            }
            (pose.pos, pose.look, pose.fov.clamp(6.0, 85.0), pose.roll)
        })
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
        let p = (self.cutscene_t / self.cutscene_duration.max(0.1)).clamp(0.0, 1.0);
        let total = shot_total(table);
        let tt = p * total;
        let (shot_idx, shot_tag, title, subtitle, loc_k, loc_start, loc_dur, lower_third, title_card, end_card, shimmer) =
            self.with_ctx(ap, tower_idx, &|ctx, shot, loc| {
                let (title, subtitle) = (shot.text)(ctx);
                (
                    (loc.idx + 1) as u8,
                    shot.tag,
                    title,
                    subtitle,
                    loc.k,
                    loc.start,
                    loc.dur,
                    info_lines(ctx, shot.info),
                    shot.title_card,
                    shot.end_card,
                    shot.shimmer,
                )
            });
        // dip-to-black envelope: fade up from black, dip at every `Dip` cut, optional fade-out
        let mut fade = if tt < 1.0 { smootherstep(1.0 - tt / 1.0) } else { 0.0 };
        let mut acc = 0.0;
        let mut cuts = Vec::with_capacity(table.len());
        for (i, sd) in table.iter().enumerate() {
            if i > 0 {
                cuts.push(acc / total);
                if sd.cut == Cut::Dip {
                    let d = (tt - acc).abs();
                    if d < 0.22 {
                        let k = 1.0 - d / 0.22;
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
            shot_idx,
            shot_tag,
            title,
            subtitle,
            shot_count: table.len() as u8,
            shot_k: loc_k,
            shot_time_s: tt - loc_start,
            shot_dur_s: loc_dur,
            cuts,
            lower_third,
            title_card,
            end_card,
            shimmer,
        }
    }

    pub fn move_player(&mut self, fwd: f32, right: f32, yaw_delta: f32, pitch_delta: f32, cab_radius: f32, dt: f32) {
        if self.cctv_open {
            return; // the security monitor owns the screen
        }
        if self.tracking_ac.is_some() && (yaw_delta.abs() > 0.01 || pitch_delta.abs() > 0.01) {
            // the player grabbed the view: release the tracking camera and its zoom
            self.tracking_ac = None;
            self.binoculars_zoom = false;
        }
        if self.drone.active {
            // the drone steals the controls: W/S pitch and A/D roll stick, mouse X yaws the airframe, mouse Y tilts
            // the gimbal, Space / Ctrl throttle. The flight model runs in `Simulation::tick` (sim::drone).
            let _ = dt;
            self.drone.stick = [fwd.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0)];
            self.drone.yaw_cmd = (self.drone.yaw_cmd + yaw_delta).clamp(-180.0, 180.0);
            self.drone.pitch_deg = (self.drone.pitch_deg + pitch_delta).clamp(-90.0, 25.0);
            return;
        }
        self.yaw_deg = (self.yaw_deg + yaw_delta).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg + pitch_delta).clamp(-78.0, 72.0);

        if self.seated_in_chair {
            self.walk_vel = [0.0, 0.0];
            self.bob_amp = 0.0;
            if fwd.abs() > 0.1 || right.abs() > 0.1 {
                // Spin chair lightly with A/D!
                self.chair_spin_deg = (self.chair_spin_deg + right * 140.0 * dt) % 360.0;
            }
            return;
        }

        if self.cutscene != CutsceneKind::None || self.computer_open || self.cctv_open {
            self.walk_vel = [0.0, 0.0];
            self.bob_amp = (self.bob_amp - dt * 4.0).max(0.0);
            return;
        }

        // first-person walking: the input is a direction (diagonals are not faster), the body eases up to walking pace
        // in ~0.2 s and stops in ~0.12 s, Shift lengthens the stride. 2.9 m/s walk / 4.4 m/s brisk.
        let rad = self.yaw_deg.to_radians();
        let fx = rad.sin();
        let fz = -rad.cos();
        let rx = rad.cos();
        let rz = rad.sin();
        let (mut ix, mut iz) = (fx * fwd + rx * right, fz * fwd + rz * right);
        let il = (ix * ix + iz * iz).sqrt();
        if il > 1.0 {
            ix /= il;
            iz /= il;
        }
        let pace = if self.sprint { 4.4 } else { 2.9 };
        let (tx, tz) = (ix * pace, iz * pace);
        let rate = if il > 0.01 { 14.0 } else { 22.0 };
        let k = 1.0 - (-rate * dt).exp();
        self.walk_vel[0] += (tx - self.walk_vel[0]) * k;
        self.walk_vel[1] += (tz - self.walk_vel[1]) * k;
        if il <= 0.01 && self.walk_vel[0].hypot(self.walk_vel[1]) < 0.03 {
            self.walk_vel = [0.0, 0.0];
        }
        let mut nx = self.player_local_pos[0] + self.walk_vel[0] * dt;
        let mut nz = self.player_local_pos[2] + self.walk_vel[1] * dt;

        let max_r = (cab_radius - 1.4).max(3.5);
        let (px, pz) = (self.player_local_pos[0], self.player_local_pos[2]);
        let was_out = (px * px + pz * pz).sqrt() > max_r - 0.001;
        if !balcony_walkable(cab_radius, nx, nz) {
            // glide along whatever stopped us: the railing / glazing on the ring (radial clamp keeps the tangential part
            // of the step), the door jambs in the corridor (clamp across the corridor axis), the room edge inside
            let (cx, cz) = if was_out { balcony_glide(cab_radius, px, pz, nx, nz) } else {
                let dist = (nx * nx + nz * nz).sqrt();
                (nx / dist * max_r, nz / dist * max_r)
            };
            if balcony_walkable(cab_radius, cx, cz) {
                nx = cx;
                nz = cz;
            } else if was_out && balcony_walkable(cab_radius, nx, pz) {
                nz = pz;
            } else if was_out && balcony_walkable(cab_radius, px, nz) {
                nx = px;
            } else {
                nx = px;
                nz = pz;
            }
        }
        let outside = (nx * nx + nz * nz).sqrt() > max_r;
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
        let moved = ((nx - self.player_local_pos[0]).powi(2) + (nz - self.player_local_pos[2]).powi(2)).sqrt();
        if dt > 1e-5 {
            // walls and furniture eat the velocity too, so letting go after pushing into the railing does not lurch
            let (ax, az) = ((nx - self.player_local_pos[0]) / dt, (nz - self.player_local_pos[2]) / dt);
            self.walk_vel = [ax, az];
            let target = ((ax * ax + az * az).sqrt() / 2.9).min(1.4);
            self.bob_amp += (target - self.bob_amp) * (1.0 - (-8.0 * dt).exp());
        }
        self.player_local_pos[0] = nx;
        self.player_local_pos[2] = nz;
        // footsteps: ~0.75 m stride, carpet in the cab, ringing steel on the balcony grating
        let before = self.step_phase.floor();
        self.step_phase += moved / 0.75;
        if moved > 1e-4 && self.step_phase.floor() > before {
            self.steps_due = (outside, self.steps_due.1.saturating_add(1).min(3));
        }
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
        let door = if self.stair_menu_open { 1.0 } else { 0.0 };
        let rate = if self.stair_menu_open { 3.0 } else { 1.8 };
        self.stair_door_open += (door - self.stair_door_open) * (dt * rate).min(1.0);
        let dock = if self.computer_dock { 1.0 } else { 0.0 };
        self.computer_dock_k += (dock - self.computer_dock_k) * (dt * 6.0).min(1.0);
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

        // Watch team: work at the consoles, walk to coffee / printer / racks / windows / the balcony and back
        super::colwork::update(self, dt);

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

    /// Normalised screen rectangle `[x0, y0, x1, y1]` (0..1, y down) of the player's STARS monitor glass for a given
    /// view-projection, or None if any corner is behind the camera.
    pub fn project_main_screen(t: &crate::data::airports::TowerDef, view_proj: glam::Mat4) -> Option<[f32; 4]> {
        let xf = main_screen_xf(t);
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let w = xf.transform_point3(glam::Vec3::new(x, y, 0.5));
            let c = view_proj * w.extend(1.0);
            if c.w < 0.05 {
                return None;
            }
            let (sx, sy) = (c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
            r = [r[0].min(sx), r[1].min(sy), r[2].max(sx), r[3].max(sy)];
        }
        Some(r)
    }

    pub fn camera_world_pose(&self, ap: &AirportDef, tower_idx: usize) -> ([f32; 3], [f32; 3], f32, f32) {
        let t = &ap.towers[tower_idx % ap.towers.len()];
        let cab_y = t.cab_height_m;
        if let (true, Some((p, l, fov))) = (self.cctv_open, self.cctv_pose) {
            return (p, l, fov, 0.0);
        }
        if let (Some(wc), CutsceneKind::None) = (self.world_cam, self.cutscene) {
            if !self.drone.active {
                return (wc.pos, wc.look, wc.fov, wc.roll);
            }
        }
        if self.drone.active && self.cutscene == CutsceneKind::None {
            let (p, look, roll) = self.drone.camera(self.drone.age_s);
            return (p, look, 82.0, roll);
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
                // head bob: one dip per footstep (step_phase counts strides), a little side sway every second step
                let tau = std::f32::consts::TAU;
                let bob = if self.seated_in_chair { 0.0 } else { -0.034 * self.bob_amp * (1.0 - (tau * self.step_phase).cos()) * 0.5 };
                let sway = if self.seated_in_chair { 0.0 } else { 0.018 * self.bob_amp * (tau * self.step_phase * 0.5).sin() };
                let yr = self.yaw_deg.to_radians();
                let pos = [
                    t.pos[0] + self.player_local_pos[0] + yr.cos() * sway,
                    cab_y + eye_y + elev_y_offset + bob,
                    t.pos[2] + self.player_local_pos[2] + yr.sin() * sway,
                ];
                let rad = (self.yaw_deg + if self.seated_in_chair { self.chair_spin_deg } else { 0.0 }).to_radians();
                let prad = self.pitch_deg.to_radians();
                let look = [
                    pos[0] + rad.sin() * prad.cos() * 100.0,
                    pos[1] + prad.sin() * 100.0,
                    pos[2] - rad.cos() * prad.cos() * 100.0,
                ];
                let fov = if self.binoculars_zoom { 18.0 } else { 62.0 + 2.5 * ((self.bob_amp - 1.0) / 0.4).clamp(0.0, 1.0) };
                if self.computer_zoom > 0.001 {
                    let z = self.computer_zoom.clamp(0.0, 1.0);
                    let k = z * z * (3.0 - 2.0 * z);
                    let (pc_pos, pc_look) = computer_camera(t, self.computer_dock_k);
                    (lerp3(pos, pc_pos, k), lerp3(look, pc_look, k), fov + (COMPUTER_FOV - fov) * k, 0.0)
                } else {
                    (pos, look, fov, 0.0)
                }
            }
        }
    }
}

/// Vertical field of view while working at the computer.
pub const COMPUTER_FOV: f32 = 42.0;

/// World transform of the glass of the player's own STARS display (LOCAL position, console bay at bearing 0), as a
/// unit box: x = width, y = height, +z = the face towards the operator. `render::scene` draws the live screen with
/// exactly this transform, and the computer UI is fitted into its projection (F-UI-03).
pub fn main_screen_xf(t: &crate::data::airports::TowerDef) -> glam::Mat4 {
    use crate::render::mesh::make_transform;
    use glam::Vec3;
    let edge_r = (t.cab_radius_m * 0.84).max(4.4);
    let sb = edge_r / 7.56;
    let bxf = make_transform(Vec3::new(t.pos[0], t.cab_height_m, t.pos[2] - edge_r), 0.0, 0.0, 0.0, Vec3::new(sb, 1.0, sb));
    bxf * make_transform(Vec3::new(0.0, 1.005, -0.133), 0.0, -10.0, 0.0, Vec3::new(0.77, 0.38, 0.012))
}

/// Camera (position, look-at) that puts the monitor glass square in front of the eye, filling ~72 % of the view
/// height at `COMPUTER_FOV`. `dock` (0..1) backs off and slides right so the monitor sits in the left part of the
/// view while the tutorial card occupies the right.
pub fn computer_camera(t: &crate::data::airports::TowerDef, dock: f32) -> ([f32; 3], [f32; 3]) {
    use glam::Vec3;
    let xf = main_screen_xf(t);
    let c = xf.transform_point3(Vec3::new(0.0, 0.0, 0.5));
    let n = xf.transform_vector3(Vec3::Z).normalize();
    let right = xf.transform_vector3(Vec3::X).normalize();
    let h = xf.transform_vector3(Vec3::Y).length();
    let d0 = (h * 0.5 / 0.72) / (COMPUTER_FOV * 0.5).to_radians().tan();
    // docked: back off 25 % and slide so the glass centre sits at NDC x = -0.30 at 16:9 (tan(hfov/2) = 0.682)
    let d = d0 * (1.0 + 0.25 * dock);
    let shift = right * (0.30 * 0.682 * d * dock);
    let pos = c + n * d + shift;
    let look = c + shift;
    (pos.to_array(), look.to_array())
}

// ======================================================================================
// Cinematic director: data-driven shot tables, stage geometry, camera rigs, ambient props.
//
// Every camera is a *pure function of nominal cutscene time*: positions come from Catmull-Rom splines
// driven by eased float time, targets that move (aircraft, vans) are followed through a critically damped
// low-pass evaluated analytically (no per-frame state), and the only "handheld" is a very slow, very small
// sum of sines. Nothing is stepped per frame, so playback is jitter free at any frame rate.
// ======================================================================================

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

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
#[inline]
fn xz_dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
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
/// Signed shortest rotation from `a` to `b` in degrees.
#[inline]
fn ang_diff(a: f32, b: f32) -> f32 {
    (b - a + 540.0).rem_euclid(360.0) - 180.0
}
#[inline]
fn lerp_ang(a: f32, b: f32, t: f32) -> f32 {
    a + ang_diff(a, b) * t
}
#[inline]
fn ease_out(k: f32) -> f32 {
    let u = 1.0 - k.clamp(0.0, 1.0);
    1.0 - u * u * u
}
#[inline]
fn seg(k: f32, a: f32, b: f32) -> f32 {
    smootherstep(((k - a) / (b - a).max(1e-4)).clamp(0.0, 1.0))
}

/// Uniform Catmull-Rom through `pts`, parameter `u` in 0..1 over the whole chain. C1 continuous.
fn spline(pts: &[V3], u: f32) -> V3 {
    let n = pts.len();
    if n == 1 {
        return pts[0];
    }
    if n == 2 {
        return lerp3(pts[0], pts[1], u.clamp(0.0, 1.0));
    }
    let s = u.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (s.floor() as usize).min(n - 2);
    let f = s - i as f32;
    let p1 = pts[i];
    let p2 = pts[i + 1];
    let p0 = if i == 0 { v_sub(v_mul(pts[0], 2.0), pts[1]) } else { pts[i - 1] };
    let p3 = if i + 2 < n { pts[i + 2] } else { v_sub(v_mul(pts[n - 1], 2.0), pts[n - 2]) };
    let mut out = [0.0; 3];
    for a in 0..3 {
        out[a] = 0.5
            * (2.0 * p1[a]
                + (-p0[a] + p2[a]) * f
                + (2.0 * p0[a] - 5.0 * p1[a] + 4.0 * p2[a] - p3[a]) * f * f
                + (-p0[a] + 3.0 * p1[a] - 3.0 * p2[a] + p3[a]) * f * f * f);
    }
    out
}

/// Critically damped (second order) low-pass of a time function, evaluated in closed form by quadrature of
/// its impulse response h(s) = s/tau^2 * exp(-s/tau). Stateless, so it is identical at every frame rate.
fn damp(f: &dyn Fn(f32) -> V3, t: f32, tau: f32) -> V3 {
    const N: usize = 14;
    let span = tau * 7.0;
    let ds = span / N as f32;
    let mut acc = [0.0f32; 3];
    let mut wsum = 0.0;
    for i in 0..N {
        let s = (i as f32 + 0.5) * ds;
        let w = s / (tau * tau) * (-s / tau).exp();
        let v = f(t - s);
        for a in 0..3 {
            acc[a] += v[a] * w;
        }
        wsum += w;
    }
    v_mul(acc, 1.0 / wsum.max(1e-6))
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
    /// Quick dip through black (scene / location change).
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
    /// Very slow handheld drift amplitude (0 = locked off / drone / crane).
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
    /// Stage of the destination tower (shuttle); identical to `st` otherwise.
    st1: &'a Stage,
    from_idx: usize,
    to_idx: usize,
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

/// Very slow, very small handheld drift: two sines per axis below 0.5 Hz, angular size scaled by the lens so long
/// lenses stay calm. Roll is a fraction of a degree. Nothing here can read as jitter.
fn apply_handheld(pose: &mut CamPose, tt: f32, amp: f32, seed: f32) {
    if amp <= 0.0 {
        return;
    }
    let s = |f: f32, ph: f32| (tt * std::f32::consts::TAU * f + ph + seed).sin();
    let lens = (pose.fov / 45.0).clamp(0.35, 1.2);
    let yaw = amp * 0.17 * lens * (s(0.17, 0.0) + 0.5 * s(0.39, 1.3));
    let pit = amp * 0.13 * lens * (s(0.13, 2.1) + 0.5 * s(0.43, 0.7));
    let fwd = v_sub(pose.look, pose.pos);
    let dist = v_len(fwd).max(0.5);
    let fwd = v_norm(fwd);
    let mut right = v_cross(fwd, [0.0, 1.0, 0.0]);
    if v_len(right) < 1e-3 {
        right = [1.0, 0.0, 0.0];
    }
    let right = v_norm(right);
    let up = v_cross(right, fwd);
    let f2 = v_norm(v_add(fwd, v_add(v_mul(right, yaw.to_radians()), v_mul(up, pit.to_radians()))));
    pose.look = v_add(pose.pos, v_mul(f2, dist));
    pose.pos = v_add(pose.pos, v_add(v_mul(right, 0.012 * amp * s(0.21, 0.4)), v_mul(up, 0.010 * amp * s(0.29, 1.9))));
    pose.roll += amp * 0.16 * (s(0.11, 0.5) + 0.4 * s(0.37, 2.4));
}

// ------------------------------------------------------------------ solid geometry ----

/// Footprint of a surveyed building / terminal with its roof height (m above the field datum).
struct Solid {
    bb: [f32; 4],
    h: f32,
    pts: Vec<[f32; 2]>,
}

/// Spatial hash of the building footprints so cameras and vehicles can test clearance quickly.
struct Solids {
    list: Vec<Solid>,
    grid: HashMap<(i32, i32), Vec<u32>>,
    /// Ground cells the renderer keeps tree-free (airfield, roads, buildings); `None` when there is no map data.
    open_ground: Option<std::collections::HashSet<(i32, i32)>>,
}

const OPEN_CELL: f32 = 6.0;

const SOLID_CELL: f32 = 96.0;

fn point_in_poly(p: [f32; 2], pts: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = pts.len();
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

fn dist_to_edges(p: [f32; 2], pts: &[[f32; 2]]) -> f32 {
    let n = pts.len();
    let mut best = f32::MAX;
    for i in 0..n {
        let (a, c) = (pts[i], pts[(i + 1) % n]);
        let (dx, dz) = (c[0] - a[0], c[1] - a[1]);
        let l2 = (dx * dx + dz * dz).max(1e-6);
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
        let q = [a[0] + dx * t, a[1] + dz * t];
        best = best.min(xz_dist(p, q));
    }
    best
}

impl Solids {
    fn build(ap: &AirportDef) -> Solids {
        use crate::data::real::geo::{load_geo, P_APRON};
        let mut list: Vec<Solid> = Vec::new();
        let mut push = |pts: Vec<[f32; 2]>, h: f32| {
            if pts.len() < 3 || h < 2.5 {
                return;
            }
            let mut bb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for q in &pts {
                bb[0] = bb[0].min(q[0]);
                bb[1] = bb[1].min(q[1]);
                bb[2] = bb[2].max(q[0]);
                bb[3] = bb[3].max(q[1]);
            }
            if bb[2] - bb[0] < 3.0 && bb[3] - bb[1] < 3.0 {
                return;
            }
            list.push(Solid { bb, h, pts });
        };
        let mut open_ground = None;
        if let Some(geo) = load_geo(ap.icao) {
            use crate::data::real::geo::{L_ROAD_MAJOR, L_ROAD_MINOR, L_RUNWAY, L_SERVICE, L_TAXILANE, L_TAXIWAY};
            // mirror of the renderer's vegetation mask: no trees on or near the airfield, on roads, or on built ground
            let mut cells: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
            let mut stamp = |p: [f32; 2], r: f32| {
                let n = (r / OPEN_CELL).ceil() as i32;
                let (cx, cz) = ((p[0] / OPEN_CELL).floor() as i32, (p[1] / OPEN_CELL).floor() as i32);
                for dx in -n..=n {
                    for dz in -n..=n {
                        if ((dx * dx + dz * dz) as f32).sqrt() * OPEN_CELL <= r + OPEN_CELL {
                            cells.insert((cx + dx, cz + dz));
                        }
                    }
                }
            };
            for l in &geo.lines {
                let r = match l.kind {
                    L_RUNWAY => l.width * 0.5 + 120.0,
                    L_TAXIWAY | L_TAXILANE => l.width * 0.5 + 22.0,
                    L_ROAD_MAJOR | L_ROAD_MINOR | L_SERVICE => l.width * 0.5 + 1.0,
                    _ => continue,
                };
                for w in l.pts.windows(2) {
                    let n = ((xz_dist(w[0], w[1]) / OPEN_CELL).ceil() as usize).max(1);
                    for i in 0..=n {
                        let t = i as f32 / n as f32;
                        stamp([lerp(w[0][0], w[1][0], t), lerp(w[0][1], w[1][1], t)], r);
                    }
                }
            }
            for q in &geo.polys {
                let (mut bb, mut any) = ([f32::MAX, f32::MAX, f32::MIN, f32::MIN], false);
                for v in &q.pts {
                    bb = [bb[0].min(v[0]), bb[1].min(v[1]), bb[2].max(v[0]), bb[3].max(v[1])];
                    any = true;
                }
                if !any || (bb[2] - bb[0]) * (bb[3] - bb[1]) > 4.0e6 {
                    continue;
                }
                let m = if q.kind == P_APRON { 8.0 } else { 1.5 };
                let (mut x, mut z) = (bb[0] - m, bb[1] - m);
                while z <= bb[3] + m {
                    x = bb[0] - m;
                    while x <= bb[2] + m {
                        if point_in_poly([x, z], &q.pts) {
                            stamp([x, z], m);
                        }
                        x += OPEN_CELL;
                    }
                    z += OPEN_CELL;
                }
            }
            open_ground = Some(cells);
            for q in geo.polys {
                if q.kind != P_APRON {
                    push(q.pts, q.height);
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
                push(pts, tm.size[1]);
            }
        }
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, s) in list.iter().enumerate() {
            let (x0, x1) = ((s.bb[0] / SOLID_CELL).floor() as i32, (s.bb[2] / SOLID_CELL).floor() as i32);
            let (z0, z1) = ((s.bb[1] / SOLID_CELL).floor() as i32, (s.bb[3] / SOLID_CELL).floor() as i32);
            for cx in x0..=x1 {
                for cz in z0..=z1 {
                    grid.entry((cx, cz)).or_default().push(i as u32);
                }
            }
        }
        Solids { list, grid, open_ground }
    }

    /// False where the scenery would put trees / shrubs (so a low camera or a vehicle there is likely to be hidden by foliage).
    fn tree_free(&self, x: f32, z: f32) -> bool {
        match &self.open_ground {
            Some(c) => c.contains(&((x / OPEN_CELL).floor() as i32, (z / OPEN_CELL).floor() as i32)),
            None => true,
        }
    }

    /// Roof height of the tallest building whose footprint lies within `r` metres of the ground point (0 = open ground).
    fn top_near(&self, x: f32, z: f32, r: f32) -> f32 {
        let mut best = 0.0f32;
        let (c0x, c1x) = (((x - r) / SOLID_CELL).floor() as i32, ((x + r) / SOLID_CELL).floor() as i32);
        let (c0z, c1z) = (((z - r) / SOLID_CELL).floor() as i32, ((z + r) / SOLID_CELL).floor() as i32);
        for cx in c0x..=c1x {
            for cz in c0z..=c1z {
                let Some(ids) = self.grid.get(&(cx, cz)) else { continue };
                for &id in ids {
                    let s = &self.list[id as usize];
                    if s.h <= best || x < s.bb[0] - r || x > s.bb[2] + r || z < s.bb[1] - r || z > s.bb[3] + r {
                        continue;
                    }
                    if point_in_poly([x, z], &s.pts) || dist_to_edges([x, z], &s.pts) <= r {
                        best = s.h;
                    }
                }
            }
        }
        best
    }

    /// True when the straight line a->b stays at least `margin` above every building it crosses.
    fn los_clear(&self, a: V3, b: V3, margin: f32) -> bool {
        let d = v_sub(b, a);
        let steps = ((v_len(d) / 12.0).ceil() as usize).clamp(2, 120);
        for i in 1..steps {
            let p = v_add(a, v_mul(d, i as f32 / steps as f32));
            if self.top_near(p[0], p[2], 1.5) > p[1] - margin {
                return false;
            }
        }
        true
    }
}

fn solids_for(ap: &AirportDef) -> Arc<Solids> {
    static CACHE: OnceLock<Mutex<HashMap<(&'static str, usize, usize), Arc<Solids>>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (ap.icao, ap.terminals.as_ptr() as usize, ap.towers.as_ptr() as usize);
    if let Some(s) = m.lock().unwrap().get(&key) {
        return s.clone();
    }
    let built = Arc::new(Solids::build(ap));
    m.lock().unwrap().insert(key, built.clone());
    built
}

// ---------------------------------------------------------------- stage geometry ----

/// Assumed golden-hour sun azimuth (the sim keeps the sun in the northern sky; see `EnvironmentSim`).
const SUN_AZ: f32 = 330.0;

/// Key airport geometry the camera rigs are laid out against (all derived from the AirportDef).
struct Stage {
    icao: &'static str,
    tw: V3,
    cab_y: f32,
    cab_r: f32,
    /// Airfield centre (runway-length weighted) and the bearing / distance from the tower to it.
    air_c: [f32; 2],
    air_b: f32,
    air_dist: f32,
    term_c: [f32; 2],
    term_len: f32,
    term_name: &'static str,
    gate: [f32; 2],
    gate_fwd: [f32; 2],
    gate_count: usize,
    /// Primary runway: centre, landing direction (west-flow preferred), landing threshold, length, heading.
    rw_c: [f32; 2],
    rw_dir: [f32; 2],
    rw_a: [f32; 2],
    rw_perp: [f32; 2],
    rw_len: f32,
    rw_hdg: f32,
    /// Unit vector from the runway centre line toward the tower, and the tower's distance from that line.
    rw_to_tw: [f32; 2],
    rw_off: f32,
    /// Departure runway (a parallel neighbour when one exists): threshold and length.
    dep_a: [f32; 2],
    dep_len: f32,
    solids: Arc<Solids>,
    memo: Mutex<HashMap<u32, usize>>,
}

impl Stage {
    fn get(ap: &AirportDef, idx: usize) -> Arc<Stage> {
        static CACHE: OnceLock<Mutex<HashMap<(&'static str, usize, [usize; 4]), Arc<Stage>>>> = OnceLock::new();
        let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        // keyed by the data identity too: a test (or mod) may hand in a different definition under the same ICAO
        let key = (ap.icao, idx, [ap.towers.as_ptr() as usize, ap.runways.as_ptr() as usize, ap.taxi_nodes.as_ptr() as usize, ap.taxi_nodes.len()]);
        if let Some(s) = m.lock().unwrap().get(&key) {
            return s.clone();
        }
        let s = Arc::new(Stage::new(ap, &ap.towers[idx % ap.towers.len()]));
        m.lock().unwrap().insert(key, s.clone());
        s
    }

    /// Point at compass `bearing` and `dist` from the tower axis.
    fn at(&self, bearing: f32, dist: f32, y: f32) -> V3 {
        let d = hdg_fwd(bearing);
        [self.tw[0] + d[0] * dist, y, self.tw[2] + d[1] * dist]
    }

    fn tw2(&self) -> [f32; 2] {
        [self.tw[0], self.tw[2]]
    }

    /// Point `s` metres along the landing runway from its threshold, `lat` metres toward the tower side.
    fn rw_pt(&self, s: f32, lat: f32) -> [f32; 2] {
        xz_add(xz_add(self.rw_a, self.rw_dir, s), self.rw_to_tw, lat)
    }

    fn touch_s(&self) -> f32 {
        380.0_f32.min(self.rw_len * 0.2)
    }

    /// Cost of putting a camera at `p`: 0 when it clears every building by a few metres.
    fn cam_cost(&self, p: V3) -> f32 {
        let top = self.solids.top_near(p[0], p[2], 6.0);
        let mut c = if top > p[1] - 2.5 { 1.0 + (top - p[1]).max(0.0) * 0.05 } else { 0.0 };
        if p[1] < 12.0 && !self.solids.tree_free(p[0], p[2]) {
            c += 0.6; // foliage likely fills the frame
        }
        c
    }

    /// Cost of an entire camera path sampled at 9 points.
    fn path_cost(&self, f: &dyn Fn(f32) -> V3) -> f32 {
        (0..=8).map(|i| self.cam_cost(f(i as f32 / 8.0))).sum()
    }

    /// Penalty for looking into the low sun (0 = ideal side/back light).
    fn sun_pen(&self, view_hdg: f32) -> f32 {
        let d = ang_diff(view_hdg, SUN_AZ).abs();
        ((d - 100.0).abs() / 180.0).min(1.0)
    }

    /// Choose the cheapest of `n` candidates (first wins ties); the answer is memoised so a shot never flips mid-play.
    fn pick(&self, key: u32, n: usize, cost: &dyn Fn(usize) -> f32) -> usize {
        if let Some(&v) = self.memo.lock().unwrap().get(&key) {
            return v;
        }
        let mut best = (0usize, f32::MAX);
        for i in 0..n {
            let c = cost(i);
            if c < best.1 - 1e-4 {
                best = (i, c);
            }
        }
        self.memo.lock().unwrap().insert(key, best.0);
        best.0
    }

    fn new(ap: &AirportDef, t: &crate::data::airports::TowerDef) -> Stage {
        use crate::data::airports::TerminalStyle;
        let tw2 = [t.pos[0], t.pos[2]];
        // primary runway: among the longest, the one closest to the tower
        let max_len = ap.runways.iter().map(|r| r.length_m).fold(0.0f32, f32::max);
        let rw = ap
            .runways
            .iter()
            .filter(|r| r.length_m >= max_len * 0.9)
            .min_by(|a, b| xz_dist(a.center, tw2).partial_cmp(&xz_dist(b.center, tw2)).unwrap_or(std::cmp::Ordering::Equal));
        let (rw_c, rw_len, rw_hdg_raw) = match rw {
            Some(r) => (r.center, r.length_m, r.heading_deg),
            None => (xz_add(tw2, [1.0, 0.0], 420.0), 3000.0, 90.0),
        };
        // west-flow preference: land toward the heading closest to 270
        let rw_hdg = if ang_diff(rw_hdg_raw, 270.0).abs() <= ang_diff(rw_hdg_raw + 180.0, 270.0).abs() { rw_hdg_raw } else { (rw_hdg_raw + 180.0).rem_euclid(360.0) };
        let rw_dir = hdg_fwd(rw_hdg);
        let rw_a = xz_add(rw_c, rw_dir, -rw_len * 0.5);
        let rw_perp = hdg_rgt(rw_hdg);
        let rel = [tw2[0] - rw_c[0], tw2[1] - rw_c[1]];
        let lat = rel[0] * rw_perp[0] + rel[1] * rw_perp[1];
        let (rw_to_tw, rw_off) = if lat >= 0.0 { (rw_perp, lat) } else { ([-rw_perp[0], -rw_perp[1]], -lat) };
        // departure runway: nearest other runway roughly parallel to the primary
        let dep = ap
            .runways
            .iter()
            .filter(|r| !(r.center == rw_c) && ang_diff(r.heading_deg.rem_euclid(180.0), rw_hdg.rem_euclid(180.0)).abs() < 25.0)
            .min_by(|a, b| xz_dist(a.center, rw_c).partial_cmp(&xz_dist(b.center, rw_c)).unwrap_or(std::cmp::Ordering::Equal));
        let (dep_a, dep_len) = match dep {
            Some(r) => (xz_add(r.center, rw_dir, -r.length_m * 0.5), r.length_m),
            None => (xz_add(rw_a, rw_dir, rw_len * 0.55), rw_len * 0.45),
        };
        // airfield centre
        let (mut sx, mut sz, mut sw) = (0.0, 0.0, 0.0);
        for r in ap.runways {
            sx += r.center[0] * r.length_m;
            sz += r.center[1] * r.length_m;
            sw += r.length_m;
        }
        let air_c = if sw > 1.0 { [sx / sw, sz / sw] } else { rw_c };
        let (air_b, air_dist) = if xz_dist(air_c, tw2) > 5.0 {
            (hdg_of([air_c[0] - tw2[0], air_c[1] - tw2[1]]).rem_euclid(360.0), xz_dist(air_c, tw2))
        } else {
            (0.0, 5.0)
        };
        // best "concourse-like" terminal: long, reasonably close to the tower (def footprints can be huge blobs)
        let term = ap
            .terminals
            .iter()
            .filter(|tm| !matches!(tm.style, TerminalStyle::ThemeBuilding))
            .max_by(|a, b| {
                let score = |tm: &crate::data::airports::TerminalDef| {
                    let d = xz_dist(tm.center, tw2);
                    tm.size[0] * tm.size[2].min(140.0) / (1.0 + d / 700.0)
                };
                score(a).partial_cmp(&score(b)).unwrap_or(std::cmp::Ordering::Equal)
            });
        let (term_c, term_len, term_name) = match term {
            Some(tm) => (tm.center, tm.size[0].max(30.0), tm.name),
            None => (xz_add(tw2, [1.0, 0.0], -260.0), 220.0, "MAIN TERMINAL"),
        };
        // gate (stand) nearest to the tower
        let mut best: Option<(f32, [f32; 2], f32)> = None;
        let mut gate_count = 0;
        for g in ap.gate_nodes() {
            gate_count += 1;
            let d = xz_dist(g.pos, tw2);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, g.pos, g.heading_deg));
            }
        }
        let (gate, gate_fwd) = match best {
            Some((_, p, h)) => (p, hdg_fwd(h)),
            None => (xz_add(tw2, hdg_fwd(air_b), 70.0), hdg_fwd(air_b + 180.0)),
        };
        Stage {
            icao: ap.icao,
            tw: t.pos,
            cab_y: t.cab_height_m,
            cab_r: t.cab_radius_m.max(4.8),
            air_c,
            air_b,
            air_dist,
            term_c,
            term_len,
            term_name,
            gate,
            gate_fwd,
            gate_count,
            rw_c,
            rw_dir,
            rw_a,
            rw_perp,
            rw_len,
            rw_hdg,
            rw_to_tw,
            rw_off,
            dep_a,
            dep_len,
            solids: solids_for(ap),
            memo: Mutex::new(HashMap::new()),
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

/// Arrival that flares and lands on the shot's runway; touches down at `t_td` nominal seconds. Everything is a smooth
/// function of time (no pitch steps at touchdown).
fn landing_plane(st: &Stage, tt: f32, t_td: f32) -> PropAircraft {
    let v = 68.0;
    let dt = tt - t_td;
    let touch_s = st.touch_s();
    let (s, alt, pitch, rollout) = if dt < 0.0 {
        let x = -dt * v;
        let flare = 0.35 + 0.65 * (x / 220.0).min(1.0);
        (touch_s - x, x * 0.0524 * flare, lerp(3.4, 2.6, smootherstep(x / 220.0)), false)
    } else {
        let tb = dt.min(15.6);
        let s = touch_s + v * tb - 1.6 * tb * tb + (dt - tb) * 18.0;
        (s, 0.0, lerp(3.4, -0.2, ease_out(dt / 2.4)), true)
    };
    let p = xz_add(st.rw_a, st.rw_dir, s);
    PropAircraft {
        pos: [p[0], alt, p[1]],
        hdg: st.rw_hdg,
        pitch,
        bank: if rollout { 0.0 } else { (tt * 0.6).sin() * 0.9 * smootherstep(-dt / 3.0) },
        gear_down: true,
        heavy: false,
        seed: 3,
        rollout,
    }
}

/// Departure that rolls and climbs out on the neighbouring runway during the opening shots.
fn departing_plane(st: &Stage, tt: f32) -> PropAircraft {
    let a = 3.2;
    let v0 = 25.0;
    let v_rot = 74.0;
    let t_rot = (v_rot - v0) / a;
    let start_s = st.dep_len * 0.07;
    let (s, alt, pitch, gear) = if tt < t_rot {
        (start_s + v0 * tt + 0.5 * a * tt * tt, 0.0, 0.0, true)
    } else {
        let dt = tt - t_rot;
        let s0 = start_s + v0 * t_rot + 0.5 * a * t_rot * t_rot;
        let s = s0 + v_rot * dt + 1.2 * dt * dt;
        let alt = (dt * dt * 1.6).min(dt * 9.0);
        (s, alt, 11.0 * smootherstep(dt / 2.5), alt < 16.0)
    };
    let p = xz_add(st.dep_a, st.rw_dir, s);
    PropAircraft {
        pos: [p[0], alt, p[1]],
        hdg: st.rw_hdg,
        pitch,
        bank: 0.0,
        gear_down: gear,
        heavy: true,
        seed: 29,
        rollout: false,
    }
}

/// Ramp crew and a bag tractor train going about their business around the stand nearest the tower.
fn apron_crew(st: &Stage, tt: f32, look_at: Option<[f32; 2]>, props: &mut CutsceneProps) {
    let wave = look_at.is_some();
    let g = st.gate;
    let f = st.gate_fwd;
    let r = [-f[1], f[0]];
    let spots = [(14.0, 6.0), (6.0, -8.0), (-4.0, 10.0), (20.0, -4.0), (30.0, 12.0)];
    let shirts = [[1.0, 0.55, 0.05], [0.95, 0.85, 0.10], [0.95, 0.40, 0.10], [0.92, 0.90, 0.20], [1.0, 0.6, 0.1]];
    for (i, &(along, side)) in spots.iter().enumerate() {
        let w = (tt * 0.9 + i as f32 * 1.1).sin();
        let p = xz_add(xz_add(g, f, along + w * 0.5), r, side);
        props.crew.push(PropPerson {
            pos: p3(p, 0.0),
            hdg: match look_at {
                Some(a) => hdg_of([a[0] - p[0], a[1] - p[1]]),
                None => hdg_of([-f[0] * 0.8 + r[0] * 0.2, -f[1] * 0.8 + r[1] * 0.2]),
            },
            shirt: shirts[i % shirts.len()],
            bob: if wave { (tt * 2.2 + i as f32).sin().abs() * 0.22 } else { 0.0 },
            carrying: !wave && i == 2,
        });
    }
    // bag train creeping along the stand lead-in (linear, never wraps)
    let lane = -48.0 + tt * 2.6;
    let tractor = xz_add(xz_add(g, f, 38.0), r, lane);
    let hdg = hdg_of(r);
    props.vehicles.push(PropVehicle { model: "bag_tractor", pos: p3(tractor, 0.0), hdg, paint: [0.9, 0.9, 0.92] });
    for c in 1..=2 {
        let p = xz_add(tractor, r, -4.6 * c as f32);
        props.vehicles.push(PropVehicle { model: "bag_cart", pos: p3(p, 0.0), hdg, paint: [0.8, 0.8, 0.85] });
    }
}

// ------------------------------------------------------------------ entry: crew car ----

const ENTRY_TOUCHDOWN_SHOT: usize = 1;
const ENTRY_CAR_SHOT: usize = 2;
const CAR_OFFS: [f32; 12] = [0.0, 25.0, -25.0, 50.0, -50.0, 80.0, -80.0, 110.0, -110.0, 145.0, -145.0, 180.0];

/// A crew van that drives in to the foot of the tower and stops: bearing it arrives along, stop distance, run length.
struct CarPlan {
    b: f32,
    d0: f32,
    len: f32,
    side: f32,
}

fn car_plan(st: &Stage) -> CarPlan {
    let d0 = (st.cab_r * 3.6).max(34.0) + 22.0;
    let len = 24.0;
    let open = |p: [f32; 2]| st.solids.top_near(p[0], p[1], 7.0) < 2.5;
    let i = st.pick(10, CAR_OFFS.len(), &|i| {
        let b = st.air_b + CAR_OFFS[i];
        let mut c = 0.0;
        for j in 0..=8 {
            let d = d0 + (len + 90.0) * j as f32 / 8.0;
            let p = xz_add(st.tw2(), hdg_fwd(b), d);
            if !open(p) {
                c += if j <= 3 { 10.0 } else { 1.0 };
            }
        }
        // camera lives beside the stop point on either side; at least one side must be open
        let side_ok = [1.0f32, -1.0].iter().any(|s| open(xz_add(xz_add(st.tw2(), hdg_fwd(b), d0 + 3.0), hdg_rgt(b), 7.0 * s)));
        if !side_ok {
            c += 6.0;
        }
        c + st.sun_pen(b + 180.0) * 0.8 + 0.01 * i as f32
    });
    let b = st.air_b + CAR_OFFS[i];
    let side = if open(xz_add(xz_add(st.tw2(), hdg_fwd(b), d0 + 3.0), hdg_rgt(b), 7.0)) { 1.0 } else { -1.0 };
    CarPlan { b, d0, len, side }
}

/// Distance of the car from the tower axis at nominal time `tt`: constant speed in, then an ease-out stop (C1).
fn car_dist(plan: &CarPlan, tt: f32) -> f32 {
    let (t0, dur) = shot_window(ENTRY_SHOTS, ENTRY_CAR_SHOT);
    let k = (tt - t0) / dur;
    let v0 = 2.0 * plan.len / dur;
    if k < 0.0 {
        plan.d0 + plan.len + v0 * (-k * dur)
    } else if k < 1.0 {
        plan.d0 + plan.len * (1.0 - k) * (1.0 - k)
    } else {
        plan.d0
    }
}

fn car_prop(st: &Stage, tt: f32) -> PropVehicle {
    let plan = car_plan(st);
    let d = car_dist(&plan, tt);
    let p = xz_add(st.tw2(), hdg_fwd(plan.b), d);
    PropVehicle { model: "shuttle_van", pos: p3(p, 0.0), hdg: plan.b + 180.0, paint: [0.94, 0.95, 0.97] }
}

// ------------------------------------------------------------------ shuttle route ----

/// Drivable route between two towers, planned around surveyed buildings and runways, sampled every 3 m.
struct Route {
    pts: Vec<[f32; 2]>,
    len: f32,
}

const ROUTE_STEP: f32 = 3.0;

impl Route {
    fn at(&self, s: f32) -> ([f32; 2], f32) {
        let f = (s / ROUTE_STEP).clamp(0.0, (self.pts.len() - 1) as f32);
        let i = (f.floor() as usize).min(self.pts.len() - 2);
        let t = f - i as f32;
        let p = [lerp(self.pts[i][0], self.pts[i + 1][0], t), lerp(self.pts[i][1], self.pts[i + 1][1], t)];
        // heading from a window around the point so corners turn smoothly; blended between
        // neighbouring samples so it never steps as the van crosses a resample point
        let last = self.pts.len() - 1;
        let h_at = |k: usize| -> f32 {
            let a = self.pts[k.saturating_sub(3).min(last)];
            let b = self.pts[(k + 4).min(last)];
            let d = [b[0] - a[0], b[1] - a[1]];
            if d[0] * d[0] + d[1] * d[1] > 0.01 { hdg_of(d) } else { 0.0 }
        };
        let hdg = lerp_ang(h_at(i), h_at(i + 1), t);
        (p, hdg)
    }
}

fn on_runway(ap: &AirportDef, p: [f32; 2], margin: f32) -> bool {
    ap.runways.iter().any(|r| {
        let d = hdg_fwd(r.heading_deg);
        let n = hdg_rgt(r.heading_deg);
        let rel = [p[0] - r.center[0], p[1] - r.center[1]];
        (rel[0] * d[0] + rel[1] * d[1]).abs() < r.length_m * 0.5 + margin && (rel[0] * n[0] + rel[1] * n[1]).abs() < r.width_m * 0.5 + margin
    })
}

fn route_free_r(sol: &Solids, ap: &AirportDef, p: [f32; 2], r: f32) -> bool {
    sol.top_near(p[0], p[1], r) < 3.0 && !on_runway(ap, p, 30.0)
}

fn route_free(sol: &Solids, ap: &AirportDef, p: [f32; 2]) -> bool {
    route_free_r(sol, ap, p, 9.0)
}

/// Candidate spots beside a tower where the crew van waits / arrives, nearest to `toward` first (clear ring positions).
fn van_spots(sol: &Solids, ap: &AirportDef, tw: &crate::data::airports::TowerDef, toward: f32) -> Vec<[f32; 2]> {
    let c = [tw.pos[0], tw.pos[2]];
    let mut out = Vec::new();
    for r in [tw.cab_radius_m + 9.0, tw.cab_radius_m + 15.0, tw.cab_radius_m + 24.0, tw.cab_radius_m + 38.0] {
        for off in [0.0f32, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0, 130.0, -130.0, 180.0] {
            let p = xz_add(c, hdg_fwd(toward + off), r);
            if route_free(sol, ap, p) {
                out.push(p);
            }
        }
    }
    if out.is_empty() {
        out.push(xz_add(c, hdg_fwd(toward), tw.cab_radius_m + 9.0));
    }
    out
}

fn plan_route_r(sol: &Solids, ap: &AirportDef, a: [f32; 2], b: [f32; 2], clr: f32) -> Option<Vec<[f32; 2]>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let pad = 450.0;
    let (min_x, max_x) = (a[0].min(b[0]) - pad, a[0].max(b[0]) + pad);
    let (min_z, max_z) = (a[1].min(b[1]) - pad, a[1].max(b[1]) + pad);
    let mut cell = 18.0f32;
    while ((max_x - min_x) / cell) * ((max_z - min_z) / cell) > 90_000.0 {
        cell *= 1.4;
    }
    let nx = ((max_x - min_x) / cell).ceil() as i32 + 1;
    let nz = ((max_z - min_z) / cell).ceil() as i32 + 1;
    let to_cell = |p: [f32; 2]| (((p[0] - min_x) / cell) as i32, ((p[1] - min_z) / cell) as i32);
    let centre = |c: (i32, i32)| [min_x + (c.0 as f32 + 0.5) * cell, min_z + (c.1 as f32 + 0.5) * cell];
    let (sc, gc) = (to_cell(a), to_cell(b));
    let mut blocked: HashMap<(i32, i32), bool> = HashMap::new();
    let is_blocked = |c: (i32, i32), blocked: &mut HashMap<(i32, i32), bool>| -> bool {
        if c == sc || c == gc || xz_dist(centre(c), a) < 14.0 || xz_dist(centre(c), b) < 14.0 {
            return false;
        }
        *blocked.entry(c).or_insert_with(|| !route_free_r(sol, ap, centre(c), clr))
    };
    let h = |c: (i32, i32)| (((c.0 - gc.0).pow(2) + (c.1 - gc.1).pow(2)) as f32).sqrt();
    let key = |f: f32| (f * 64.0) as u32;
    let mut open = BinaryHeap::new();
    let mut g_cost: HashMap<(i32, i32), f32> = HashMap::new();
    let mut from: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    g_cost.insert(sc, 0.0);
    open.push(Reverse((key(h(sc)), sc.0, sc.1)));
    let mut found = false;
    let mut best_cell = (sc, h(sc));
    let mut guard = 0;
    while let Some(Reverse((_, cx, cz))) = open.pop() {
        guard += 1;
        if guard > 400_000 {
            break;
        }
        let cur = (cx, cz);
        if h(cur) < best_cell.1 {
            best_cell = (cur, h(cur));
        }
        if cur == gc {
            found = true;
            break;
        }
        let gc0 = g_cost[&cur];
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let n = (cx + dx, cz + dz);
                if n.0 < 0 || n.1 < 0 || n.0 >= nx || n.1 >= nz || is_blocked(n, &mut blocked) {
                    continue;
                }
                let step = if dx != 0 && dz != 0 { 1.414 } else { 1.0 };
                let c = centre(n);
                let ng = gc0 + step * if sol.tree_free(c[0], c[1]) { 1.0 } else { 1.6 }; // favour roads, taxiways and apron over lawns and trees
                if g_cost.get(&n).map_or(true, |&o| ng < o) {
                    g_cost.insert(n, ng);
                    from.insert(n, cur);
                    open.push(Reverse((key(ng + h(n)), n.0, n.1)));
                }
            }
        }
    }
    let goal = if found {
        gc
    } else if best_cell.1 * cell < 220.0 && best_cell.0 != sc {
        best_cell.0 // enclosed destination: drive as close as the apron allows
    } else {
        return None;
    };
    let mut cells = vec![goal];
    let mut cur = goal;
    while let Some(&p) = from.get(&cur) {
        cells.push(p);
        cur = p;
    }
    cells.reverse();
    let mut pts: Vec<[f32; 2]> = cells.iter().map(|&c| centre(c)).collect();
    pts[0] = a;
    if found {
        let last = pts.len() - 1;
        pts[last] = b;
    }
    // string-pull: keep only the corners the straight line cannot skip
    let seg_free = |p: [f32; 2], q: [f32; 2]| -> bool {
        let n = ((xz_dist(p, q) / 8.0).ceil() as usize).max(1);
        (0..=n).all(|i| {
            let t = i as f32 / n as f32;
            let m = [lerp(p[0], q[0], t), lerp(p[1], q[1], t)];
            route_free_r(sol, ap, m, clr) || xz_dist(m, a) < 14.0 || xz_dist(m, b) < 14.0
        })
    };
    let mut way = vec![pts[0]];
    let mut i = 0;
    while i < pts.len() - 1 {
        let mut j = pts.len() - 1;
        while j > i + 1 && !seg_free(pts[i], pts[j]) {
            j -= 1;
        }
        way.push(pts[j]);
        i = j;
    }
    Some(way)
}

fn route_for(ap: &AirportDef, from: usize, to: usize) -> Arc<Route> {
    static CACHE: OnceLock<Mutex<HashMap<(&'static str, usize, usize), Arc<Route>>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (ap.icao, from, to);
    if let Some(r) = m.lock().unwrap().get(&key) {
        return r.clone();
    }
    let n = ap.towers.len();
    let (t0, t1) = (&ap.towers[from % n], &ap.towers[to % n]);
    let sol = solids_for(ap);
    let b01 = hdg_of([t1.pos[0] - t0.pos[0], t1.pos[2] - t0.pos[2]]);
    let (sa, sb) = (van_spots(&sol, ap, t0, b01), van_spots(&sol, ap, t1, b01 + 180.0));
    let mut chosen: Option<([f32; 2], [f32; 2], Vec<[f32; 2]>)> = None;
    'search: for clr in [9.0f32, 5.0, 2.5] {
        for &a in sa.iter().take(6) {
            for &b in sb.iter().take(10) {
                if let Some(w) = plan_route_r(&sol, ap, a, b, clr) {
                    chosen = Some((a, b, w));
                    break 'search;
                }
            }
        }
    }
    let (a, b, way) = chosen.unwrap_or_else(|| (sa[0], sb[0], vec![sa[0], sb[0]]));
    let b = *way.last().unwrap_or(&b);
    // smooth the corners with a Catmull-Rom through the waypoints, then resample at a fixed arc length
    let ctrl: Vec<V3> = way.iter().map(|p| [p[0], 0.0, p[1]]).collect();
    let mut dense: Vec<[f32; 2]> = Vec::new();
    let samples = (ctrl.len() * 60).max(120);
    for i in 0..=samples {
        let p = spline(&ctrl, i as f32 / samples as f32);
        dense.push([p[0], p[2]]);
    }
    let mut pts = vec![dense[0]];
    let mut carry = 0.0;
    for w in dense.windows(2) {
        let seg_len = xz_dist(w[0], w[1]);
        let mut s = ROUTE_STEP - carry;
        while s <= seg_len {
            let t = s / seg_len.max(1e-4);
            pts.push([lerp(w[0][0], w[1][0], t), lerp(w[0][1], w[1][1], t)]);
            s += ROUTE_STEP;
        }
        carry = seg_len - (s - ROUTE_STEP);
    }
    if pts.len() < 3 {
        pts = vec![a, [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5], b];
    }
    let len = (pts.len() - 1) as f32 * ROUTE_STEP;
    let r = Arc::new(Route { pts, len });
    m.lock().unwrap().insert(key, r.clone());
    r
}

// shuttle shot times (nominal seconds): derived from SHUTTLE_SHOTS = 3.4, 3.0, 4.0, 3.0, 3.6, 2.8, 3.6
const SH_DEPART_T: f32 = 6.4; // van starts rolling (start of the low track)
const SH_MID_T: f32 = 10.4; // start of the mid-route overhead shot
const SH_OVERHEAD_T: f32 = 11.9;
const SH_STOP_T: f32 = 19.5; // van stands at the destination tower
const VAN_VMAX: f32 = 16.0;
const VAN_ACC: f32 = 2.6;
const VAN_DEC: f32 = 3.6;

/// Distance driven along the route at nominal time `tt`. Long routes are shown as a time-lapse: the van leaves at a
/// natural speed, is met mid-route, and arrives at a natural speed, with the cuts hiding the skips.
fn van_s(len: f32, tt: f32) -> f32 {
    let d_stop = VAN_VMAX * VAN_VMAX / (2.0 * VAN_DEC);
    let t_dec = SH_STOP_T - VAN_VMAX / VAN_DEC;
    if len < 520.0 {
        return len * smootherstep((tt - SH_DEPART_T) / (SH_STOP_T - SH_DEPART_T));
    }
    if tt < SH_DEPART_T {
        0.0
    } else if tt < SH_MID_T {
        let t = tt - SH_DEPART_T;
        let t_acc = VAN_VMAX / VAN_ACC;
        if t < t_acc {
            0.5 * VAN_ACC * t * t
        } else {
            0.5 * VAN_ACC * t_acc * t_acc + VAN_VMAX * (t - t_acc)
        }
    } else if tt < SH_MID_T + 3.0 {
        len * 0.5 + VAN_VMAX * (tt - SH_OVERHEAD_T)
    } else if tt < t_dec {
        len - d_stop - VAN_VMAX * (t_dec - tt)
    } else if tt < SH_STOP_T {
        len - 0.5 * VAN_DEC * (SH_STOP_T - tt) * (SH_STOP_T - tt)
    } else {
        len
    }
}

fn van_pose_at(ap: &AirportDef, from: usize, to: usize, tt: f32) -> (V3, f32) {
    let r = route_for(ap, from, to);
    let (p, hdg) = r.at(van_s(r.len, tt));
    ([p[0], 0.0, p[1]], hdg)
}

// ---------------------------------------------------------------------- ending ----

const ENDING_PASS_T: f32 = 20.5;
const FORMATION_SPEED: f32 = 80.0;

/// Heritage three-ship: straight, constant-speed pass parallel to the primary runway, abeam the cab at `ENDING_PASS_T`.
fn formation_at(st: &Stage, tt: f32) -> Vec<(V3, f32, f32)> {
    let lat = (st.rw_off * 0.5).clamp(60.0, 380.0);
    let d = st.rw_dir;
    let hdg = st.rw_hdg;
    let r = hdg_rgt(hdg);
    let abeam = xz_add(st.tw2(), st.rw_to_tw, -lat);
    let s = (tt - ENDING_PASS_T) * FORMATION_SPEED;
    let alt0 = (st.cab_y + 18.0).max(48.0);
    let alt = alt0 + (tt - ENDING_PASS_T) * 1.0;
    let lead = [abeam[0] + d[0] * s, alt, abeam[1] + d[1] * s];
    let bank = (tt * 0.45).sin() * 8.0;
    let breathe = (tt * 0.9).sin() * 1.2;
    let wing = |side: f32| -> V3 {
        [
            lead[0] + r[0] * (27.0 + breathe) * side - d[0] * 22.0,
            lead[1] - 3.2 + (tt * 0.8 + side).sin() * 0.5,
            lead[2] + r[1] * (27.0 + breathe) * side - d[1] * 22.0,
        ]
    };
    vec![(lead, hdg, bank), (wing(-1.0), hdg, bank * 0.85), (wing(1.0), hdg, bank * 0.85)]
}

fn lead_of(st: &Stage, tt: f32) -> V3 {
    formation_at(st, tt)[0].0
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
    shot!("DRONE SWEEP OVER THE FIELD \u{2022} 35MM", 5.5, Cut::Dip, entry_bay_sweep,
        |c| (format!("{} ({})", c.ap.name.to_uppercase(), c.ap.icao), format!("{}, {} \u{2014} {}", c.ap.city, c.ap.country, c.ap.famous_for)),
        &[Info::Airport, Info::Field, Info::Conditions], shake: 0.0, shimmer: 0.0, door: D0, title: true, end: false),
    shot!("RUNWAY TOUCHDOWN \u{2022} 85MM", 3.4, Cut::Dip, entry_touchdown,
        |c| (format!("RUNWAY {} \u{2014} TOUCHDOWN ZONE", c.ap.runways.first().map(|r| r.designator_a).unwrap_or("--")),
             "Heat haze boils off the concrete as an arrival flares and settles onto the numbers.".to_string()),
        &[Info::Runways, Info::Conditions], shake: 0.2, shimmer: 0.6, door: D0, title: false, end: false),
    shot!("RAMP CAR APPROACH \u{2022} 35MM", 3.6, Cut::Dip, entry_car,
        |c| (c.t.name.to_uppercase(), "The duty crew car rolls across the ramp toward the foot of the tower.".to_string()),
        &[Info::Gates], shake: 0.35, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("APRON GATE ROW \u{2022} 40MM", 2.6, Cut::Dip, entry_apron,
        |_| ("APRON \u{2014} GATE ROW".to_string(), "Ground crews turn the aircraft while bag trains roll along the stand lead-ins.".to_string()),
        &[], shake: 0.25, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("TOWER BASE LOOK-UP \u{2022} 18MM", 3.0, Cut::Dip, entry_base,
        |c| (c.t.name.to_uppercase(), format!("{:.0} m of concrete shaft separate the apron from the glass cab.", c.t.cab_height_m)),
        &[Info::Tower], shake: 0.1, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("SHAFT CRANE RISE \u{2022} 50MM", 2.8, Cut::Hard, entry_crane,
        |_| ("THE ASCENT".to_string(), "Past perimeter louvers and radar housings, up to the 360\u{b0} cab.".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CAB GLASS PUSH-IN \u{2022} 85\u{2192}35MM", 2.4, Cut::Hard, entry_glass,
        |_| ("THE CAB".to_string(), "Controllers already on position behind the glass \u{2014} the watch never stops.".to_string()),
        &[], shake: 0.1, shimmer: 0.0, door: [0.0, 1.0, 0.8], title: false, end: false),
    shot!("SHIFT CHANGE POV \u{2022} 24MM", 3.2, Cut::Dip, entry_step_out,
        |_| ("CONTROL TOWER CAB \u{2014} SHIFT CHANGE".to_string(), "Watch Commander at the desk, controllers waiting on position.".to_string()),
        &[Info::Conditions], shake: 0.3, shimmer: 0.0, door: [1.0, 1.0, 1.0], title: false, end: false),
    shot!("OVER-THE-SHOULDER \u{2022} 45MM", 2.8, Cut::Hard, entry_shoulder,
        |c| (format!("{} TOWER \u{2014} POSITION ACTIVE", c.ap.icao), "Shift briefed. STARS+ workstation online \u{2014} you have the tower.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: [1.0, 1.0, 1.0], title: false, end: false),
    shot!("RADAR CLOSE-UP \u{2192} STEADICAM \u{2022} 55MM", 3.6, Cut::Hard, entry_radar,
        |c| (format!("{} \u{2014} {}", c.ap.icao, c.ap.name.to_uppercase()), "Cleared in. Good luck, controller.".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: [1.0, 0.0, 1.0], title: true, end: false),
];

const SHUTTLE_SHOTS: &[ShotDef] = &[
    shot!("TOWER-TO-VAN CRANE DOWN \u{2022} 48MM", 3.4, Cut::Hard, shuttle_descent,
        |c| (format!("AIRSIDE SHUTTLE DISPATCH \u{2014} {}", c.ap.icao), format!("Descending {} to board the waiting airside crew van.", c.tw0.name)),
        &[Info::Tower], shake: 0.0, shimmer: 0.0, door: D0, title: true, end: false),
    shot!("VAN BOARDING ORBIT \u{2022} 35MM", 3.0, Cut::Dip, shuttle_boarding,
        |c| ("CREW VAN \u{2014} BOARDING".to_string(), format!("Badge check at the gate, then out across the ramp toward {}.", c.tw1.name)),
        &[Info::Conditions], shake: 0.1, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("APRON LOW TRACK \u{2022} 40MM", 4.0, Cut::Dip, shuttle_chase,
        |c| (format!("APRON TRANSFER \u{2192} {}", c.tw1.name.to_uppercase()), format!("Crossing the service lanes toward {}.", c.tw1.name)),
        &[Info::Gates], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("HEAVY OVERHEAD PASS \u{2022} 24MM", 3.0, Cut::Dip, shuttle_overhead,
        |_| ("HEAVY OVERHEAD".to_string(), "A widebody thunders low over the service road \u{2014} windows rattle.".to_string()),
        &[Info::Runways], shake: 0.0, shimmer: 0.3, door: D0, title: false, end: false),
    shot!("WINDSHIELD POV \u{2022} 40MM", 3.6, Cut::Dip, shuttle_windshield,
        |_| ("CLEAR OF ACTIVE TAXIWAYS".to_string(), "Rolling toward the destination tower base.".to_string()),
        &[], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("VAN ARRIVAL \u{2022} 55MM", 2.8, Cut::Hard, shuttle_arrival,
        |_| ("FINAL APPROACH TO THE BASE".to_string(), "Brakes settle the van; the shaft fills the sky.".to_string()),
        &[], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("DESTINATION ASCENT \u{2022} 52MM", 3.6, Cut::Dip, shuttle_ascent,
        |c| (format!("ARRIVING \u{2014} {}", c.tw1.name.to_uppercase()), format!("Express lift ascending {:.0} m to assume tower control.", c.tw1.cab_height_m)),
        &[], shake: 0.0, shimmer: 0.0, door: D0, title: false, end: false),
];

const ENDING_SHOTS: &[ShotDef] = &[
    shot!("HERITAGE FORMATION INBOUND \u{2022} 200MM", 4.5, Cut::Dip, ending_inbound,
        |_| ("CHIEF AIR TRAFFIC CONTROLLER".to_string(), "Three-ship formation inbound along the final corridor in your honor.".to_string()),
        &[Info::Airport, Info::Conditions], shake: 0.0, shimmer: 0.7, door: D0, title: true, end: false),
    shot!("RUNWAY-LEVEL HEAD-ON \u{2022} 85\u{2192}35MM", 5.5, Cut::Dip, ending_headon,
        |_| ("LOW PASS".to_string(), "Tower, Heritage flight \u{2014} the whole ramp feels this one.".to_string()),
        &[], shake: 0.0, shimmer: 0.2, door: D0, title: false, end: false),
    shot!("WINGMAN AIR-TO-AIR \u{2022} 50MM", 4.5, Cut::Dip, ending_wingman,
        |_| ("GRAND FINALE FLYOVER".to_string(), "Lead One: 'Tower, thank you for keeping every soul safe. Wings level!'".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("HIGH REAR CHASE \u{2022} 35MM", 3.5, Cut::Hard, ending_rear_chase,
        |c| (format!("{} \u{2014} FROM ABOVE", c.ap.icao), "Three ships, one heading \u{2014} the airport laid out beneath them.".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CONTROL CAB WIDE \u{2022} 24MM", 3.0, Cut::Dip, ending_cab_wide,
        |c| (format!("{} \u{2014} MISSION ACCOMPLISHED", c.ap.icao), "The watch team gathers at the glass as the jets thunder past the cab.".to_string()),
        &[Info::Tower], shake: 0.3, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("CAB SALUTE CLOSE-UP \u{2022} 85MM", 2.5, Cut::Hard, ending_salute,
        |c| (c.tower.colleagues.get(1).map(|x| x.name.to_uppercase()).unwrap_or_else(|| "WATCH TEAM".to_string()),
             "A silent salute as the formation rolls abeam.".to_string()),
        &[], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("RAMP CREWS LOOK UP \u{2022} 35MM", 3.0, Cut::Dip, ending_ramp,
        |_| ("RAMP SALUTE".to_string(), "Headsets off and hands raised \u{2014} the apron stops for a moment.".to_string()),
        &[Info::Gates], shake: 0.2, shimmer: 0.0, door: D0, title: false, end: false),
    shot!("FORMATION RECEDING \u{2022} 135MM", 4.0, Cut::Dip, ending_recede,
        |_| ("WINGS LEVEL".to_string(), "The heritage flight climbs into the golden haze and the watch is yours.".to_string()),
        &[Info::Runways], shake: 0.0, shimmer: 0.9, door: D0, title: false, end: false),
    shot!("HORIZON PULL-BACK CRANE \u{2022} 28MM", 6.0, Cut::Dip, ending_pullback,
        |c| (format!("{} \u{2014} ALL 28 GLOBAL AIRPORTS UNLOCKED", c.ap.icao), "From Arctic Pajala to Atlanta's five runways \u{2014} the skies are yours.".to_string()),
        &[], shake: 0.0, shimmer: 0.0, door: D0, title: false, end: true),
];

// ------------------------------------------------------------------ camera helpers ----

fn pose(pos: V3, look: V3, fov: f32, roll: f32) -> CamPose {
    CamPose { pos, look, fov, roll }
}

/// Unit view vector for compass `yaw` and `pitch` (degrees).
fn dir_yp(yaw: f32, pitch: f32) -> V3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [y.sin() * p.cos(), p.sin(), -y.cos() * p.cos()]
}

fn tower_pt(st: &Stage, y: f32) -> V3 {
    [st.tw[0], y, st.tw[2]]
}

/// Cab-local (x, z) -> world position at eye height `eye` above the cab floor.
fn cab_pt(st: &Stage, x: f32, z: f32, eye: f32) -> V3 {
    [st.tw[0] + x, st.cab_y + eye, st.tw[2] + z]
}

const BEARING_OFFS: [f32; 7] = [0.0, 25.0, -25.0, 50.0, -50.0, 80.0, -80.0];

// ------------------------------------------------------------------ entry cameras ----

/// 1. Drone sweep from the airfield side: runways and apron in the foreground, the tower and terminal ahead, facing us.
fn entry_bay_sweep(c: &Ctx) -> CamPose {
    let st = c.st;
    const OFFS: [f32; 6] = [28.0, -28.0, 45.0, -45.0, 12.0, -12.0];
    let d0 = (st.air_dist * 1.1).max(650.0);
    let d1 = (st.air_dist * 0.75).max(420.0).max(d0 - 270.0);
    let y0 = (st.cab_y * 2.8).max(190.0);
    let y1 = (st.cab_y * 1.5).max(100.0).max(y0 - 80.0);
    let path = |i: usize, u: f32| -> V3 {
        let b = st.air_b + OFFS[i];
        let p0 = st.at(b, d0, y0);
        let p1 = st.at(b, d1, y1);
        let sway = hdg_rgt(b);
        let mid = [(p0[0] + p1[0]) * 0.5 + sway[0] * OFFS[i].signum() * -70.0, (p0[1] + p1[1]) * 0.5, (p0[2] + p1[2]) * 0.5 + sway[1] * OFFS[i].signum() * -70.0];
        spline(&[p0, mid, p1], u)
    };
    let i = st.pick(1, OFFS.len(), &|i| st.path_cost(&|u| path(i, u)) * 5.0 + st.sun_pen(st.air_b + OFFS[i] + 180.0) + 0.01 * i as f32);
    let pos = path(i, c.ks);
    let l0 = [lerp(st.tw[0], st.air_c[0], 0.62), 20.0, lerp(st.tw[2], st.air_c[1], 0.62)];
    let l1 = tower_pt(st, st.cab_y * 0.80);
    pose(pos, lerp3(l0, l1, c.ks), lerp(46.0, 36.0, c.ks), 0.0)
}

/// 2. Arrival touching down, framed across the runway at a calm 85 mm.
fn entry_touchdown(c: &Ctx) -> CamPose {
    let st = c.st;
    let (s0, d0) = shot_window(ENTRY_SHOTS, ENTRY_TOUCHDOWN_SHOT);
    let t_td = s0 + d0 * 0.52;
    const LATS: [f32; 6] = [190.0, 150.0, 240.0, -190.0, -150.0, -240.0];
    let cam_s = st.touch_s() + 55.0;
    let i = st.pick(2, LATS.len(), &|i| st.cam_cost(p3(st.rw_pt(cam_s, LATS[i]), 2.4)) * 3.0 + if LATS[i] < 0.0 { 0.5 } else { 0.0 } + 0.01 * i as f32);
    let pos = p3(st.rw_pt(cam_s, LATS[i]), lerp(2.2, 3.4, c.ks));
    let plane = |t: f32| -> V3 {
        let p = landing_plane(st, t, t_td).pos;
        [p[0], p[1] + 9.0, p[2]]
    };
    pose(pos, damp(&plane, c.tt, 0.10), lerp(26.0, 19.0, c.ks), 0.0)
}

/// 3. Crew car arrives at the foot of the tower; the camera trails it low and tilts up the shaft as it stops.
fn entry_car(c: &Ctx) -> CamPose {
    let st = c.st;
    let plan = car_plan(st);
    let dir = hdg_fwd(plan.b);
    let lat = hdg_rgt(plan.b);
    let d_car = car_dist(&plan, c.tt);
    let cam_d = d_car + lerp(15.0, 10.0, c.ks);
    let base = xz_add(xz_add(st.tw2(), dir, cam_d), lat, 3.5 * plan.side);
    let pos = p3(base, lerp(3.4, 2.6, c.ks));
    let car_p = xz_add(st.tw2(), dir, d_car);
    let e = seg(c.k, 0.35, 1.0);
    let look = lerp3([car_p[0], 1.8, car_p[1]], tower_pt(st, st.cab_y * 0.72), e);
    pose(pos, look, lerp(44.0, 50.0, e), 0.0)
}

/// 4. Slow dolly along the gate row nearest the tower.
fn entry_apron(c: &Ctx) -> CamPose {
    let st = c.st;
    let f = st.gate_fwd;
    let u = [-f[1], f[0]];
    const STANDS: [f32; 6] = [78.0, 60.0, 100.0, -78.0, -60.0, 130.0];
    let cam = |i: usize, run: f32| p3(xz_add(xz_add(st.gate, f, STANDS[i]), u, run), 3.0);
    let aim_at = |i: usize, run: f32| xz_add(xz_add(st.gate, f, -14.0), u, run * 0.45 + 30.0);
    let i = st.pick(4, STANDS.len(), &|i| {
        [-80.0f32, -40.0, 0.0, 40.0, 80.0]
            .iter()
            .map(|&r| {
                let p = cam(i, r);
                // the view must also run clear of walls: a facade filling the frame ruins the dolly
                let blocked = !st.solids.los_clear(p, p3(aim_at(i, r), 5.2), 0.5) || st.solids.top_near(p[0] + 0.0, p[2], 12.0) > 6.0;
                st.cam_cost(p) * 3.0 + if blocked { 2.0 } else { 0.0 }
            })
            .sum::<f32>()
            + 0.01 * i as f32
    });
    let run = lerp(-80.0, 80.0, c.ks);
    let pos = p3(xz_add(xz_add(st.gate, f, STANDS[i]), u, run), lerp(2.4, 3.4, c.ks));
    let aim = xz_add(xz_add(st.gate, f, -14.0), u, run * 0.45 + 30.0);
    pose(pos, p3(aim, 5.2), lerp(36.0, 40.0, c.ks), 0.0)
}

const BASE_R: f32 = 4.0;

/// Bearing of the tower-base camera: airfield side, clear of buildings.
fn base_bearing(st: &Stage) -> f32 {
    let d5 = (st.cab_r * BASE_R).max(34.0);
    let roof = st.solids.top_near(st.tw[0], st.tw[2], 2.0);
    let i = st.pick(5, BEARING_OFFS.len(), &|i| {
        let b = st.air_b + BEARING_OFFS[i];
        // score the whole path of the look-up / crane start, at the radius the camera really uses
        let r0 = d5 + roof * 1.2;
        (st.cam_cost(st.at(b, r0, 1.6)) + st.cam_cost(st.at(b, r0 - 2.0, 2.1)) + st.cam_cost(st.at(b, r0 - 4.0, 2.6))) * 4.0 + st.sun_pen(b + 180.0) * 0.5 + 0.01 * i as f32
    });
    st.air_b + BEARING_OFFS[i]
}

/// 5. Look-up at the base of the shaft from the airfield side.
fn entry_base(c: &Ctx) -> CamPose {
    let st = c.st;
    let d5 = (st.cab_r * BASE_R).max(34.0);
    let b = base_bearing(st);
    let roof = st.solids.top_near(st.tw[0], st.tw[2], 2.0);
    let pos = st.at(b, d5 - 4.0 * c.ks + roof * 1.2, lerp(1.6, 2.6, c.ks));
    let look = tower_pt(st, lerp(roof + 10.0, st.cab_y * 0.78, c.ks));
    pose(pos, look, lerp(64.0, 54.0, c.ks), 0.0)
}

/// 6. The camera lifts off from where the look-up ended and cranes up the shaft to the cab, arcing slowly round it.
fn entry_crane(c: &Ctx) -> CamPose {
    let st = c.st;
    let d5 = (st.cab_r * BASE_R).max(34.0);
    let b = base_bearing(st);
    let rise = smootherstep(c.k);
    let roof = st.solids.top_near(st.tw[0], st.tw[2], 2.0);
    let r = lerp(d5 - 4.0 + roof * 1.2, st.cab_r * 2.6 + 6.0, rise);
    let pos = st.at(b + 18.0 * rise, r, lerp(2.6, st.cab_y + 3.0, rise));
    let look = tower_pt(st, lerp(st.cab_y * 0.78, st.cab_y + 1.2, rise));
    pose(pos, look, lerp(54.0, 40.0, rise), 0.0)
}

/// 7. Push in on the cab from outside the glass.
fn entry_glass(c: &Ctx) -> CamPose {
    let st = c.st;
    let b = base_bearing(st) + 18.0;
    let pos = st.at(b, lerp(st.cab_r * 2.4, st.cab_r * 1.9, c.ks), st.cab_y + lerp(2.4, 1.8, c.ks));
    pose(pos, tower_pt(st, st.cab_y + 1.3), lerp(30.0, 44.0, c.ks), 0.0)
}

/// 8. Shift change: Steadicam POV past the watch commander's desk into the cab, the airfield dead ahead.
fn entry_step_out(c: &Ctx) -> CamPose {
    let st = c.st;
    let yaw_d = c.tower.default_yaw_deg;
    let z = lerp(2.9, 0.9, c.ks);
    let pos = cab_pt(st, 0.0, z, 1.68);
    let yaw = lerp_ang(yaw_d - 38.0, yaw_d, c.ks);
    let look = v_add(pos, v_mul(dir_yp(yaw, lerp(-3.0, -6.5, c.ks)), 10.0));
    pose(pos, look, lerp(56.0, 60.0, c.ks), 0.0)
}

/// 9. Over the shoulder of the local controller, looking out along the runway.
fn entry_shoulder(c: &Ctx) -> CamPose {
    let st = c.st;
    let col = c.tower.colleagues.get(1).or_else(|| c.tower.colleagues.first());
    let (cx, cz, yaw) = col.map(|x| (x.base_pos[0], x.base_pos[2], x.yaw_deg)).unwrap_or((3.0, -4.6, 25.0));
    let f = hdg_fwd(yaw);
    let r = hdg_rgt(yaw);
    let back = lerp(1.4, 1.15, c.ks);
    let side = lerp(0.62, 0.20, c.ks);
    let pos = cab_pt(st, cx - f[0] * back + r[0] * side, cz - f[1] * back + r[1] * side, 1.62);
    let look = v_add(pos, v_mul(dir_yp(lerp_ang(yaw, c.tower.default_yaw_deg, 0.65), -3.5), 12.0));
    pose(pos, look, lerp(46.0, 40.0, c.ks), 0.0)
}

/// 10. Close-up on the radar scope, then the camera eases back and up into the exact gameplay eye point.
fn entry_radar(c: &Ctx) -> CamPose {
    let st = c.st;
    let edge_r = (c.t.cab_radius_m * 0.84).max(4.4);
    let ply = c.tower.player_local_pos;
    let target = cab_pt(st, ply[0], ply[2], 1.68);
    let pc_pos = cab_pt(st, 0.0, -(edge_r - 0.88), 1.08);
    let hold = seg(c.k, 0.0, 0.12) * 0.18;
    let pc_pos = [pc_pos[0], pc_pos[1], pc_pos[2] + 0.18 - hold];
    let e = seg(c.k, 0.14, 1.0);
    let pos = lerp3(pc_pos, target, e);
    let yaw = lerp_ang(0.0, c.tower.yaw_deg, e);
    let pit = lerp(-3.5, c.tower.pitch_deg, e);
    let look = v_add(pos, v_mul(dir_yp(yaw, pit), 10.0));
    let fov = if e <= 0.0 { lerp(36.0, 31.0, seg(c.k, 0.0, 0.14)) } else { lerp(31.0, 62.0, e) };
    pose(pos, look, fov, 0.0)
}

// ---------------------------------------------------------------- shuttle cameras ----

/// Look point that swings from aiming at `a` to aiming at `b` by angle (blending the points themselves
/// whips the view when the camera passes close to the line between them).
fn swing_aim(pos: V3, a: V3, b: V3, e: f32) -> V3 {
    let da = v_norm(v_sub(a, pos));
    let db = v_norm(v_sub(b, pos));
    let dot = (da[0] * db[0] + da[1] * db[1] + da[2] * db[2]).clamp(-1.0, 1.0);
    let th = dot.acos();
    // spherical interpolation: constant angular rate, and no flip of direction when the aims are nearly opposite
    let (wa, wb) = if th < 1e-3 { (1.0 - e, e) } else { (((1.0 - e) * th).sin() / th.sin(), (e * th).sin() / th.sin()) };
    let d = v_norm([da[0] * wa + db[0] * wb, da[1] * wa + db[1] * wb, da[2] * wa + db[2] * wb]);
    v_add(pos, v_mul(d, 30.0))
}

fn van_frame(c: &Ctx, tt: f32) -> (V3, [f32; 2], [f32; 2]) {
    let (vp, vh) = van_pose_at(c.ap, c.from_idx, c.to_idx, tt);
    (vp, hdg_fwd(vh), hdg_rgt(vh))
}

fn ground_cost(st: &Stage, p: V3, r_keep: f32, tower: [f32; 2]) -> f32 {
    let mut c = st.cam_cost(p);
    if xz_dist([p[0], p[2]], tower) < r_keep && p[1] < 60.0 {
        c += 4.0;
    }
    c
}

/// 1. Crane down from the cab to the waiting van.
fn shuttle_descent(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c, c.tt);
    let from_t = c.tw0;
    let st = c.st;
    let cab_r = from_t.cab_radius_m.max(4.8);
    const SIDES: [(f32, f32); 4] = [(1.0, 20.0), (-1.0, 20.0), (1.0, 15.0), (-1.0, 15.0)];
    let end = |i: usize| [vp[0] + vr[0] * SIDES[i].0 * SIDES[i].1 - vf[0] * 8.0, 4.5, vp[2] + vr[1] * SIDES[i].0 * SIDES[i].1 - vf[1] * 8.0];
    let i = st.pick(20, SIDES.len(), &|i| ground_cost(st, end(i), cab_r * 0.9, [from_t.pos[0], from_t.pos[2]]) * 3.0 + 0.01 * i as f32);
    let e = end(i);
    // the crane starts on the same side of the van as it ends, so the van is never passed straight underneath
    let sb = hdg_of([e[0] - from_t.pos[0], e[2] - from_t.pos[2]]);
    let sr = (cab_r * 2.6).max(36.0);
    let start = [from_t.pos[0] + hdg_fwd(sb)[0] * sr, from_t.cab_height_m + 2.0, from_t.pos[2] + hdg_fwd(sb)[1] * sr];
    let mid = [lerp(start[0], e[0], 0.5), lerp(start[1], e[1], 0.5) + 6.0, lerp(start[2], e[2], 0.5)];
    let pos = spline(&[start, mid, e], c.ks);
    let look = {
        // open on the horizon beyond the van (a view out over the apron), then tilt down onto the crew as the crane descends
        // (fixed bearing from the crane's start, so the opening view does not whip as the camera nears the van)
        let (dx, dz) = (vp[0] - start[0], vp[2] - start[2]);
        let dl = (dx * dx + dz * dz).sqrt().max(1.0);
        let far = [pos[0] + dx / dl * 220.0, pos[1] - 12.0, pos[2] + dz / dl * 220.0];
        swing_aim(pos, far, [vp[0] + vf[0] * 4.0, 1.4, vp[2] + vf[1] * 4.0], seg(c.k, 0.1, 1.0))
    };
    pose(pos, look, lerp(50.0, 40.0, c.ks), 0.0)
}

/// 2. Slow orbit of the stationary van as the crew board.
fn shuttle_boarding(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c, c.tt);
    let st = c.st;
    let tw = [c.tw0.pos[0], c.tw0.pos[2]];
    let make = |sgn: f32, rad: f32, u: f32| -> V3 {
        let a = lerp(-0.7, 1.6, u) * sgn;
        let d = [vr[0] * a.sin() + vf[0] * a.cos(), vr[1] * a.sin() + vf[1] * a.cos()];
        let r = lerp(10.5, 7.5, u) * rad;
        [vp[0] + d[0] * r, lerp(1.3, 2.4, u), vp[2] + d[1] * r]
    };
    const OPTS: [(f32, f32); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, 0.7), (-1.0, 0.7)];
    let i = st.pick(21, OPTS.len(), &|i| (0..=6).map(|j| ground_cost(st, make(OPTS[i].0, OPTS[i].1, j as f32 / 6.0), c.tw0.cab_radius_m * 0.9, tw)).sum::<f32>() * 3.0 + 0.01 * i as f32);
    let pos = make(OPTS[i].0, OPTS[i].1, c.ks);
    pose(pos, [vp[0] + vf[0] * 0.5, 1.4, vp[2] + vf[1] * 0.5], lerp(34.0, 42.0, c.ks), 0.0)
}

/// 3. Low track behind the van as it pulls away, the way ahead (and the destination) beyond it.
fn shuttle_chase(c: &Ctx) -> CamPose {
    let (vp, vf, vr) = van_frame(c, c.tt);
    let st = c.st;
    let tw = [c.tw0.pos[0], c.tw0.pos[2]];
    let make = |side: f32, u: f32| -> V3 { [vp[0] - vf[0] * lerp(9.0, 13.0, u) + vr[0] * side * lerp(4.5, 7.0, u), 1.4, vp[2] - vf[1] * lerp(9.0, 13.0, u) + vr[1] * side * lerp(4.5, 7.0, u)] };
    let i = st.pick(22, 2, &|i| {
        let s = if i == 0 { 1.0 } else { -1.0 };
        (0..=4).map(|j| ground_cost(st, make(s, j as f32 / 4.0), c.tw0.cab_radius_m * 0.9, tw)).sum::<f32>() * 3.0
    });
    let side = if i == 0 { 1.0 } else { -1.0 };
    let pos = make(side, c.ks);
    let look = [vp[0] + vf[0] * 3.0, 1.6, vp[2] + vf[1] * 3.0];
    pose(pos, look, lerp(36.0, 42.0, c.ks), 0.0)
}

/// Camera spot and plane position for the overhead shot: the widebody is on short final, passing 60 m to the side.
fn overhead_plane(ap: &AirportDef, st: &Stage, from: usize, to: usize, t: f32) -> (V3, V3) {
    let (vp, vh) = van_pose_at(ap, from, to, SH_OVERHEAD_T);
    let vr = hdg_rgt(vh);
    let cam = [vp[0] + vr[0] * 24.0, 1.4, vp[2] + vr[1] * 24.0];
    let fwd = st.rw_dir;
    let lat = [-fwd[1], fwd[0]];
    let abeam = [cam[0] + lat[0] * 60.0, cam[2] + lat[1] * 60.0];
    let dt = t - SH_OVERHEAD_T;
    let p = xz_add(abeam, fwd, dt * 66.0);
    (cam, [p[0], 66.0 - dt * 1.5, p[1]])
}

fn shuttle_plane(c: &Ctx, t: f32) -> (V3, V3) {
    overhead_plane(c.ap, c.st, c.from_idx, c.to_idx, t)
}

/// 4. Heavy overhead pass: roadside camera, wide lens, the widebody crossing the sky.
fn shuttle_overhead(c: &Ctx) -> CamPose {
    let (cam, _) = shuttle_plane(c, c.tt);
    let f = |t: f32| shuttle_plane(c, t).1;
    pose(cam, damp(&f, c.tt, 0.12), lerp(40.0, 54.0, c.ks), 0.0)
}

/// 5. Windshield POV: the destination tower grows ahead.
fn shuttle_windshield(c: &Ctx) -> CamPose {
    let (vp, vf, _) = van_frame(c, c.tt);
    let pos = [vp[0] + vf[0] * 1.3, 2.1, vp[2] + vf[1] * 1.3];
    let tp = [c.tw1.pos[0], c.tw1.pos[2]];
    let to_t = hdg_of([tp[0] - pos[0], tp[1] - pos[2]]);
    // Low-passed van heading: the driver's eye anticipates and settles into corners.
    let mut avg = [0.0f32; 2];
    for i in 0..=12 {
        let (_, f, _) = van_frame(c, (c.tt + (i as f32 - 6.0) * 0.12).max(SH_MID_T + 3.0)); // never sample across the time-lapse jump
        avg = [avg[0] + f[0], avg[1] + f[1]];
    }
    let van_h = if avg[0].abs() + avg[1].abs() > 1e-3 { hdg_of(avg) } else { hdg_of(vf) };
    let yaw = lerp_ang(van_h, to_t, seg(c.k, 0.0, 0.8));
    let dist = xz_dist([pos[0], pos[2]], tp).max(8.0);
    let pit = (((c.tw1.cab_height_m * lerp(0.25, 0.8, c.ks)) - pos[1]) / dist).atan().to_degrees().clamp(-2.0, 62.0);
    pose(pos, v_add(pos, v_mul(dir_yp(yaw, pit), 20.0)), lerp(60.0, 52.0, c.ks), 0.0)
}

/// 6. Van arrives at the base; the camera waits beside the stop point and tilts up the shaft.
fn shuttle_arrival(c: &Ctx) -> CamPose {
    let (vp, _, _) = van_frame(c, c.tt);
    let (sp, sf, sr) = van_frame(c, SH_STOP_T);
    let st = c.st1;
    let tower_mid = [c.tw1.pos[0], c.tw1.cab_height_m * 0.5, c.tw1.pos[2]];
    // a fixed camera beside the stop point: the van drives into frame, parks, and the view swings up to the tower
    const FWD: [f32; 3] = [6.0, 14.0, -2.0];
    const SIDE: [f32; 4] = [8.0, -8.0, 13.0, -13.0];
    let make = |i: usize| -> V3 { [sp[0] + sf[0] * FWD[i / 4] + sr[0] * SIDE[i % 4], 1.25, sp[2] + sf[1] * FWD[i / 4] + sr[1] * SIDE[i % 4]] };
    let i = st.pick(23, FWD.len() * SIDE.len(), &|i| {
        let pos = make(i);
        let mut cost = st.cam_cost(pos) * 3.0;
        let mut foliage = 0.0;
        for (tgt, n_max) in [([sp[0], 1.3, sp[2]], 8usize), (tower_mid, 8usize)] {
            let d = v_sub(tgt, pos);
            let dl = v_len(d).max(1.0);
            for k in 1..=n_max {
                let q = v_add(pos, v_mul(d, (k as f32 * 2.5 / dl).min(1.0)));
                if !st.solids.tree_free(q[0], q[2]) {
                    foliage += 1.0;
                }
            }
        }
        cost += foliage * 0.35;
        if !st.solids.los_clear(pos, tower_mid, 1.0) {
            cost += 2.0;
        }
        cost + 0.02 * i as f32
    });
    let pos = make(i);
    let e = seg(c.k, 0.04, 1.0);
    // swing between the two aims by angle (not by blending points, which whips past the camera)
    let look = swing_aim(pos, [vp[0], 1.3, vp[2]], tower_mid, e);
    pose(pos, look, lerp(32.0, 46.0, e), 0.0)
}

/// 7. Destination ascent: crane up the shaft to the cab.
fn shuttle_ascent(c: &Ctx) -> CamPose {
    let to_t = c.tw1;
    let st = c.st1;
    let cab_r = to_t.cab_radius_m.max(4.8);
    let (vp, _, _) = van_frame(c, SH_STOP_T);
    let b0 = hdg_of([vp[0] - to_t.pos[0], vp[2] - to_t.pos[2]]);
    const RS: [f32; 3] = [1.0, 1.7, 2.6];
    let spot = |i: usize| -> [f32; 2] { xz_add(st.tw2(), hdg_fwd(b0 + BEARING_OFFS[i % BEARING_OFFS.len()]), cab_r * 3.6 * RS[i / BEARING_OFFS.len()]) };
    let top_at = |i: usize| st.solids.top_near(spot(i)[0], spot(i)[1], 6.0);
    let i = st.pick(24, BEARING_OFFS.len() * RS.len(), &|i| top_at(i) * 0.3 + (i / BEARING_OFFS.len()) as f32 * 0.4 + 0.01 * i as f32);
    let b = b0 + BEARING_OFFS[i % BEARING_OFFS.len()];
    let r0 = cab_r * 3.6 * RS[i / BEARING_OFFS.len()];
    let y0 = (top_at(i) + 2.5).max(2.4);
    let rise = c.ks;
    let pos = st.at(b + 18.0 * rise, lerp(r0, cab_r * 2.6 + 6.0, rise), lerp(y0, to_t.cab_height_m + 3.0, rise));
    let look = tower_pt(st, lerp(to_t.cab_height_m * 0.55, to_t.cab_height_m + 1.2, rise));
    pose(pos, look, lerp(62.0, 42.0, rise), 0.0)
}

// ----------------------------------------------------------------- ending cameras ----

const INBOUND_R: f32 = 3.2;

/// 1. Long lens from just outside the cab balcony, tracking the three-ship as it comes down the line.
fn ending_inbound(c: &Ctx) -> CamPose {
    let st = c.st;
    let b = hdg_of(v_sub_xz(lead_of(st, ENDING_PASS_T - 3.0), st.tw));
    let pos = st.at(b, st.cab_r + INBOUND_R, st.cab_y + 1.6);
    let f = |t: f32| lead_of(st, t);
    pose(pos, damp(&f, c.tt, 0.10), lerp(12.0, 20.0, c.ks), 0.0)
}

fn v_sub_xz(a: V3, b: V3) -> [f32; 2] {
    [a[0] - b[0], a[2] - b[2]]
}

/// 2. Runway level, dead ahead of the formation; it grows, then screams past.
fn ending_headon(c: &Ctx) -> CamPose {
    let st = c.st;
    let abeam = xz_add(st.tw2(), st.rw_to_tw, -(st.rw_off * 0.5).clamp(60.0, 380.0));
    let s_cam = (10.0 - ENDING_PASS_T) * FORMATION_SPEED + 300.0;
    const LATS: [f32; 6] = [200.0, -200.0, 130.0, -130.0, 280.0, -280.0];
    let base = |i: usize| xz_add(xz_add(abeam, st.rw_dir, s_cam), st.rw_to_tw, LATS[i]);
    let i = st.pick(40, LATS.len(), &|i| st.cam_cost(p3(base(i), 1.9)) * 3.0 + 0.01 * i as f32);
    let pos = p3(base(i), lerp(1.9, 2.4, c.ks));
    let f = |t: f32| lead_of(st, t);
    pose(pos, damp(&f, c.tt, 0.09), lerp(26.0, 44.0, smootherstep(c.k)), 0.0)
}

/// 3. Wingman air-to-air from the outboard side so the airfield and tower sit behind the lead ship.
fn ending_wingman(c: &Ctx) -> CamPose {
    let st = c.st;
    let lead = lead_of(st, c.tt);
    let out = [-st.rw_to_tw[0], -st.rw_to_tw[1]];
    let d = st.rw_dir;
    let side = lerp(40.0, 48.0, c.ks);
    let back = lerp(26.0, 12.0, c.ks);
    let pos = [lead[0] + out[0] * side - d[0] * back, lead[1] + lerp(4.0, 8.0, c.ks), lead[2] + out[1] * side - d[1] * back];
    let look = lerp3(lead, tower_pt(st, st.cab_y + 3.0), 0.32 + 0.2 * c.ks);
    pose(pos, look, lerp(50.0, 56.0, c.ks), lerp(5.0, 2.0, c.ks))
}

/// 4. Outboard front three-quarter, high: the ships bank toward us with the airfield laid out behind them.
fn ending_rear_chase(c: &Ctx) -> CamPose {
    let st = c.st;
    let lead = lead_of(st, c.tt);
    let d = st.rw_dir;
    let out = [-st.rw_to_tw[0], -st.rw_to_tw[1]];
    let ahead = lerp(95.0, 60.0, c.ks);
    let side = lerp(78.0, 58.0, c.ks);
    let pos = [lead[0] + d[0] * ahead + out[0] * side, lead[1] + lerp(34.0, 20.0, c.ks), lead[2] + d[1] * ahead + out[1] * side];
    let look = [lead[0] - d[0] * 8.0, lead[1] - 2.0, lead[2] - d[1] * 8.0];
    pose(pos, look, lerp(40.0, 34.0, c.ks), lerp(-2.0, 2.0, c.ks))
}

/// 5. From inside the cab: the jets cross the glass.
fn ending_cab_wide(c: &Ctx) -> CamPose {
    let st = c.st;
    let pos = cab_pt(st, 0.0, -3.6, lerp(1.7, 1.62, c.ks));
    let f = |t: f32| lead_of(st, t);
    pose(pos, damp(&f, c.tt, 0.10), lerp(52.0, 40.0, c.ks), 0.0)
}

/// 6. Close-up beside the local controller as he watches the formation roll abeam.
fn ending_salute(c: &Ctx) -> CamPose {
    let st = c.st;
    let n = c.tower.colleagues.len().max(1);
    let col = c.tower.colleagues.get(1 % n);
    let (cx, cz, yaw) = col.map(|x| (x.base_pos[0], x.base_pos[2], x.yaw_deg)).unwrap_or((3.0, -4.6, 25.0));
    let f = hdg_fwd(yaw);
    let r = hdg_rgt(yaw);
    let rad = c.t.cab_radius_m;
    let cand = |i: usize| -> [f32; 2] {
        let (s, d) = [(1.0f32, 1.7f32), (-1.0, 1.7), (1.0, 1.3), (-1.0, 1.3)][i];
        [cx + r[0] * s * d + f[0] * 0.3, cz + r[1] * s * d + f[1] * 0.3]
    };
    let i = st.pick(41, 4, &|i| if cab_blocked(rad, cand(i)[0], cand(i)[1], &[]) { 5.0 + i as f32 } else { i as f32 * 0.1 });
    let p = cand(i);
    let pos = cab_pt(st, p[0], p[1], 1.55);
    let who = cab_pt(st, cx, cz, 1.60);
    pose(pos, who, lerp(30.0, 24.0, c.ks), 0.0)
}

/// 7. On the ramp: crews look up as the formation passes overhead.
fn ending_ramp(c: &Ctx) -> CamPose {
    let st = c.st;
    let f = st.gate_fwd;
    let u = [-f[1], f[0]];
    let (w0, wd) = shot_window(ENDING_SHOTS, 6);
    const SPOTS: [(f32, f32); 14] = [(22.0, 0.0), (-22.0, 0.0), (30.0, 18.0), (30.0, -18.0), (60.0, 0.0), (90.0, 0.0), (60.0, 40.0), (60.0, -40.0), (120.0, 0.0), (150.0, 40.0), (150.0, -40.0), (-60.0, 0.0), (-90.0, 0.0), (120.0, 70.0)];
    let at = |i: usize| xz_add(xz_add(st.gate, f, SPOTS[i].0), u, SPOTS[i].1);
    let i = st.pick(42, SPOTS.len(), &|i| {
        let p = p3(at(i), 1.4);
        let blocked = [0.0f32, 0.5, 1.0].iter().filter(|&&k| !st.solids.los_clear(p, lead_of(st, w0 + wd * k), 0.0)).count();
        // stay clear of facades: a wall filling the frame is the usual failure on a terminal apron
        st.cam_cost(p) * 3.0 + blocked as f32 * 2.0 + st.solids.top_near(p[0], p[2], 28.0) * 0.06 + 0.01 * i as f32
    });
    let pos = p3(at(i), lerp(1.3, 1.6, c.ks));
    let g = |t: f32| lead_of(st, t);
    pose(pos, damp(&g, c.tt, 0.12), lerp(44.0, 32.0, c.ks), 0.0)
}

/// 8. Formation receding into the golden haze behind the abeam point.
fn ending_recede(c: &Ctx) -> CamPose {
    let st = c.st;
    let abeam = xz_add(st.tw2(), st.rw_to_tw, -(st.rw_off * 0.5).clamp(60.0, 380.0));
    const LATS: [f32; 6] = [60.0, -60.0, 110.0, -110.0, 30.0, -30.0];
    let base = |i: usize| xz_add(xz_add(abeam, st.rw_dir, -60.0), st.rw_to_tw, LATS[i]);
    let i = st.pick(43, LATS.len(), &|i| st.cam_cost(p3(base(i), 2.2)) * 3.0 + 0.01 * i as f32);
    let pos = p3(base(i), 2.2);
    let f = |t: f32| lead_of(st, t);
    pose(pos, damp(&f, c.tt, 0.10), lerp(20.0, 13.0, c.ks), 0.0)
}

/// 9. Crane up and back from the cab, sweeping over the airfield to look back at the tower with the field beneath.
fn ending_pullback(c: &Ctx) -> CamPose {
    let st = c.st;
    let e = c.ks;
    let b = st.air_b + lerp(30.0, -10.0, e);
    let r = lerp(110.0, 420.0, e);
    let pos = st.at(b, r, st.cab_y + lerp(26.0, 120.0, e));
    let l0 = tower_pt(st, st.cab_y * 0.9);
    let l1 = [lerp(st.tw[0], st.air_c[0], 0.25), 35.0, lerp(st.tw[2], st.air_c[1], 0.25)];
    pose(pos, lerp3(l0, l1, e), lerp(46.0, 52.0, e), 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(ap: &AirportDef, kind: CutsceneKind) -> TowerSim {
        let mut t = TowerSim::default();
        t.sync_to_airport(ap, 0);
        match kind {
            CutsceneKind::TowerEntry => t.start_tower_entry_cutscene(),
            CutsceneKind::TowerShuttle => t.start_shuttle_cutscene(ap, 0, 1 % ap.towers.len()),
            _ => t.start_story_ending_cutscene(),
        }
        t
    }

    fn angle_between(a: V3, b: V3) -> f32 {
        let (a, b) = (v_norm(a), v_norm(b));
        (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// Every airport, every cutscene: finite poses, no jumps or kinks inside a shot, no camera inside a building.
    #[test]
    fn cutscene_cameras_are_smooth_and_clear_of_geometry() {
        let dt = 0.04;
        for ap in crate::data::airports::all_airports() {
            if ap.towers.is_empty() || ap.runways.is_empty() {
                continue;
            }
            let strict = ap.icao == "KSFO" || ap.icao == "KATL";
            for kind in [CutsceneKind::TowerEntry, CutsceneKind::TowerShuttle, CutsceneKind::StoryEnding] {
                if kind == CutsceneKind::TowerShuttle && !ap.has_shuttle() {
                    continue;
                }
                let mut t = rig(ap, kind);
                let st = Stage::get(ap, 0);
                let n = (t.cutscene_duration / dt) as usize;
                let mut hist: Vec<(u8, V3, V3)> = Vec::new();
                for i in 0..n {
                    t.cutscene_t = i as f32 * dt;
                    let (p, l, fov, roll) = t.camera_world_pose(ap, 0);
                    assert!(p.iter().chain(l.iter()).all(|v| v.is_finite()) && roll.is_finite(), "{} {:?} t={}", ap.icao, kind, t.cutscene_t);
                    assert!(fov >= 6.0 && fov <= 85.0 && p[1] > 0.3);
                    let shot = t.cutscene_meta(ap, 0).shot_idx;
                    hist.push((shot, p, v_sub(l, p)));
                    let inside_cab = xz_dist([p[0], p[2]], st.tw2()) < st.cab_r + 1.0 && p[1] > st.cab_y - 0.5;
                    if strict && !inside_cab {
                        let top = st.solids.top_near(p[0], p[2], 0.6);
                        assert!(top == 0.0 || top < p[1] - 1.0, "{} {:?} t={:.2} camera {:?} inside a {} m building", ap.icao, kind, t.cutscene_t, p, top);
                        if xz_dist([p[0], p[2]], st.tw2()) < st.cab_r * 0.75 {
                            assert!(p[1] > st.cab_y - 1.0, "camera inside the tower shaft at t={}", t.cutscene_t);
                        }
                    }
                }
                for w in hist.windows(3) {
                    if w[0].0 != w[1].0 || w[1].0 != w[2].0 {
                        continue; // cut
                    }
                    let v0 = v_len(v_sub(w[1].1, w[0].1)) / dt;
                    let v1 = v_len(v_sub(w[2].1, w[1].1)) / dt;
                    assert!(v0 < 150.0 && v1 < 150.0, "{} {:?} shot {} camera speed {v0} {v1}", ap.icao, kind, w[1].0);
                    assert!((v1 - v0).abs() / dt < 160.0, "{} {:?} shot {} positional kink {v0}->{v1}", ap.icao, kind, w[1].0);
                    let r0 = angle_between(w[0].2, w[1].2) / dt;
                    let r1 = angle_between(w[1].2, w[2].2) / dt;
                    assert!(r0 < 110.0 && r1 < 110.0, "{} {:?} shot {} pan rate {r0} {r1}", ap.icao, kind, w[1].0);
                    assert!((r1 - r0).abs() / dt < 700.0, "{} {:?} shot {} t~{:.2} look jitter {r0}->{r1}", ap.icao, kind, w[1].0, 0.0);
                }
            }
        }
    }

    /// The first and last frames of the entry cinematic bracket the gameplay camera; the final frame matches it.
    #[test]
    fn entry_ends_on_the_gameplay_camera() {
        let ap = crate::data::airports::find_airport("KSFO").unwrap();
        let mut t = rig(ap, CutsceneKind::TowerEntry);
        t.cutscene_t = t.cutscene_duration - 0.001;
        let (p, l, fov, _) = t.camera_world_pose(ap, 0);
        t.cutscene = CutsceneKind::None;
        let (gp, gl, gfov, _) = t.camera_world_pose(ap, 0);
        assert!(v_len(v_sub(p, gp)) < 0.05, "{p:?} vs {gp:?}");
        assert!(angle_between(v_sub(l, p), v_sub(gl, gp)) < 0.5);
        assert!((fov - gfov).abs() < 0.5);
    }

    /// Shot tables keep the counts the sim-level tests rely on and stay inside the requested durations.
    #[test]
    fn shot_table_budgets() {
        assert_eq!(ENTRY_SHOTS.len(), 10);
        assert_eq!(ENDING_SHOTS.len(), 9);
        let e = shot_total(ENTRY_SHOTS);
        assert!((25.0..=35.0).contains(&e), "entry {e}");
        assert!(shot_total(SHUTTLE_SHOTS) < 27.0 && shot_total(ENDING_SHOTS) < 38.0);
    }

    /// Exterior establishing shots on KSFO look toward the airfield or at the tower from the airfield side.
    #[test]
    fn ksfo_exteriors_face_the_airfield() {
        let ap = crate::data::airports::find_airport("KSFO").unwrap();
        let mut t = rig(ap, CutsceneKind::TowerEntry);
        let st = Stage::get(ap, 0);
        for secs in [0.2, 3.0, 5.4] {
            t.cutscene_t = secs;
            let (p, l, _, _) = t.camera_world_pose(ap, 0);
            // camera is on the airfield side of the tower and looks back across it
            let to_cam = [p[0] - st.tw[0], p[2] - st.tw[2]];
            assert!(angle_between([to_cam[0], 0.0, to_cam[1]], v_sub(p3(st.air_c, 0.0), tower_pt(&st, 0.0))) < 70.0, "t={secs}");
            let fwd = v_sub(l, p);
            let to_tower = v_sub(tower_pt(&st, 0.0), p);
            assert!(angle_between([fwd[0], 0.0, fwd[2]], [to_tower[0], 0.0, to_tower[2]]) < 40.0, "t={secs}");
        }
    }
}
