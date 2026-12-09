use crate::data::airports::AirportDef;
use serde::{Deserialize, Serialize};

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

        if let Some(elena) = self.colleagues.get_mut(0) {
            elena.base_pos = [-edge_r * 0.50, 0.0, -edge_r * 0.78];
            elena.local_pos = elena.base_pos;
        }
        if let Some(marcus) = self.colleagues.get_mut(1) {
            marcus.base_pos = [edge_r * 0.50, 0.0, -edge_r * 0.78];
            marcus.local_pos = marcus.base_pos;
        }
        if let Some(supervisor) = self.colleagues.get_mut(2) {
            supervisor.base_pos = [cab_radius * 0.24, 0.0, cab_radius * 0.16];
            supervisor.local_pos = supervisor.base_pos;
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
                let b = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
                let signed = if b > 180.0 { b - 360.0 } else { b };
                signed.clamp(-55.0, 55.0).rem_euclid(360.0)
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
        let dist = (nx * nx + nz * nz).sqrt();
        if dist > max_r {
            nx = nx / dist * max_r;
            nz = nz / dist * max_r;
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
            c.local_pos[0] = c.base_pos[0] + (c.anim_phase * 0.35).sin() * 0.45;
            c.local_pos[2] = c.base_pos[2] + (c.anim_phase * 0.28).cos() * 0.25;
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
