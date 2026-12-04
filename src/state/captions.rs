use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptionCategory {
    Radio,
    Colleague,
    GroundCrew,
    System,
    Emergency,
    Environment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionEntry {
    pub id: u64,
    pub speaker: String,
    pub badge: String,
    pub channel: String, // "RADIO" or "LOCAL"
    pub category: CaptionCategory,
    pub text: String,
    pub remaining_s: f32,
    pub total_s: f32,
    pub timestamp_str: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CaptionQueue {
    pub next_id: u64,
    pub active: Vec<CaptionEntry>,
    pub history: VecDeque<CaptionEntry>,
}

impl CaptionQueue {
    pub fn push(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        sim_clock_min: f32,
    ) {
        self.next_id += 1;
        let mins = (sim_clock_min as u32) % 1440;
        let h = mins / 60;
        let m = mins % 60;
        let channel = match category {
            CaptionCategory::Radio | CaptionCategory::GroundCrew | CaptionCategory::Emergency => {
                "RADIO".to_string()
            }
            CaptionCategory::Colleague | CaptionCategory::System | CaptionCategory::Environment => {
                "LOCAL".to_string()
            }
        };
        let entry = CaptionEntry {
            id: self.next_id,
            speaker: speaker.into(),
            badge: badge.into(),
            channel,
            category,
            text: text.into(),
            remaining_s: duration_s,
            total_s: duration_s,
            timestamp_str: format!("{:02}:{:02}Z", h, m),
        };
        if self.active.len() >= 4 {
            self.active.remove(0);
        }
        self.active.push(entry.clone());
        self.history.push_front(entry);
        while self.history.len() > 80 {
            self.history.pop_back();
        }
    }

    pub fn tick(&mut self, dt: f32) {
        for c in &mut self.active {
            c.remaining_s -= dt;
        }
        self.active.retain(|c| c.remaining_s > 0.0);
    }
}
