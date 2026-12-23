pub mod captions;
pub mod chat_engine;
pub mod gamify;
pub mod story;
pub mod upgrades;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use captions::{CaptionCategory, CaptionQueue};
use chat_engine::ChatEngine;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use story::{get_chapter, ShiftPeriod, WeatherType};
use upgrades::{upgrade_cost, UpgradeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameMode {
    Landing,
    Story,
    Freeform,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerProfile {
    pub callsign: String,
    pub rank: String,
    pub xp: u32,
    pub budget: u32,
    pub reputation: f32, // 0.0..=100.0
    pub alertness: f32,  // 0.0..=100.0
    pub unlocked_airports: HashSet<String>,
    pub upgrades: HashMap<UpgradeId, u8>,
    pub story_chapter: u8,
    pub story_completed: bool,
    pub total_landings: u32,
    pub total_takeoffs: u32,
    pub total_emergencies_handled: u32,
    pub total_bags_rescued: u32,
    #[serde(default = "default_true")]
    pub swearing_enabled: bool,
    /// Achievements, best streak / shift, objectives (F-GAME-01).
    #[serde(default)]
    pub career: gamify::CareerStats,
}

impl Default for PlayerProfile {
    fn default() -> Self {
        let mut unlocked = HashSet::new();
        for icao in ["ESUP", "KSAN", "EGSS", "EDDI", "LSGG"] {
            unlocked.insert(icao.to_string());
        }
        Self {
            callsign: "FLUGLOTSE-01".to_string(),
            rank: "Trainee Controller".to_string(),
            xp: 0,
            budget: 1500,
            reputation: 92.0,
            alertness: 100.0,
            unlocked_airports: unlocked,
            upgrades: HashMap::new(),
            story_chapter: 1,
            story_completed: false,
            total_landings: 0,
            total_takeoffs: 0,
            total_emergencies_handled: 0,
            total_bags_rescued: 0,
            swearing_enabled: true,
            career: gamify::CareerStats::default(),
        }
    }
}

impl PlayerProfile {
    pub fn upgrade_level(&self, id: UpgradeId) -> u8 {
        *self.upgrades.get(&id).unwrap_or(&0)
    }

    pub fn update_rank(&mut self) {
        self.rank = if self.story_completed || self.xp >= 6000 {
            "Chief Air Traffic Controller".to_string()
        } else if self.xp >= 3500 {
            "Senior Tower Supervisor".to_string()
        } else if self.xp >= 1800 {
            "Lead Approach Controller".to_string()
        } else if self.xp >= 700 {
            "Certified Local Controller".to_string()
        } else {
            "Trainee Controller".to_string()
        };
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSnapshot {
    pub version: u32,
    pub mode: GameMode,
    pub current_airport: String,
    pub time_of_day_hours: f32,
    pub weather: WeatherType,
    pub shift_period: ShiftPeriod,
    pub shift_movements: u32,
    pub profile: PlayerProfile,
    /// difficulty the career was played at (absent in saves made before 2026-12-23)
    #[serde(default)]
    pub difficulty: Option<f32>,
}

/// Player-selectable difficulty (0.0 = relaxed training, 1.0 = brutally realistic). Drives traffic volume and which
/// ground-control chores the player must do by hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Difficulty {
    pub level: f32,
}

impl Default for Difficulty {
    fn default() -> Self {
        Self { level: 0.4 }
    }
}

impl Difficulty {
    pub fn name(&self) -> &'static str {
        match self.level {
            l if l < 0.2 => "Trainee",
            l if l < 0.45 => "Controller",
            l if l < 0.7 => "Senior Controller",
            l if l < 0.9 => "Supervisor",
            _ => "Realistic Hell",
        }
    }
    /// Aircraft volume multiplier (spawn rate and how many may be on the field).
    pub fn traffic_mult(&self) -> f32 {
        0.35 + self.level * 1.35
    }
    /// One-click automatic taxi routing allowed (otherwise the player must choose the taxiways).
    pub fn auto_taxi(&self) -> bool {
        self.level < 0.45
    }
    /// Aircraft stop at runway edges and wait for an explicit crossing clearance.
    pub fn crossing_clearance(&self) -> bool {
        self.level >= 0.25
    }
    /// Player-chosen routes may include a hold-short point and aircraft honour it.
    pub fn hold_short_required(&self) -> bool {
        self.level >= 0.5
    }
    /// Ground conflicts (aircraft nose-to-tail / head-on on the same taxiway) cost reputation.
    pub fn ground_conflicts(&self) -> bool {
        self.level >= 0.3
    }
    /// How fast pilots lose patience (higher = shorter fuse).
    pub fn impatience(&self) -> f32 {
        0.6 + self.level * 1.1
    }
    pub fn penalty_mult(&self) -> f32 {
        0.5 + self.level * 1.2
    }
}

impl GameState {
    /// Every reputation penalty goes through here so the difficulty's penalty multiplier applies to all of them.
    pub fn lose_reputation(&mut self, base: f32) {
        let k = self.difficulty.penalty_mult();
        self.profile.reputation = (self.profile.reputation - base.max(0.0) * k).clamp(0.0, 100.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind { Info, Instruction, Request, Warning, Incident, Score }

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub clock: String,
    pub kind: LogKind,
    pub callsign: String,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct ShiftStats {
    pub go_arounds: u32,
    pub incidents: u32,
    pub delays_s: f32,
    pub clearances: u32,
}

#[derive(Debug, Clone)]
pub struct GameState {
    pub mode: GameMode,
    pub current_airport: String,
    pub current_tower_idx: usize,
    pub time_of_day_hours: f32, // 0.0..24.0
    pub day_count: u32,
    pub time_scale: f32,
    pub weather: WeatherType,
    pub weather_timer_s: f32,
    pub wind_dir_deg: f32,
    pub wind_speed_kts: f32,
    pub visibility_m: f32,
    pub atis_letter: char,
    pub altimeter_inhg: f32,
    pub shift_period: ShiftPeriod,
    pub shift_elapsed_s: f32,
    pub shift_duration_s: f32,
    pub shift_movements: u32,
    pub first_tower_entry_seen: bool,
    pub story_ending_triggered: bool,
    pub profile: PlayerProfile,
    pub captions: CaptionQueue,
    pub chat_engine: ChatEngine,
    pub log: Vec<LogEntry>,
    pub stats: ShiftStats,
    pub difficulty: Difficulty,
    /// Scored shift: streak, objectives, popups, shift report (F-GAME-01).
    pub gamify: gamify::Gamify,
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            mode: GameMode::Landing,
            current_airport: "KSFO".to_string(),
            current_tower_idx: 0,
            time_of_day_hours: 17.25,
            day_count: 1,
            time_scale: 1.0,
            weather: WeatherType::Clear,
            weather_timer_s: 120.0,
            wind_dir_deg: 280.0,
            wind_speed_kts: 11.0,
            visibility_m: 16000.0,
            atis_letter: 'A',
            altimeter_inhg: 29.98,
            shift_period: ShiftPeriod::Afternoon,
            shift_elapsed_s: 0.0,
            shift_duration_s: 240.0,
            shift_movements: 0,
            first_tower_entry_seen: false,
            story_ending_triggered: false,
            profile: PlayerProfile::default(),
            captions: CaptionQueue::default(),
            chat_engine: ChatEngine::default(),
            log: Vec::new(),
            stats: ShiftStats::default(),
            difficulty: Difficulty::default(),
            gamify: gamify::Gamify::default(),
        }
    }
}

impl GameState {
    pub fn log_event(&mut self, kind: LogKind, callsign: &str, text: impl Into<String>) {
        let h = self.time_of_day_hours as u32 % 24;
        let m = (self.time_of_day_hours.fract() * 60.0) as u32;
        let sec = ((self.time_of_day_hours * 3600.0) as u32) % 60;
        self.log.push(LogEntry { clock: format!("{:02}:{:02}:{:02}Z", h, m, sec), kind, callsign: callsign.to_string(), text: text.into() });
        if self.log.len() > 600 {
            self.log.drain(0..100);
        }
    }

    pub fn sim_clock_min(&self) -> f32 {
        self.time_of_day_hours * 60.0
    }

    pub fn push_caption(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
    ) {
        let m = self.sim_clock_min();
        self.captions.push(speaker, badge, category, text, duration_s, m);
    }

    pub fn push_paced_caption(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        urgent: bool,
        do_interrupt: bool,
    ) {
        let m = self.sim_clock_min();
        self.captions
            .push_paced(speaker, badge, category, text, duration_s, m, urgent, do_interrupt);
    }

    pub fn advance_atis(&mut self) {
        let next = ((self.atis_letter as u8).saturating_sub(b'A') + 1) % 26;
        self.atis_letter = (b'A' + next) as char;
        self.altimeter_inhg = match self.weather {
            WeatherType::Thunderstorm => 29.64,
            WeatherType::Rain | WeatherType::WindShear => 29.82,
            WeatherType::Snow => 29.89,
            WeatherType::Fog => 30.04,
            WeatherType::Cloudy => 30.01,
            WeatherType::Clear => 30.14,
        };
    }

    pub fn start_story_chapter(&mut self, chapter_num: u8) {
        let ch = get_chapter(chapter_num).unwrap_or(&story::STORY_CHAPTERS[0]);
        self.mode = GameMode::Story;
        self.profile.story_chapter = ch.chapter_num;
        self.profile.unlocked_airports.insert(ch.airport_icao.to_string());
        self.current_airport = ch.airport_icao.to_string();
        self.current_tower_idx = 0;
        self.time_of_day_hours = ch.start_hour;
        self.weather = ch.initial_weather;
        self.shift_movements = 0;
        self.shift_elapsed_s = 0.0;
        self.story_ending_triggered = false;
        self.captions.active.clear();
        self.push_caption(
            ch.title,
            "STORY",
            CaptionCategory::System,
            ch.briefing,
            8.0,
        );
        for (spk, badge, txt) in ch.intro_captions {
            self.push_caption(*spk, *badge, CaptionCategory::Colleague, *txt, 6.5);
        }
    }

    pub fn start_freeform(&mut self, icao: &str, hour: Option<f32>, weather: Option<WeatherType>) {
        self.mode = GameMode::Freeform;
        self.profile.unlocked_airports.insert(icao.to_string());
        self.current_airport = icao.to_string();
        self.current_tower_idx = 0;
        if let Some(h) = hour {
            self.time_of_day_hours = h.rem_euclid(24.0);
        }
        if let Some(w) = weather {
            self.weather = w;
        }
        self.shift_movements = 0;
        self.shift_elapsed_s = 0.0;
        self.push_caption(
            "ATC Tower",
            icao,
            CaptionCategory::System,
            format!("Freeform shift initialized at {}. Press [E] on the computer or [Tab] for Radar.", icao),
            6.0,
        );
    }

    pub fn record_movement(&mut self, is_landing: bool) {
        self.shift_movements += 1;
        if is_landing {
            self.profile.total_landings += 1;
        } else {
            self.profile.total_takeoffs += 1;
        }
        self.profile.xp += 120;
        self.profile.budget += 220;
        self.profile.reputation = (self.profile.reputation + 0.8).min(100.0);
        self.profile.update_rank();

        if self.mode == GameMode::Story && !self.story_ending_triggered {
            if let Some(ch) = get_chapter(self.profile.story_chapter) {
                if self.shift_movements >= ch.target_movements {
                    self.profile.budget += ch.reward_budget;
                    self.profile.xp += 350;
                    self.profile.update_rank();
                    self.push_caption(
                        "Career Update",
                        "PROMOTION",
                        CaptionCategory::System,
                        ch.completion_caption,
                        9.0,
                    );
                    if ch.chapter_num >= 7 {
                        self.profile.story_completed = true;
                        self.story_ending_triggered = true;
                        self.profile.update_rank();
                        // Unlock all airports upon Story completion
                        for ap in crate::data::airports::all_airports() {
                            self.profile.unlocked_airports.insert(ap.icao.to_string());
                        }
                    } else {
                        self.start_story_chapter(ch.chapter_num + 1);
                    }
                }
            }
        }
    }

    pub fn buy_upgrade(&mut self, id: UpgradeId) -> Result<u8, String> {
        let lvl = self.profile.upgrade_level(id);
        let cost = upgrade_cost(id, lvl).ok_or_else(|| "Upgrade already at max level".to_string())?;
        if self.profile.budget < cost {
            return Err(format!("Need ${} (have ${})", cost, self.profile.budget));
        }
        self.profile.budget -= cost;
        let new_lvl = lvl + 1;
        self.profile.upgrades.insert(id, new_lvl);
        self.push_caption(
            "Procurement",
            "UPGRADE",
            CaptionCategory::System,
            format!("Installed {:?} Level {}!", id, new_lvl),
            5.0,
        );
        Ok(new_lvl)
    }

    pub fn unlock_or_transfer_airport(&mut self, icao: &str) -> Result<(), String> {
        let ap = crate::data::airports::find_airport(icao)
            .ok_or_else(|| format!("Unknown airport {}", icao))?;
        if !self.profile.unlocked_airports.contains(ap.icao) {
            if self.mode == GameMode::Freeform && self.profile.budget >= ap.unlock_cost {
                self.profile.budget -= ap.unlock_cost;
                self.profile.unlocked_airports.insert(ap.icao.to_string());
            } else if self.mode == GameMode::Freeform {
                return Err(format!(
                    "Need ${} to unlock {} (or enable sandbox transfer)",
                    ap.unlock_cost, ap.icao
                ));
            } else {
                return Err("Complete Story chapters to unlock this airport!".to_string());
            }
        }
        self.current_airport = ap.icao.to_string();
        self.current_tower_idx = 0;
        self.shift_movements = 0;
        self.shift_elapsed_s = 0.0;
        self.push_caption(
            "Transfer Complete",
            ap.icao,
            CaptionCategory::System,
            format!("Transferred to {} ({}) — {}", ap.name, ap.city, ap.famous_for),
            7.0,
        );
        Ok(())
    }

    pub fn export_save_code(&self) -> String {
        let snap = SaveSnapshot {
            version: 1,
            mode: self.mode,
            current_airport: self.current_airport.clone(),
            time_of_day_hours: self.time_of_day_hours,
            weather: self.weather,
            shift_period: self.shift_period,
            shift_movements: self.shift_movements,
            profile: self.profile.clone(),
            difficulty: Some(self.difficulty.level),
        };
        let json = serde_json::to_string(&snap).unwrap_or_default();
        format!("DFL1:{}", B64.encode(json.as_bytes()))
    }

    pub fn import_save_code(&mut self, code: &str) -> Result<(), String> {
        let trimmed = code.trim();
        let payload = trimmed
            .strip_prefix("DFL1:")
            .ok_or_else(|| "Invalid save code prefix (expected DFL1:)".to_string())?;
        let bytes = B64
            .decode(payload)
            .map_err(|e| format!("Save code decode failed: {}", e))?;
        let snap: SaveSnapshot =
            serde_json::from_slice(&bytes).map_err(|e| format!("Corrupt save data: {}", e))?;
        self.mode = if snap.mode == GameMode::Landing {
            GameMode::Freeform
        } else {
            snap.mode
        };
        self.current_airport = snap.current_airport;
        self.current_tower_idx = 0;
        self.time_of_day_hours = snap.time_of_day_hours;
        self.weather = snap.weather;
        self.shift_period = snap.shift_period;
        self.shift_movements = snap.shift_movements;
        self.profile = snap.profile;
        if let Some(d) = snap.difficulty {
            self.difficulty.level = d.clamp(0.0, 1.0);
        }
        self.chat_engine.swearing_enabled = self.profile.swearing_enabled;
        self.first_tower_entry_seen = true;
        self.push_caption(
            "Save Loaded",
            &self.current_airport.clone(),
            CaptionCategory::System,
            format!(
                "Welcome back, {} ({})! Resumed at {}.",
                self.profile.callsign, self.profile.rank, self.current_airport
            ),
            6.0,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_code_roundtrip() {
        let mut st = GameState::default();
        st.start_freeform("VHHX", Some(20.25), Some(WeatherType::Rain));
        st.profile.budget = 4321;
        st.profile.xp = 999;
        let code = st.export_save_code();
        assert!(code.starts_with("DFL1:"));

        let mut loaded = GameState::default();
        loaded.import_save_code(&code).expect("import should succeed");
        assert_eq!(loaded.current_airport, "VHHX");
        assert_eq!(loaded.profile.budget, 4321);
        assert_eq!(loaded.profile.xp, 999);
        assert_eq!(loaded.weather, WeatherType::Rain);
    }

    #[test]
    fn save_code_keeps_difficulty_and_reads_old_saves() {
        let mut st = GameState::default();
        st.start_freeform("KSFO", Some(12.0), Some(WeatherType::Clear));
        st.difficulty.level = 0.85;
        let code = st.export_save_code();
        let mut loaded = GameState::default();
        loaded.import_save_code(&code).unwrap();
        assert!((loaded.difficulty.level - 0.85).abs() < 1e-4);

        // a save written before the field existed keeps the current difficulty
        let json = String::from_utf8(B64.decode(code.trim_start_matches("DFL1:")).unwrap()).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v.as_object_mut().unwrap().remove("difficulty");
        let old = format!("DFL1:{}", B64.encode(v.to_string().as_bytes()));
        let mut l2 = GameState::default();
        l2.difficulty.level = 0.3;
        l2.import_save_code(&old).unwrap();
        assert!((l2.difficulty.level - 0.3).abs() < 1e-4);
    }

    #[test]
    fn story_progression_to_ending() {
        let mut st = GameState::default();
        st.start_story_chapter(1);
        for ch_idx in 1..=7 {
            assert_eq!(st.profile.story_chapter, ch_idx);
            let target = get_chapter(ch_idx).unwrap().target_movements;
            for i in 0..target {
                st.record_movement(i % 2 == 0);
            }
        }
        assert!(st.profile.story_completed);
        assert!(st.story_ending_triggered);
        assert_eq!(st.profile.unlocked_airports.len(), 28);
    }
}
