//! Shift scoring, streaks, timed objectives, achievements and the end-of-shift report (F-GAME-01).
//!
//! Everything here is driven from `GameState`: the sim reports movements (`game_movement`) and cab actions
//! (`game_feat`); incidents, go-arounds and clearances are picked up by watching the shift counters in
//! `GameState::stats`, so no penalty site has to know about scoring. Runtime state (`Gamify`) is per shift and
//! not saved; the career record (`CareerStats`) lives in the profile and is saved with it.

use super::story::WeatherType;
use super::GameState;
use serde::{Deserialize, Serialize};

/// Length of one scored shift, in sim seconds.
pub const SHIFT_LEN_S: f32 = 15.0 * 60.0;
/// Base points for a completed arrival or departure (before the streak multiplier).
pub const MOVE_POINTS: u32 = 100;
/// Extra points for a movement that was an emergency (before the multiplier).
pub const EMERGENCY_POINTS: u32 = 400;
pub const CLEARANCE_POINTS: u32 = 5;
pub const INCIDENT_PENALTY: u32 = 250;
pub const GO_AROUND_PENALTY: u32 = 50;
/// Bonus for landing a minimum-fuel arrival before its reserve runs out (times the streak multiplier).
pub const SEQUENCE_POINTS: u32 = 120;
pub const SLOT_POINTS: u32 = 90;
pub const PRIORITY_POINTS: u32 = 200;
/// Rush hour: the first bank comes this many seconds into a shift, the next ones 4-5.5 minutes after the last ended.
pub const FIRST_BANK_S: f32 = 180.0;
pub const BANK_S: f32 = 150.0;
/// Rank thresholds (XP) matching `PlayerProfile::update_rank`.
pub const RANK_XP: [u32; 5] = [0, 700, 1800, 3500, 6000];

/// Streak → score multiplier tiers: (streak needed, multiplier).
pub const STREAK_TIERS: [(u32, f32); 5] = [(0, 1.0), (3, 1.5), (6, 2.0), (10, 2.5), (15, 3.0)];

pub fn multiplier(streak: u32) -> f32 {
    STREAK_TIERS.iter().rev().find(|(n, _)| streak >= *n).map(|t| t.1).unwrap_or(1.0)
}

/// Streak count at which the next multiplier tier starts (None at the top tier).
pub fn next_tier(streak: u32) -> Option<u32> {
    STREAK_TIERS.iter().map(|t| t.0).find(|&n| n > streak)
}

/// (XP where the current rank starts, XP where the next starts) — None at the top rank.
pub fn rank_progress(xp: u32) -> (u32, Option<u32>) {
    let i = RANK_XP.iter().rposition(|&t| xp >= t).unwrap_or(0);
    (RANK_XP[i], RANK_XP.get(i + 1).copied())
}

/// Small cab actions the objectives and achievements can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Feat {
    Coffee,
    Binoculars,
    LightGun,
    Drone,
    Cctv,
    Handover,
}

impl Feat {
    fn objective_text(self) -> &'static str {
        match self {
            Feat::Coffee => "Brew an espresso",
            Feat::Binoculars => "Spot traffic through the binoculars",
            Feat::LightGun => "Test the light gun",
            Feat::Drone => "Fly the camera drone  [B]",
            Feat::Cctv => "Check the security cameras",
            Feat::Handover => "Hand the position over for a break  [H]",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ObjKind {
    Land,
    Depart,
    Moves,
    Streak,
    Clearances,
    /// Go this many seconds without an incident.
    Clean,
    Feat(Feat),
}

#[derive(Debug, Clone)]
pub struct Objective {
    pub kind: ObjKind,
    pub target: u32,
    pub progress: u32,
    pub time_left_s: f32,
    pub time_total_s: f32,
    pub reward_score: u32,
    pub reward_xp: u32,
    pub reward_cash: u32,
    /// > 0 while the "complete" / "expired" flash shows; the slot is refilled when it reaches 0.
    pub flash_s: f32,
    pub done: bool,
}

impl Objective {
    pub fn text(&self) -> String {
        match self.kind {
            ObjKind::Land => format!("Land {} aircraft", self.target),
            ObjKind::Depart => format!("Get {} departures airborne", self.target),
            ObjKind::Moves => format!("Handle {} movements", self.target),
            ObjKind::Streak => format!("Build a clean streak of {}", self.target),
            ObjKind::Clearances => format!("Issue {} clearances", self.target),
            ObjKind::Clean => format!("No incidents for {} min", self.target / 60),
            ObjKind::Feat(f) => f.objective_text().to_string(),
        }
    }
    pub fn fraction(&self) -> f32 {
        (self.progress as f32 / self.target.max(1) as f32).clamp(0.0, 1.0)
    }
    pub fn progress_text(&self) -> String {
        match self.kind {
            ObjKind::Clean => format!("{}:{:02} / {}:00", self.progress / 60, self.progress % 60, self.target / 60),
            ObjKind::Feat(_) => if self.done { "done".into() } else { "-".into() },
            _ => format!("{} / {}", self.progress.min(self.target), self.target),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKind {
    Score,
    Bonus,
    Penalty,
}

#[derive(Debug, Clone)]
pub struct Popup {
    pub text: String,
    pub kind: PopupKind,
    pub age_s: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Achievement,
    Objective,
    RankUp,
    StreakTier,
    /// rush-hour bank started / cleared / over
    Rush,
}

/// A rush-hour bank: a wave of arrivals (or departures) the hub schedules close together. The sim doubles the spawn
/// rate while one is on; handling `target` movements before it ends pays a bonus (x1.5 with no incident).
#[derive(Debug, Clone)]
pub struct Bank {
    pub arrivals: bool,
    pub left_s: f32,
    pub total_s: f32,
    pub moves: u32,
    pub target: u32,
    pub incidents: u32,
}

impl Bank {
    pub fn reward(&self) -> (u32, u32, u32) {
        let clean = if self.incidents == 0 { 1.5 } else { 1.0 };
        (((350 + 50 * self.target) as f32 * clean).round() as u32, 60 + 10 * self.target, 150 + 40 * self.target)
    }
}

#[derive(Debug, Clone)]
pub struct Banner {
    pub kind: BannerKind,
    pub title: String,
    pub sub: String,
    pub age_s: f32,
}

pub const BANNER_S: f32 = 4.5;
pub const POPUP_S: f32 = 2.2;

#[derive(Debug, Clone)]
pub struct ShiftReport {
    pub grade: char,
    pub score: u32,
    pub landings: u32,
    pub departures: u32,
    pub incidents: u32,
    pub go_arounds: u32,
    pub best_streak: u32,
    pub objectives: u32,
    pub emergencies: u32,
    pub fuel_saves: u32,
    pub banks_cleared: u32,
    pub sequenced: u32,
    pub slots_met: u32,
    pub reward_cash: u32,
    pub reward_xp: u32,
    pub new_best: bool,
}

/// Saved career record (part of `PlayerProfile`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CareerStats {
    pub achievements: Vec<String>,
    pub best_streak: u32,
    pub best_shift_score: u32,
    pub shifts: u32,
    pub s_grades: u32,
    pub objectives_done: u32,
    pub coffees: u32,
    pub airports_worked: Vec<String>,
    /// minimum-fuel arrivals landed before they ran dry
    pub fuel_saves: u32,
    /// rush-hour banks completed
    pub banks_cleared: u32,
    /// arrivals re-spaced with speed control / a 360 that then landed without a go-around
    pub sequenced: u32,
    /// departures that took off inside their slot window
    pub slots_met: u32,
}

/// (id, title, how to earn it)
pub const ACHIEVEMENTS: &[(&str, &str, &str)] = &[
    ("first_landing", "Wheels Down", "Land your first aircraft"),
    ("first_departure", "Positive Rate", "Get your first departure airborne"),
    ("streak_5", "In the Zone", "Reach a streak of 5"),
    ("streak_15", "Flow State", "Reach a streak of 15"),
    ("streak_30", "Untouchable", "Reach a streak of 30"),
    ("moves_50", "Busy Day", "Handle 50 movements in your career"),
    ("moves_250", "Tower Veteran", "Handle 250 movements in your career"),
    ("emergency_1", "Cool Head", "Bring an emergency aircraft home safely"),
    ("emergency_10", "Crisis Manager", "Handle 10 emergencies"),
    ("objectives_10", "Overachiever", "Complete 10 shift objectives"),
    ("clean_shift", "Spotless", "Finish a shift with 8+ movements and no incidents"),
    ("grade_s", "Top of the Class", "Finish a shift with grade S"),
    ("score_5000", "High Roller", "Score 5000 points in one shift"),
    ("night_owl", "Night Owl", "Handle a movement between midnight and 5 am"),
    ("storm", "Storm Chaser", "Handle a movement in a thunderstorm or snow"),
    ("fog", "Zero Visibility", "Land an aircraft in fog"),
    ("coffee_10", "Caffeinated", "Brew 10 espressos"),
    ("drone", "Eye in the Sky", "Fly the camera drone"),
    ("globetrotter", "Globetrotter", "Work shifts at 5 different airports"),
    ("chief", "Chief", "Reach the rank of Chief Air Traffic Controller"),
    ("fumes", "Running on Fumes", "Land a minimum-fuel arrival before it has to divert"),
    ("fumes_5", "Fuel Whisperer", "Land 5 minimum-fuel arrivals"),
    ("rush_hour", "Rush Hour", "Clear a rush-hour bank"),
    ("rush_clean", "Hub Hero", "Clear a rush-hour bank without an incident"),
    ("sequencer", "Sequencer", "Re-space 5 arrivals with speed control or a 360 and land them without a go-around"),
    ("on_slot", "On the Slot", "Get 10 departures off inside their slot window"),
];

pub fn achievement(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    ACHIEVEMENTS.iter().find(|a| a.0 == id).copied()
}

#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    incidents: u32,
    go_arounds: u32,
    clearances: u32,
}

/// Per-shift runtime state.
#[derive(Debug, Clone)]
pub struct Gamify {
    pub score: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub shift_t: f32,
    pub landings: u32,
    pub departures: u32,
    pub incidents: u32,
    pub go_arounds: u32,
    pub emergencies: u32,
    pub objectives_done: u32,
    /// Seconds since the last incident.
    pub clean_s: f32,
    /// minimum-fuel arrivals landed / rush-hour banks cleared this shift
    pub fuel_saves: u32,
    pub banks_cleared: u32,
    /// arrivals sequenced / departures inside their slot this shift
    pub sequenced: u32,
    pub slots_met: u32,
    /// the rush-hour bank in progress, and the countdown to the next one
    pub bank: Option<Bank>,
    pub bank_in_s: f32,
    pub objectives: Vec<Objective>,
    pub popups: Vec<Popup>,
    pub banners: Vec<Banner>,
    pub report: Option<ShiftReport>,
    /// Sounds for the sim to play (drained into `player.audio_events`): 0 objective, 1 achievement, 2 rank up, 3 streak lost.
    pub sounds: Vec<u8>,
    seen: Seen,
    last_rank: String,
    rng: u32,
    started: bool,
}

impl Default for Gamify {
    fn default() -> Self {
        Self {
            score: 0,
            streak: 0,
            best_streak: 0,
            shift_t: 0.0,
            landings: 0,
            departures: 0,
            incidents: 0,
            go_arounds: 0,
            emergencies: 0,
            objectives_done: 0,
            clean_s: 0.0,
            fuel_saves: 0,
            banks_cleared: 0,
            sequenced: 0,
            slots_met: 0,
            bank: None,
            bank_in_s: FIRST_BANK_S,
            objectives: Vec::new(),
            popups: Vec::new(),
            banners: Vec::new(),
            report: None,
            sounds: Vec::new(),
            seen: Seen::default(),
            last_rank: String::new(),
            rng: 0x9E37_79B9,
            started: false,
        }
    }
}

impl Gamify {
    pub fn multiplier(&self) -> f32 {
        multiplier(self.streak)
    }
    pub fn time_left_s(&self) -> f32 {
        (SHIFT_LEN_S - self.shift_t).max(0.0)
    }
    fn rand(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }
    fn popup(&mut self, text: impl Into<String>, kind: PopupKind) {
        self.popups.push(Popup { text: text.into(), kind, age_s: 0.0 });
        if self.popups.len() > 4 {
            self.popups.remove(0);
        }
    }
    fn banner(&mut self, kind: BannerKind, title: impl Into<String>, sub: impl Into<String>) {
        self.banners.push(Banner { kind, title: title.into(), sub: sub.into(), age_s: 0.0 });
    }
}

/// Grade a finished shift. `k` scales the thresholds with the traffic volume of the difficulty.
pub fn grade_for(score: u32, incidents: u32, k: f32) -> char {
    let s = score as f32;
    let mut g = if s >= 4000.0 * k {
        0
    } else if s >= 2800.0 * k {
        1
    } else if s >= 1700.0 * k {
        2
    } else if s >= 800.0 * k {
        3
    } else {
        4
    };
    g = (g + incidents.min(2) as usize).min(4);
    ['S', 'A', 'B', 'C', 'D'][g]
}

/// (cash, xp) bonus for a grade.
pub fn grade_reward(g: char) -> (u32, u32) {
    match g {
        'S' => (1200, 600),
        'A' => (700, 350),
        'B' => (350, 150),
        'C' => (120, 50),
        _ => (0, 0),
    }
}

impl GameState {
    fn traffic_k(&self) -> f32 {
        (self.difficulty.traffic_mult() / 0.89).clamp(0.5, 1.7)
    }

    /// Start a fresh scored shift (new game, airport transfer).
    pub fn reset_gamify(&mut self) {
        let report = self.gamify.report.take();
        let rng = self.gamify.rng;
        self.gamify = Gamify { rng: rng ^ 0xA5A5_1234, report, ..Gamify::default() };
    }

    fn new_objective(&mut self, side: bool) -> Objective {
        let k = self.traffic_k();
        let r = self.gamify.rand();
        let have: Vec<ObjKind> = self.gamify.objectives.iter().filter(|o| o.flash_s <= 0.0).map(|o| o.kind).collect();
        let (kind, target, time) = if side {
            let feats = [Feat::Coffee, Feat::Binoculars, Feat::LightGun, Feat::Drone, Feat::Cctv, Feat::Handover];
            let pick = r as usize % (feats.len() + 1);
            if pick == feats.len() && !have.contains(&ObjKind::Clean) {
                (ObjKind::Clean, 360, 600.0)
            } else {
                let f = feats[pick % feats.len()];
                (ObjKind::Feat(f), 1, 360.0)
            }
        } else {
            let opts = [ObjKind::Land, ObjKind::Depart, ObjKind::Moves, ObjKind::Streak, ObjKind::Clearances];
            let mut kind = opts[r as usize % opts.len()];
            for i in 0..opts.len() {
                if !have.contains(&kind) {
                    break;
                }
                kind = opts[(r as usize + i + 1) % opts.len()];
            }
            let n = |base: f32, lo: u32, hi: u32| ((base * k).round() as u32).clamp(lo, hi);
            match kind {
                ObjKind::Land => (kind, n(3.0, 2, 7), 480.0),
                ObjKind::Depart => (kind, n(3.0, 2, 7), 480.0),
                ObjKind::Moves => (kind, n(6.0, 3, 12), 600.0),
                ObjKind::Streak => (kind, n(4.0, 3, 8), 600.0),
                _ => (kind, n(12.0, 6, 24), 360.0),
            }
        };
        let (sc, xp, cash) = match kind {
            ObjKind::Feat(_) => (150, 25, 60),
            ObjKind::Clean => (400, 80, 200),
            _ => (250 + 40 * target, 40 + 10 * target, 120 + 30 * target),
        };
        let progress = match kind {
            ObjKind::Streak => self.gamify.streak.min(target.saturating_sub(1)),
            _ => 0,
        };
        Objective { kind, target, progress, time_left_s: time, time_total_s: time, reward_score: sc, reward_xp: xp, reward_cash: cash, flash_s: 0.0, done: false }
    }

    fn fill_objectives(&mut self) {
        while self.gamify.objectives.len() < 3 {
            let side = !self.gamify.objectives.iter().any(|o| matches!(o.kind, ObjKind::Feat(_) | ObjKind::Clean))
                && self.gamify.objectives.len() == 2;
            let o = self.new_objective(side);
            self.gamify.objectives.push(o);
        }
    }

    fn add_score(&mut self, pts: u32) {
        self.gamify.score += pts;
    }

    fn unlock(&mut self, id: &str) {
        if self.profile.career.achievements.iter().any(|a| a == id) {
            return;
        }
        let Some((_, title, desc)) = achievement(id) else { return };
        self.profile.career.achievements.push(id.to_string());
        self.profile.xp += 100;
        self.profile.update_rank();
        self.gamify.banner(BannerKind::Achievement, format!("ACHIEVEMENT  {title}"), format!("{desc}   +100 XP"));
        self.gamify.sounds.push(1);
        self.log_event(super::LogKind::Score, "", format!("Achievement unlocked: {title} — {desc}"));
    }

    fn check_achievements(&mut self) {
        let p = &self.profile;
        let c = &p.career;
        let moves = p.total_landings + p.total_takeoffs;
        let mut got: Vec<&str> = Vec::new();
        if p.total_landings >= 1 {
            got.push("first_landing");
        }
        if p.total_takeoffs >= 1 {
            got.push("first_departure");
        }
        for (n, id) in [(5, "streak_5"), (15, "streak_15"), (30, "streak_30")] {
            if c.best_streak >= n {
                got.push(id);
            }
        }
        if moves >= 50 {
            got.push("moves_50");
        }
        if moves >= 250 {
            got.push("moves_250");
        }
        if p.total_emergencies_handled >= 1 {
            got.push("emergency_1");
        }
        if p.total_emergencies_handled >= 10 {
            got.push("emergency_10");
        }
        if c.objectives_done >= 10 {
            got.push("objectives_10");
        }
        if c.coffees >= 10 {
            got.push("coffee_10");
        }
        if c.airports_worked.len() >= 5 {
            got.push("globetrotter");
        }
        if p.xp >= RANK_XP[4] || p.story_completed {
            got.push("chief");
        }
        if c.fuel_saves >= 1 {
            got.push("fumes");
        }
        if c.fuel_saves >= 5 {
            got.push("fumes_5");
        }
        if c.banks_cleared >= 1 {
            got.push("rush_hour");
        }
        if c.sequenced >= 5 {
            got.push("sequencer");
        }
        if c.slots_met >= 10 {
            got.push("on_slot");
        }
        let got: Vec<String> = got.into_iter().map(String::from).collect();
        for id in got {
            self.unlock(&id);
        }
    }

    /// A completed arrival or departure (called right after `record_movement`).
    pub fn game_movement(&mut self, callsign: &str, is_landing: bool, emergency: bool) {
        if self.mode == super::GameMode::Landing {
            return;
        }
        let g = &mut self.gamify;
        g.streak += 1;
        g.best_streak = g.best_streak.max(g.streak);
        if is_landing {
            g.landings += 1;
        } else {
            g.departures += 1;
        }
        if emergency {
            g.emergencies += 1;
        }
        if let Some(b) = g.bank.as_mut() {
            b.moves += 1;
        }
        let before = multiplier(g.streak - 1);
        let m = g.multiplier();
        let base = MOVE_POINTS + if emergency { EMERGENCY_POINTS } else { 0 };
        let pts = (base as f32 * m).round() as u32;
        let what = if emergency { "EMERGENCY SAVE" } else if is_landing { "ARRIVAL" } else { "DEPARTURE" };
        let txt = if m > 1.0 { format!("+{pts}  {what} {callsign}  x{m:.1}") } else { format!("+{pts}  {what} {callsign}") };
        g.popup(txt, if emergency { PopupKind::Bonus } else { PopupKind::Score });
        if m > before {
            let s = g.streak;
            g.banner(BannerKind::StreakTier, format!("STREAK {s}   x{m:.1}"), "Keep it clean — no incidents, no go-arounds");
            g.sounds.push(0);
        }
        self.add_score(pts);
        let streak = self.gamify.streak;
        if streak > self.profile.career.best_streak {
            self.profile.career.best_streak = streak;
        }
        let h = self.time_of_day_hours;
        if h < 5.0 {
            self.unlock("night_owl");
        }
        if matches!(self.weather, WeatherType::Thunderstorm | WeatherType::Snow) {
            self.unlock("storm");
        }
        if is_landing && self.weather == WeatherType::Fog {
            self.unlock("fog");
        }
        for i in 0..self.gamify.objectives.len() {
            let o = &mut self.gamify.objectives[i];
            if o.done || o.flash_s > 0.0 {
                continue;
            }
            match o.kind {
                ObjKind::Land if is_landing => o.progress += 1,
                ObjKind::Depart if !is_landing => o.progress += 1,
                ObjKind::Moves => o.progress += 1,
                ObjKind::Streak => o.progress = o.progress.max(streak),
                _ => {}
            }
        }
        self.check_achievements();
    }

    /// A minimum-fuel arrival touched down before its reserve ran out.
    pub fn game_priority_landing(&mut self, callsign: &str) {
        if self.mode == super::GameMode::Landing {
            return;
        }
        let m = self.gamify.multiplier();
        let pts = (PRIORITY_POINTS as f32 * m).round() as u32;
        self.gamify.fuel_saves += 1;
        self.profile.career.fuel_saves += 1;
        self.gamify.popup(format!("+{pts}  PRIORITY LANDING {callsign}"), PopupKind::Bonus);
        self.add_score(pts);
        self.log_event(super::LogKind::Score, callsign, format!("Minimum-fuel arrival down safely (+{pts})"));
        self.check_achievements();
    }

    /// An arrival the controller re-spaced (speed control / 360) landed without a go-around.
    pub fn game_sequenced(&mut self, callsign: &str) {
        if self.mode == super::GameMode::Landing {
            return;
        }
        let pts = (SEQUENCE_POINTS as f32 * self.gamify.multiplier()).round() as u32;
        self.gamify.sequenced += 1;
        self.profile.career.sequenced += 1;
        self.gamify.popup(format!("+{pts}  SEQUENCED {callsign}"), PopupKind::Bonus);
        self.add_score(pts);
        self.log_event(super::LogKind::Score, callsign, format!("Re-spaced and landed without a go-around (+{pts})"));
        self.check_achievements();
    }

    /// A departure with a slot (CTOT) got airborne: inside the window (bonus) or early (penalty).
    pub fn game_slot(&mut self, callsign: &str, on_time: bool) {
        if self.mode == super::GameMode::Landing {
            return;
        }
        if on_time {
            let pts = (SLOT_POINTS as f32 * self.gamify.multiplier()).round() as u32;
            self.gamify.slots_met += 1;
            self.profile.career.slots_met += 1;
            self.gamify.popup(format!("+{pts}  ON SLOT {callsign}"), PopupKind::Bonus);
            self.add_score(pts);
            self.log_event(super::LogKind::Score, callsign, format!("Airborne inside its slot window (+{pts})"));
            self.check_achievements();
        } else {
            self.lose_reputation(1.0);
            self.log_event(super::LogKind::Warning, callsign, "Departed before its slot window opened: flow control complaint.");
        }
    }

    /// Start, run and settle rush-hour banks.
    fn tick_bank(&mut self, dt: f32) {
        if self.gamify.bank.is_none() {
            self.gamify.bank_in_s -= dt;
            if self.gamify.bank_in_s > 0.0 || self.gamify.time_left_s() < BANK_S + 30.0 {
                return;
            }
            let arrivals = self.gamify.rand() % 3 != 0;
            let k = self.traffic_k();
            let target = ((5.0 * k).round() as u32).clamp(3, 9);
            self.gamify.bank = Some(Bank { arrivals, left_s: BANK_S, total_s: BANK_S, moves: 0, target, incidents: 0 });
            let (what, sub) = if arrivals {
                ("ARRIVAL BANK", format!("A wave of arrivals is inbound: handle {target} movements in {}:{:02}", BANK_S as u32 / 60, BANK_S as u32 % 60))
            } else {
                ("DEPARTURE BANK", format!("The gates are pushing all at once: handle {target} movements in {}:{:02}", BANK_S as u32 / 60, BANK_S as u32 % 60))
            };
            self.gamify.banner(BannerKind::Rush, format!("RUSH HOUR  {what}"), sub);
            self.gamify.sounds.push(0);
            let line = if arrivals {
                "Heads up — approach is sending us an arrival bank. Expect a lot of traffic on final for the next couple of minutes."
            } else {
                "Heads up — departure bank. Every gate wants to push at once, keep them moving."
            };
            self.push_caption("Watch Commander", "LOCAL", super::captions::CaptionCategory::Colleague, line, 6.0);
            return;
        }
        let b = self.gamify.bank.as_mut().unwrap();
        b.left_s -= dt;
        let done = b.moves >= b.target;
        if !done && b.left_s > 0.0 {
            return;
        }
        let b = self.gamify.bank.take().unwrap();
        self.gamify.bank_in_s = 240.0 + (self.gamify.rand() % 90) as f32;
        if done {
            let (sc, xp, cash) = b.reward();
            self.add_score(sc);
            self.profile.xp += xp;
            self.profile.budget += cash;
            self.profile.update_rank();
            self.profile.career.banks_cleared += 1;
            self.gamify.banks_cleared += 1;
            let clean = if b.incidents == 0 { "  CLEAN x1.5" } else { "" };
            self.gamify.popup(format!("+{sc}  RUSH HOUR{clean}"), PopupKind::Bonus);
            self.gamify.banner(BannerKind::Rush, "RUSH HOUR CLEARED", format!("{} movements   +{sc} points   +{xp} XP   +${cash}", b.moves));
            self.gamify.sounds.push(0);
            self.log_event(super::LogKind::Score, "", format!("Rush-hour bank cleared: {} movements (+{sc}, +{xp} XP, +${cash})", b.moves));
            if b.incidents == 0 {
                self.unlock("rush_clean");
            }
        } else {
            self.gamify.banner(BannerKind::Rush, "RUSH HOUR OVER", format!("{} of {} movements — no bonus this time", b.moves, b.target));
            self.log_event(super::LogKind::Info, "", format!("Rush-hour bank over: {} of {} movements", b.moves, b.target));
        }
    }

    /// A small cab action happened.
    pub fn game_feat(&mut self, feat: Feat) {
        if self.mode == super::GameMode::Landing {
            return;
        }
        match feat {
            Feat::Coffee => self.profile.career.coffees += 1,
            Feat::Drone => self.unlock("drone"),
            _ => {}
        }
        for o in self.gamify.objectives.iter_mut() {
            if o.kind == ObjKind::Feat(feat) && !o.done && o.flash_s <= 0.0 {
                o.progress = 1;
            }
        }
        self.check_achievements();
    }

    pub fn dismiss_shift_report(&mut self) {
        self.gamify.report = None;
    }

    /// Advance the scored shift by `dt` sim seconds.
    pub fn tick_gamify(&mut self, dt: f32) {
        for p in self.gamify.popups.iter_mut() {
            p.age_s += dt;
        }
        self.gamify.popups.retain(|p| p.age_s < POPUP_S);
        if let Some(b) = self.gamify.banners.first_mut() {
            b.age_s += dt;
            if b.age_s > BANNER_S {
                self.gamify.banners.remove(0);
            }
        }
        if self.mode == super::GameMode::Landing {
            return;
        }
        if !self.gamify.started {
            self.gamify.started = true;
            self.gamify.seen = Seen { incidents: self.stats.incidents, go_arounds: self.stats.go_arounds, clearances: self.stats.clearances };
            self.gamify.last_rank = self.profile.rank.clone();
            self.fill_objectives();
            self.check_achievements();
        }
        if !self.profile.career.airports_worked.iter().any(|a| *a == self.current_airport) {
            let icao = self.current_airport.clone();
            self.profile.career.airports_worked.push(icao);
        }
        // counters bumped anywhere in the sim
        let st = &self.stats;
        let (inc, ga, clr) = (
            st.incidents.saturating_sub(self.gamify.seen.incidents),
            st.go_arounds.saturating_sub(self.gamify.seen.go_arounds),
            st.clearances.saturating_sub(self.gamify.seen.clearances),
        );
        self.gamify.seen = Seen { incidents: st.incidents, go_arounds: st.go_arounds, clearances: st.clearances };
        if clr > 0 {
            self.add_score(clr * CLEARANCE_POINTS);
            for o in self.gamify.objectives.iter_mut() {
                if o.kind == ObjKind::Clearances && !o.done && o.flash_s <= 0.0 {
                    o.progress += clr;
                }
            }
        }
        if inc > 0 || ga > 0 {
            let g = &mut self.gamify;
            let lost = g.streak;
            g.streak = 0;
            g.incidents += inc;
            g.go_arounds += ga;
            let pen = inc * INCIDENT_PENALTY + ga * GO_AROUND_PENALTY;
            g.score = g.score.saturating_sub(pen);
            let what = if inc > 0 { "INCIDENT" } else { "GO-AROUND" };
            g.popup(format!("-{pen}  {what}"), PopupKind::Penalty);
            if lost >= 3 {
                g.popup(format!("STREAK OF {lost} LOST"), PopupKind::Penalty);
                g.sounds.push(3);
            }
            if inc > 0 {
                if let Some(b) = g.bank.as_mut() {
                    b.incidents += inc;
                }
                g.clean_s = 0.0;
                for o in g.objectives.iter_mut() {
                    if o.kind == ObjKind::Clean && !o.done {
                        o.progress = 0;
                    }
                }
            }
        }
        self.gamify.clean_s += dt;
        let clean = self.gamify.clean_s as u32;
        // objectives: progress, completion, expiry
        let mut rewards: Vec<(String, u32, u32, u32)> = Vec::new();
        for o in self.gamify.objectives.iter_mut() {
            if o.flash_s > 0.0 {
                o.flash_s -= dt;
                continue;
            }
            if o.kind == ObjKind::Clean {
                o.progress = clean.min(o.target);
            }
            if o.progress >= o.target {
                o.done = true;
                o.flash_s = 2.5;
                rewards.push((o.text(), o.reward_score, o.reward_xp, o.reward_cash));
                continue;
            }
            o.time_left_s -= dt;
            if o.time_left_s <= 0.0 {
                o.flash_s = 2.0;
            }
        }
        let n_before = self.gamify.objectives.len();
        self.gamify.objectives.retain(|o| o.flash_s > 0.0 || (!o.done && o.time_left_s > 0.0));
        if self.gamify.objectives.len() < n_before {
            self.fill_objectives();
        }
        for (text, sc, xp, cash) in rewards {
            self.add_score(sc);
            self.profile.xp += xp;
            self.profile.budget += cash;
            self.profile.update_rank();
            self.profile.career.objectives_done += 1;
            self.gamify.objectives_done += 1;
            self.gamify.popup(format!("+{sc}  OBJECTIVE"), PopupKind::Bonus);
            self.gamify.banner(BannerKind::Objective, format!("OBJECTIVE COMPLETE  {text}"), format!("+{sc} points   +{xp} XP   +${cash}"));
            self.gamify.sounds.push(0);
        }
        self.tick_bank(dt);
        // promotions
        if self.profile.rank != self.gamify.last_rank {
            let r = self.profile.rank.clone();
            if !self.gamify.last_rank.is_empty() {
                self.gamify.banner(BannerKind::RankUp, format!("PROMOTED  {}", r.to_uppercase()), "The watch commander signs your new rating");
                self.gamify.sounds.push(2);
            }
            self.gamify.last_rank = r;
        }
        // end of shift
        self.gamify.shift_t += dt;
        if self.gamify.shift_t >= SHIFT_LEN_S {
            self.end_scored_shift();
        }
        self.check_achievements();
    }

    /// Grade the shift, pay the bonus, show the report and start the next shift.
    pub fn end_scored_shift(&mut self) {
        let k = self.traffic_k();
        let g = self.gamify.clone();
        let grade = grade_for(g.score, g.incidents, k);
        let (cash, xp) = grade_reward(grade);
        self.profile.budget += cash;
        self.profile.xp += xp;
        self.profile.update_rank();
        let c = &mut self.profile.career;
        c.shifts += 1;
        let new_best = g.score > c.best_shift_score;
        if new_best {
            c.best_shift_score = g.score;
        }
        if grade == 'S' {
            c.s_grades += 1;
        }
        self.gamify.report = Some(ShiftReport {
            grade,
            score: g.score,
            landings: g.landings,
            departures: g.departures,
            incidents: g.incidents,
            go_arounds: g.go_arounds,
            best_streak: g.best_streak,
            objectives: g.objectives_done,
            emergencies: g.emergencies,
            fuel_saves: g.fuel_saves,
            banks_cleared: g.banks_cleared,
            sequenced: g.sequenced,
            slots_met: g.slots_met,
            reward_cash: cash,
            reward_xp: xp,
            new_best,
        });
        self.log_event(super::LogKind::Score, "", format!("Shift graded {grade}: {} points, {} movements, {} incidents (+${cash}, +{xp} XP)", g.score, g.landings + g.departures, g.incidents));
        if grade == 'S' {
            self.unlock("grade_s");
        }
        if g.incidents == 0 && g.landings + g.departures >= 8 {
            self.unlock("clean_shift");
        }
        if g.score >= 5000 {
            self.unlock("score_5000");
        }
        self.gamify.sounds.push(2);
        // the next shift starts straight away; the streak carries over (the traffic does too)
        let streak = self.gamify.streak;
        let objectives = std::mem::take(&mut self.gamify.objectives);
        let report = self.gamify.report.take();
        let (seen, rank, rng) = (self.gamify.seen, self.gamify.last_rank.clone(), self.gamify.rng);
        let clean_s = self.gamify.clean_s;
        self.gamify = Gamify { streak, best_streak: streak, objectives, report, seen, last_rank: rank, rng, started: true, clean_s, ..Gamify::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{GameMode, GameState};

    fn game() -> GameState {
        let mut st = GameState::default();
        st.mode = GameMode::Freeform;
        st.tick_gamify(0.1);
        st
    }

    #[test]
    fn rush_hour_banks_start_count_and_pay() {
        let mut st = game();
        st.tick_gamify(FIRST_BANK_S);
        let b = st.gamify.bank.clone().expect("the first bank starts on time");
        assert_eq!(b.moves, 0);
        let score = st.gamify.score;
        for i in 0..b.target {
            st.game_movement(&format!("TEST{i}"), true, false);
        }
        st.tick_gamify(0.1);
        assert!(st.gamify.bank.is_none(), "cleared early");
        assert_eq!(st.gamify.banks_cleared, 1);
        let (sc, ..) = b.reward();
        assert!(st.gamify.score >= score + sc, "clean bonus paid");
        assert!(st.profile.career.achievements.iter().any(|a| a == "rush_clean"));
        assert!(st.gamify.bank_in_s >= 240.0);
        // a bank that runs out pays nothing
        st.tick_gamify(st.gamify.bank_in_s + 0.01);
        assert!(st.gamify.bank.is_some());
        let score = st.gamify.score;
        st.tick_gamify(BANK_S + 1.0);
        assert!(st.gamify.bank.is_none());
        assert_eq!(st.gamify.banks_cleared, 1);
        assert!(st.gamify.score <= score + 50, "no bank bonus (only clearance points could add)");
    }

    #[test]
    fn streak_multiplies_and_incidents_break_it() {
        let mut st = game();
        for i in 0..6 {
            st.record_movement(i % 2 == 0);
            st.game_movement("TST1", i % 2 == 0, false);
        }
        assert_eq!(st.gamify.streak, 6);
        assert_eq!(st.gamify.multiplier(), 2.0);
        // streak 1-2 x1.0, 3-5 x1.5, 6 x2.0
        assert_eq!(st.gamify.score, 100 * 2 + 150 * 3 + 200);
        st.tick_gamify(0.1); // pay out any objective the movements completed
        let before = st.gamify.score;
        st.stats.incidents += 1;
        st.tick_gamify(0.1);
        assert_eq!(st.gamify.streak, 0);
        assert_eq!(st.gamify.score, before - INCIDENT_PENALTY);
        assert_eq!(st.profile.career.best_streak, 6);
        assert!(st.profile.career.achievements.iter().any(|a| a == "streak_5"));
        assert!(st.profile.career.achievements.iter().any(|a| a == "first_landing"));
    }

    #[test]
    fn objectives_complete_pay_out_and_refill() {
        let mut st = game();
        assert_eq!(st.gamify.objectives.len(), 3);
        let cash0 = st.profile.budget;
        // a feat objective is always present as the third slot
        let feat = st.gamify.objectives.iter().find_map(|o| if let ObjKind::Feat(f) = o.kind { Some(f) } else { None });
        if let Some(f) = feat {
            st.game_feat(f);
        } else {
            for _ in 0..400 {
                st.tick_gamify(1.0);
            }
        }
        for _ in 0..40 {
            st.tick_gamify(0.1);
        }
        assert!(st.gamify.objectives_done >= 1);
        assert!(st.profile.budget > cash0);
        assert_eq!(st.gamify.objectives.len(), 3, "slots are refilled");
    }

    #[test]
    fn shift_ends_with_a_grade_and_rewards() {
        let mut st = game();
        for i in 0..20 {
            st.record_movement(i % 2 == 0);
            st.game_movement("TST", i % 2 == 0, false);
        }
        let xp0 = st.profile.xp;
        let mut t = 0.0;
        while st.gamify.report.is_none() && t < SHIFT_LEN_S + 5.0 {
            st.tick_gamify(1.0);
            t += 1.0;
        }
        let r = st.gamify.report.clone().expect("report at shift end");
        assert!(matches!(r.grade, 'S' | 'A'), "20 clean movements is a top grade, got {}", r.grade);
        assert!(st.profile.xp > xp0);
        assert_eq!(st.profile.career.shifts, 1);
        assert_eq!(st.gamify.score, 0, "next shift starts from zero");
        assert_eq!(grade_for(5000, 2, 1.0), 'B', "two incidents drop two letters");
    }

    #[test]
    fn career_stats_survive_a_save_code() {
        let mut st = game();
        st.game_feat(Feat::Drone);
        assert!(st.profile.career.achievements.iter().any(|a| a == "drone"));
        let json = serde_json::to_string(&st.profile).unwrap();
        let back: crate::state::PlayerProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(back.career.achievements, st.profile.career.achievements);
        // older saves without the field still load
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v.as_object_mut().unwrap().remove("career");
        let old: crate::state::PlayerProfile = serde_json::from_value(v).unwrap();
        assert!(old.career.achievements.is_empty());
    }
}
