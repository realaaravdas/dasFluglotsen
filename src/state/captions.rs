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
    pub sfx_kind: String, // "radio", "local", "emergency", "stepped_on"
    pub interrupted: bool,
    pub category: CaptionCategory,
    pub text: String,
    pub remaining_s: f32,
    pub total_s: f32,
    pub timestamp_str: String,
}

#[derive(Debug, Clone)]
pub struct PendingCaption {
    pub speaker: String,
    pub badge: String,
    pub category: CaptionCategory,
    pub text: String,
    pub duration_s: f32,
    pub sim_clock_min: f32,
    pub urgent: bool,
    pub stepped_on: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CaptionQueue {
    pub next_id: u64,
    pub active: Vec<CaptionEntry>,
    pub history: VecDeque<CaptionEntry>,
    pub pending: VecDeque<PendingCaption>,
    pub radio_cooldown_s: f32,
    pub local_cooldown_s: f32,
}

impl CaptionQueue {
    fn channel_and_sfx(category: CaptionCategory, stepped_on: bool) -> (String, String) {
        let ch = match category {
            CaptionCategory::Radio | CaptionCategory::GroundCrew | CaptionCategory::Emergency => {
                "RADIO".to_string()
            }
            CaptionCategory::Colleague | CaptionCategory::System | CaptionCategory::Environment => {
                "LOCAL".to_string()
            }
        };
        let sfx = if stepped_on {
            "stepped_on".to_string()
        } else {
            match category {
                CaptionCategory::Emergency => "emergency".to_string(),
                CaptionCategory::Radio | CaptionCategory::GroundCrew => "radio".to_string(),
                CaptionCategory::Colleague | CaptionCategory::System | CaptionCategory::Environment => {
                    "local".to_string()
                }
            }
        };
        (ch, sfx)
    }

    pub fn push(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        sim_clock_min: f32,
    ) {
        // Immediate push (used for direct player feedback / story intro)
        self.emit_now(
            speaker.into(),
            badge.into(),
            category,
            text.into(),
            duration_s,
            sim_clock_min,
            false,
        );
    }

    /// Enqueues a caption with realistic spacing between radio/local messages.
    /// When `allow_interrupt` is true and a fresh message is on the same channel,
    /// callers can pass `do_interrupt = true` (~7% rare occasion) to talk over it!
    pub fn push_paced(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        sim_clock_min: f32,
        urgent: bool,
        do_interrupt: bool,
    ) {
        let spk = speaker.into();
        let bdg = badge.into();
        let txt = text.into();

        if do_interrupt {
            let target_ch = if matches!(
                category,
                CaptionCategory::Radio | CaptionCategory::GroundCrew | CaptionCategory::Emergency
            ) {
                "RADIO"
            } else {
                "LOCAL"
            };
            if let Some(prev) = self.active.iter_mut().rev().find(|c| {
                c.channel == target_ch && !c.interrupted && c.remaining_s > c.total_s * 0.55
            }) {
                // Truncate the interrupted message mid-sentence!
                let words: Vec<&str> = prev.text.split_whitespace().collect();
                let cut = (words.len() / 2).max(2).min(words.len());
                prev.text = format!("{}— [STEPPED ON]", words[..cut].join(" "));
                prev.interrupted = true;
                prev.remaining_s = prev.remaining_s.min(2.4);
                self.emit_now(spk, bdg, category, txt, duration_s, sim_clock_min, true);
                return;
            }
        }

        if self.pending.len() < 12 {
            self.pending.push_back(PendingCaption {
                speaker: spk,
                badge: bdg,
                category,
                text: txt,
                duration_s,
                sim_clock_min,
                urgent,
                stepped_on: false,
            });
        }
    }

    fn emit_now(
        &mut self,
        speaker: String,
        badge: String,
        category: CaptionCategory,
        text: String,
        duration_s: f32,
        sim_clock_min: f32,
        stepped_on: bool,
    ) {
        self.next_id += 1;
        let mins = (sim_clock_min as u32) % 1440;
        let h = mins / 60;
        let m = mins % 60;
        let (channel, sfx_kind) = Self::channel_and_sfx(category, stepped_on);
        if channel == "RADIO" {
            self.radio_cooldown_s = 2.4;
        } else {
            self.local_cooldown_s = 1.6;
        }
        let entry = CaptionEntry {
            id: self.next_id,
            speaker,
            badge,
            channel,
            sfx_kind,
            interrupted: false,
            category,
            text,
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
        self.radio_cooldown_s = (self.radio_cooldown_s - dt).max(0.0);
        self.local_cooldown_s = (self.local_cooldown_s - dt).max(0.0);

        for c in &mut self.active {
            c.remaining_s -= dt;
        }
        self.active.retain(|c| c.remaining_s > 0.0);

        // Pop next paced caption whose channel cooldown has elapsed
        if let Some(idx) = self.pending.iter().position(|p| {
            let is_radio = matches!(
                p.category,
                CaptionCategory::Radio | CaptionCategory::GroundCrew | CaptionCategory::Emergency
            );
            if p.urgent {
                if is_radio {
                    self.radio_cooldown_s <= 1.8
                } else {
                    self.local_cooldown_s <= 1.1
                }
            } else if is_radio {
                self.radio_cooldown_s <= 0.0
            } else {
                self.local_cooldown_s <= 0.0
            }
        }) {
            if let Some(p) = self.pending.remove(idx) {
                self.emit_now(
                    p.speaker,
                    p.badge,
                    p.category,
                    p.text,
                    p.duration_s,
                    p.sim_clock_min,
                    p.stepped_on,
                );
            }
        }
    }
}
