//! Caption / radio-traffic queue.
//!
//! The RADIO channel is strictly half-duplex like real VHF: at most one transmission is on the air at any time.
//! Everything that wants to talk on the radio (pilots, the player's controller calls, ground crews, emergencies)
//! is queued, ordered by priority (emergency > urgent > controller instruction > routine request > chatter) and
//! released with a realistic gap (0.3-1.2 s) after the previous transmission ended. Stale / duplicate queued
//! messages are dropped and the queue is capped. LOCAL (cab) conversations may overlap radio traffic but never
//! each other. The on-air time of a transmission follows the spoken duration (estimated from the words, or the
//! true audio length once the audio engine reports it via [`CaptionQueue::set_spoken_duration`]).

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

/// Who is talking (drives voice selection in the audio engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpeakerKind {
    /// The player's own controller voice (Tower / Ground calls).
    Controller,
    #[default]
    Pilot,
    /// Ground crews, ops patrol, ARFF.
    Ground,
    /// Colleagues in the tower cab.
    Colleague,
    /// PA announcements and everything else.
    Other,
}

/// Transmission priority; lower value = more important.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum TxPriority {
    Emergency = 0,
    Urgent = 1,
    /// Controller instructions and the readbacks that belong to them.
    Instruction = 2,
    #[default]
    Routine = 3,
    Chatter = 4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionEntry {
    pub id: u64,
    pub speaker: String,
    pub badge: String,
    pub channel: String,  // "RADIO" or "LOCAL"
    pub sfx_kind: String, // "radio", "local", "emergency"
    /// Legacy field (the "stepped on" feature was removed); always false.
    pub interrupted: bool,
    pub category: CaptionCategory,
    pub text: String,
    pub remaining_s: f32,
    pub total_s: f32,
    pub timestamp_str: String,
    #[serde(default)]
    pub speaker_kind: SpeakerKind,
    #[serde(default)]
    pub voice_key: String,
    #[serde(default)]
    pub priority: TxPriority,
    /// True when this caption is meant to be heard (everything except System captions / silent narration).
    #[serde(default)]
    pub spoken: bool,
}

/// A transmission that just went on the air; drained by the audio engine.
#[derive(Debug, Clone)]
pub struct StartedTx {
    pub id: u64,
    pub speaker: String,
    pub badge: String,
    pub text: String,
    pub category: CaptionCategory,
    pub channel: String,
    pub speaker_kind: SpeakerKind,
    pub voice_key: String,
    pub priority: TxPriority,
    /// Signal quality 0..1 (1 = strong/clean). `None` lets the audio engine derive it from the voice key.
    pub signal: Option<f32>,
    /// Estimated spoken duration used until the audio engine reports the true one.
    pub est_duration_s: f32,
}

#[derive(Debug, Clone)]
pub struct PendingCaption {
    pub speaker: String,
    pub badge: String,
    pub category: CaptionCategory,
    pub text: String,
    /// On-air / on-screen time once released (spoken estimate + small read tail, at least the caller minimum).
    pub duration_s: f32,
    pub sim_clock_min: f32,
    pub urgent: bool,
    pub kind: SpeakerKind,
    pub voice_key: String,
    pub priority: TxPriority,
    pub spoken: bool,
    pub signal: Option<f32>,
    /// Minimum channel idle time (since the previous transmission ended) before this one may start.
    pub gap_s: f32,
    pub enqueued_s: f32,
    pub ttl_s: f32,
    pub dedupe: Option<String>,
    pub chain_lead: Option<u64>,
    pub chain_follow: Option<u64>,
    pub seq: u64,
}

/// Builder-style request for [`CaptionQueue::submit`]. Everything but the four basic fields is optional.
#[derive(Debug, Clone)]
pub struct TxRequest {
    pub speaker: String,
    pub badge: String,
    pub category: CaptionCategory,
    pub text: String,
    /// Minimum on-screen time (the spoken duration wins if longer; values above 3 s are capped).
    pub min_duration_s: f32,
    pub sim_clock_min: f32,
    pub kind: Option<SpeakerKind>,
    pub priority: Option<TxPriority>,
    pub voice_key: Option<String>,
    pub gap_s: Option<f32>,
    pub ttl_s: Option<f32>,
    pub dedupe: Option<String>,
    pub chain_lead: Option<u64>,
    pub chain_follow: Option<u64>,
    pub signal: Option<f32>,
    pub silent: bool,
}

impl TxRequest {
    pub fn new(speaker: impl Into<String>, badge: impl Into<String>, category: CaptionCategory, text: impl Into<String>) -> Self {
        Self {
            speaker: speaker.into(),
            badge: badge.into(),
            category,
            text: text.into(),
            min_duration_s: 0.0,
            sim_clock_min: 0.0,
            kind: None,
            priority: None,
            voice_key: None,
            gap_s: None,
            ttl_s: None,
            dedupe: None,
            chain_lead: None,
            chain_follow: None,
            signal: None,
            silent: false,
        }
    }
    pub fn clock(mut self, sim_clock_min: f32) -> Self {
        self.sim_clock_min = sim_clock_min;
        self
    }
    pub fn min_duration(mut self, s: f32) -> Self {
        self.min_duration_s = s;
        self
    }
    pub fn kind(mut self, k: SpeakerKind) -> Self {
        self.kind = Some(k);
        self
    }
    pub fn priority(mut self, p: TxPriority) -> Self {
        self.priority = Some(p);
        self
    }
    pub fn voice_key(mut self, k: impl Into<String>) -> Self {
        self.voice_key = Some(k.into());
        self
    }
    pub fn gap(mut self, s: f32) -> Self {
        self.gap_s = Some(s);
        self
    }
    pub fn ttl(mut self, s: f32) -> Self {
        self.ttl_s = Some(s);
        self
    }
    pub fn dedupe(mut self, key: impl Into<String>) -> Self {
        self.dedupe = Some(key.into());
        self
    }
    pub fn signal(mut self, q: f32) -> Self {
        self.signal = Some(q);
        self
    }
    /// Caption only, never voiced (narration such as "X safely handled emergency!").
    pub fn silent(mut self) -> Self {
        self.silent = true;
        self
    }
}

const MAX_RADIO_PENDING: usize = 8;
const MAX_LOCAL_PENDING: usize = 6;
const MAX_ACTIVE: usize = 6;
const MAX_STARTED: usize = 32;
/// Audible tail kept on screen after the speech ends (squelch tail + read time).
const SPEECH_TAIL_S: f32 = 0.25;

#[derive(Debug, Clone, Default)]
pub struct CaptionQueue {
    pub next_id: u64,
    pub active: Vec<CaptionEntry>,
    pub history: VecDeque<CaptionEntry>,
    pub pending: VecDeque<PendingCaption>,
    /// Seconds the RADIO channel has been free since the last transmission ended.
    pub radio_idle_s: f32,
    /// Seconds the LOCAL channel has been free since the last conversation ended.
    pub local_idle_s: f32,
    /// Transmissions that went on the air and are waiting for the audio engine.
    pub started: Vec<StartedTx>,
    clock_s: f32,
    seq: u64,
    rng_state: u64,
    chain_expect: Option<u64>,
    next_chain: u64,
    recent: VecDeque<(u64, f32)>,
    idle_primed: bool,
}

fn is_radio_category(c: CaptionCategory) -> bool {
    matches!(c, CaptionCategory::Radio | CaptionCategory::GroundCrew | CaptionCategory::Emergency)
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Guess who is speaking from the legacy (speaker, category) pair.
pub fn infer_speaker_kind(speaker: &str, category: CaptionCategory) -> SpeakerKind {
    match category {
        CaptionCategory::Colleague => SpeakerKind::Colleague,
        CaptionCategory::GroundCrew => SpeakerKind::Ground,
        CaptionCategory::Environment | CaptionCategory::System => SpeakerKind::Other,
        CaptionCategory::Radio | CaptionCategory::Emergency => {
            let s = speaker.trim().to_lowercase();
            const CONTROLLERS: &[&str] = &["tower", "ground", "atis", "controller", "approach", "departure", "clearance", "you", "atc"];
            if CONTROLLERS.iter().any(|c| s == *c) || s.starts_with("tower ") || s.starts_with("ground ") {
                SpeakerKind::Controller
            } else if s.starts_with("ops ") || s.starts_with("ramp") || s.starts_with("tug") || s.starts_with("arff") || s.starts_with("fire") {
                SpeakerKind::Ground
            } else {
                SpeakerKind::Pilot
            }
        }
    }
}

/// Stable voice key: the same pilot/flight (or colleague, crew) always maps to the same key.
pub fn voice_key_for(speaker: &str, kind: SpeakerKind) -> String {
    let s = speaker.trim().to_lowercase();
    match kind {
        SpeakerKind::Controller => "controller".to_string(),
        SpeakerKind::Pilot => {
            let mut parts: Vec<&str> = s.split_whitespace().collect();
            while matches!(parts.last(), Some(&"heavy") | Some(&"super")) {
                parts.pop();
            }
            format!("pilot:{}", parts.join(" "))
        }
        SpeakerKind::Ground => format!("ground:{s}"),
        SpeakerKind::Colleague => format!("colleague:{s}"),
        SpeakerKind::Other => format!("other:{s}"),
    }
}

/// Estimate how long a caption takes to say. Controllers speak ~2.9 words/s, pilots a bit faster (~3.2 w/s);
/// digits are spoken one by one and are slower than average words.
pub fn estimate_speech_s(text: &str, kind: SpeakerKind) -> f32 {
    use crate::audio::normalise::{normalise, Item};
    let (word_s, digit_s) = match kind {
        SpeakerKind::Controller => (0.345, 0.40),
        SpeakerKind::Pilot => (0.31, 0.36),
        SpeakerKind::Ground | SpeakerKind::Colleague | SpeakerKind::Other => (0.33, 0.38),
    };
    let mut t: f32 = 0.0;
    for it in normalise(text) {
        match it {
            Item::Word { tok, .. } => {
                t += if crate::audio::normalise::is_digit_word(&tok) { digit_s } else { word_s };
            }
            Item::Break(crate::audio::normalise::Brk::Comma) => t += 0.14,
            Item::Break(crate::audio::normalise::Brk::Sentence) => t += 0.32,
        }
    }
    t.max(0.4)
}

impl CaptionQueue {
    fn rand01(&mut self) -> f32 {
        if self.rng_state == 0 {
            self.rng_state = 0x9E3779B97F4A7C15;
        }
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand01()
    }

    /// Reserve an id for chaining a controller call with its readback (see [`TxRequest::chain_lead`]).
    pub fn new_chain(&mut self) -> u64 {
        self.next_chain += 1;
        self.next_chain
    }

    fn channel_and_sfx(category: CaptionCategory) -> (String, String) {
        let ch = if is_radio_category(category) { "RADIO" } else { "LOCAL" };
        let sfx = match category {
            CaptionCategory::Emergency => "emergency",
            CaptionCategory::Radio | CaptionCategory::GroundCrew => "radio",
            CaptionCategory::Colleague | CaptionCategory::System | CaptionCategory::Environment => "local",
        };
        (ch.to_string(), sfx.to_string())
    }

    /// Legacy "immediate" push. Radio-type messages no longer talk over each other: they are queued behind the
    /// transmission in progress (and de-duplicated per speaker). System captions are shown immediately.
    pub fn push(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        sim_clock_min: f32,
    ) {
        let prio = match category {
            CaptionCategory::Emergency => TxPriority::Emergency,
            CaptionCategory::Radio => TxPriority::Routine,
            _ => TxPriority::Chatter,
        };
        self.submit(
            TxRequest::new(speaker, badge, category, text)
                .min_duration(duration_s)
                .clock(sim_clock_min)
                .priority(prio),
        );
    }

    /// Enqueues a caption with realistic spacing. `urgent` raises it to the controller-instruction tier
    /// (emergency category: top tier). `do_interrupt` is ignored: nobody steps on anybody any more.
    pub fn push_paced(
        &mut self,
        speaker: impl Into<String>,
        badge: impl Into<String>,
        category: CaptionCategory,
        text: impl Into<String>,
        duration_s: f32,
        sim_clock_min: f32,
        urgent: bool,
        _do_interrupt: bool,
    ) {
        let prio = match category {
            CaptionCategory::Emergency => TxPriority::Emergency,
            CaptionCategory::Radio if urgent => TxPriority::Instruction,
            CaptionCategory::Radio => TxPriority::Routine,
            _ if urgent => TxPriority::Routine,
            _ => TxPriority::Chatter,
        };
        self.submit(
            TxRequest::new(speaker, badge, category, text)
                .min_duration(duration_s)
                .clock(sim_clock_min)
                .priority(prio),
        );
    }

    /// A controller call followed (after the pilot's readback delay) by the pilot's readback, always in this
    /// order and back to back (no other transmission of equal or lower priority sneaks in between).
    #[allow(clippy::too_many_arguments)]
    pub fn push_exchange(
        &mut self,
        controller_speaker: &str,
        controller_badge: &str,
        call: impl Into<String>,
        pilot_speaker: &str,
        pilot_badge: &str,
        readback: impl Into<String>,
        sim_clock_min: f32,
    ) {
        self.push_exchange_with(TxPriority::Instruction, 60.0, controller_speaker, controller_badge, call, pilot_speaker, pilot_badge, readback, sim_clock_min);
    }

    /// Like [`push_exchange`](Self::push_exchange) with explicit priority / time-to-live (ambient traffic uses Routine).
    #[allow(clippy::too_many_arguments)]
    pub fn push_exchange_with(
        &mut self,
        prio: TxPriority,
        ttl_s: f32,
        controller_speaker: &str,
        controller_badge: &str,
        call: impl Into<String>,
        pilot_speaker: &str,
        pilot_badge: &str,
        readback: impl Into<String>,
        sim_clock_min: f32,
    ) {
        let chain = self.new_chain();
        self.submit(
            TxRequest::new(controller_speaker, controller_badge, CaptionCategory::Radio, call)
                .kind(SpeakerKind::Controller)
                .priority(prio)
                .clock(sim_clock_min)
                .ttl(ttl_s)
                .gap(0.4)
                .signal(0.97)
                .chain(chain, None),
        );
        self.submit(
            TxRequest::new(pilot_speaker, pilot_badge, CaptionCategory::Radio, readback)
                .kind(SpeakerKind::Pilot)
                .priority(prio)
                .clock(sim_clock_min)
                .ttl(ttl_s)
                .chain(0, Some(chain)),
        );
    }

    /// Submit a transmission. See the module docs for the queueing rules.
    pub fn submit(&mut self, req: TxRequest) {
        let kind = req.kind.unwrap_or_else(|| infer_speaker_kind(&req.speaker, req.category));
        let spoken = req.category != CaptionCategory::System && !req.silent;
        if req.category == CaptionCategory::System {
            // UI feedback: shown at once, never voiced, not part of any channel
            let dur = req.min_duration_s.max(1.5);
            self.emit(PendingCaption {
                speaker: req.speaker,
                badge: req.badge,
                category: req.category,
                text: req.text,
                duration_s: dur,
                sim_clock_min: req.sim_clock_min,
                urgent: true,
                kind,
                voice_key: String::new(),
                priority: TxPriority::Urgent,
                spoken: false,
                signal: None,
                gap_s: 0.0,
                enqueued_s: self.clock_s,
                ttl_s: 0.0,
                dedupe: None,
                chain_lead: None,
                chain_follow: None,
                seq: 0,
            });
            return;
        }
        let radio = is_radio_category(req.category);
        let priority = req.priority.unwrap_or(match req.category {
            CaptionCategory::Emergency => TxPriority::Emergency,
            CaptionCategory::Radio => TxPriority::Routine,
            _ => TxPriority::Chatter,
        });
        let est = if spoken { estimate_speech_s(&req.text, kind) } else { 1.5 };
        let duration_s = if spoken {
            (est + 0.4).max(req.min_duration_s.min(3.0)).max(1.2)
        } else {
            req.min_duration_s.max(est + 0.4)
        };
        let ttl_s = req.ttl_s.unwrap_or(match priority {
            TxPriority::Emergency => 40.0,
            TxPriority::Urgent => 30.0,
            TxPriority::Instruction => 45.0,
            TxPriority::Routine => 20.0,
            TxPriority::Chatter => 14.0,
        });
        let gap_s = match req.gap_s {
            Some(g) => g,
            None => {
                if !radio {
                    self.rand_range(0.6, 1.4)
                } else if priority == TxPriority::Emergency {
                    self.rand_range(0.3, 0.5)
                } else {
                    match kind {
                        SpeakerKind::Controller => self.rand_range(0.4, 0.7),
                        // readback delay: the pilot takes a moment to key up
                        SpeakerKind::Pilot if req.chain_follow.is_some() => self.rand_range(0.7, 1.2),
                        SpeakerKind::Pilot => self.rand_range(0.5, 1.1),
                        _ => self.rand_range(0.6, 1.2),
                    }
                }
            }
        };
        // identical text recently spoken by the same speaker: pilots do not repeat themselves word for word
        let text_hash = hash_str(&format!("{}|{}", req.speaker, req.text));
        if priority >= TxPriority::Routine && req.chain_follow.is_none() {
            self.recent.retain(|(_, t)| self.clock_s - *t < 12.0);
            if self.recent.iter().any(|(h, _)| *h == text_hash) {
                return;
            }
        }
        let dedupe = req.dedupe.or_else(|| {
            if priority >= TxPriority::Routine {
                Some(format!("{}|{}", req.speaker, req.badge))
            } else {
                None
            }
        });
        let voice_key = req.voice_key.unwrap_or_else(|| voice_key_for(&req.speaker, kind));
        self.seq += 1;
        let p = PendingCaption {
            speaker: req.speaker,
            badge: req.badge,
            category: req.category,
            text: req.text,
            duration_s,
            sim_clock_min: req.sim_clock_min,
            urgent: priority <= TxPriority::Instruction,
            kind,
            voice_key,
            priority,
            spoken,
            signal: req.signal,
            gap_s,
            enqueued_s: self.clock_s,
            ttl_s,
            dedupe,
            chain_lead: req.chain_lead.filter(|c| *c != 0),
            chain_follow: req.chain_follow,
            seq: self.seq,
        };
        // same speaker already waiting with the same kind of message: the newer text replaces the older one
        if let Some(key) = &p.dedupe {
            if let Some(existing) = self.pending.iter_mut().find(|q| q.dedupe.as_ref() == Some(key) && is_radio_category(q.category) == radio) {
                existing.text = p.text;
                existing.duration_s = p.duration_s;
                existing.enqueued_s = self.clock_s;
                return;
            }
        }
        // cap the queue: drop the oldest non-urgent message first
        let cap = if radio { MAX_RADIO_PENDING } else { MAX_LOCAL_PENDING };
        while self.pending.iter().filter(|q| is_radio_category(q.category) == radio).count() >= cap {
            let victim = self
                .pending
                .iter()
                .enumerate()
                .filter(|(_, q)| is_radio_category(q.category) == radio)
                .max_by(|(_, a), (_, b)| a.priority.cmp(&b.priority).then(b.seq.cmp(&a.seq)))
                .map(|(i, q)| (i, q.priority));
            match victim {
                Some((i, vp)) if vp >= TxPriority::Routine || p.priority < vp => {
                    self.pending.remove(i);
                }
                // everything queued is more important than the newcomer
                _ => return,
            }
        }
        self.pending.push_back(p);
    }

    fn emit(&mut self, p: PendingCaption) {
        self.next_id += 1;
        let mins = (p.sim_clock_min as u32) % 1440;
        let (h, m) = (mins / 60, mins % 60);
        let (channel, sfx_kind) = Self::channel_and_sfx(p.category);
        if p.category != CaptionCategory::System {
            if channel == "RADIO" {
                self.radio_idle_s = 0.0;
            } else {
                self.local_idle_s = 0.0;
            }
        }
        self.chain_expect = p.chain_lead;
        if p.spoken {
            let h = hash_str(&format!("{}|{}", p.speaker, p.text));
            self.recent.push_back((h, self.clock_s));
            while self.recent.len() > 24 {
                self.recent.pop_front();
            }
        }
        let entry = CaptionEntry {
            id: self.next_id,
            speaker: p.speaker.clone(),
            badge: p.badge.clone(),
            channel: channel.clone(),
            sfx_kind,
            interrupted: false,
            category: p.category,
            text: p.text.clone(),
            remaining_s: p.duration_s,
            total_s: p.duration_s,
            timestamp_str: format!("{:02}:{:02}Z", h, m),
            speaker_kind: p.kind,
            voice_key: p.voice_key.clone(),
            priority: p.priority,
            spoken: p.spoken,
        };
        if p.spoken {
            self.started.push(StartedTx {
                id: entry.id,
                speaker: p.speaker,
                badge: p.badge,
                text: p.text,
                category: p.category,
                channel,
                speaker_kind: p.kind,
                voice_key: p.voice_key,
                priority: p.priority,
                signal: p.signal,
                est_duration_s: p.duration_s,
            });
            if self.started.len() > MAX_STARTED {
                let excess = self.started.len() - MAX_STARTED;
                self.started.drain(0..excess);
            }
        }
        while self.active.len() >= MAX_ACTIVE {
            // never evict a speaking caption while a silent one can go instead
            let idx = self.active.iter().position(|c| !c.spoken).unwrap_or(0);
            self.active.remove(idx);
        }
        self.active.push(entry.clone());
        self.history.push_front(entry);
        while self.history.len() > 80 {
            self.history.pop_back();
        }
    }

    /// Take the list of transmissions that went on the air since the last call.
    pub fn take_started(&mut self) -> Vec<StartedTx> {
        std::mem::take(&mut self.started)
    }

    /// The audio engine knows how long the speech really is: keep the caption (and the radio channel) occupied
    /// for exactly that long.
    pub fn set_spoken_duration(&mut self, id: u64, speech_s: f32) {
        let total = (speech_s + SPEECH_TAIL_S).max(0.5);
        if let Some(c) = self.active.iter_mut().find(|c| c.id == id) {
            let elapsed = (c.total_s - c.remaining_s).max(0.0);
            c.total_s = total;
            c.remaining_s = (total - elapsed).max(0.05);
        }
        if let Some(h) = self.history.iter_mut().find(|c| c.id == id) {
            h.total_s = total;
        }
    }

    /// True while somebody is transmitting on the radio channel.
    pub fn radio_busy(&self) -> bool {
        self.active.iter().any(|c| c.channel == "RADIO" && c.remaining_s > 0.0)
    }

    fn pick_next(&self, radio: bool) -> Option<usize> {
        let best = self
            .pending
            .iter()
            .enumerate()
            .filter(|(_, p)| is_radio_category(p.category) == radio)
            .min_by_key(|(_, p)| (p.priority, p.seq))?;
        if let Some(c) = self.chain_expect {
            if best.1.priority != TxPriority::Emergency {
                if let Some((i, _)) = self.pending.iter().enumerate().find(|(_, p)| p.chain_follow == Some(c) && is_radio_category(p.category) == radio) {
                    return Some(i);
                }
            }
        }
        Some(best.0)
    }

    fn try_launch(&mut self, radio: bool) {
        let busy = self.active.iter().any(|c| (c.channel == "RADIO") == radio && c.category != CaptionCategory::System);
        if busy {
            return;
        }
        let idle = if radio { self.radio_idle_s } else { self.local_idle_s };
        if let Some(i) = self.pick_next(radio) {
            if idle >= self.pending[i].gap_s {
                if let Some(p) = self.pending.remove(i) {
                    self.emit(p);
                }
            }
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if !self.idle_primed {
            // channels start quiet: the first caller does not have to wait for a gap
            self.idle_primed = true;
            self.radio_idle_s = 10.0;
            self.local_idle_s = 10.0;
        }
        self.clock_s += dt;
        for c in &mut self.active {
            c.remaining_s -= dt;
        }
        self.active.retain(|c| c.remaining_s > 0.0);

        let radio_busy = self.active.iter().any(|c| c.channel == "RADIO" && c.category != CaptionCategory::System);
        let local_busy = self.active.iter().any(|c| c.channel == "LOCAL" && c.category != CaptionCategory::System);
        if radio_busy {
            self.radio_idle_s = 0.0;
        } else {
            self.radio_idle_s += dt;
        }
        if local_busy {
            self.local_idle_s = 0.0;
        } else {
            self.local_idle_s += dt;
        }

        // stale messages are given up on (the pilot would have repeated or the moment has passed)
        let now = self.clock_s;
        self.pending.retain(|p| now - p.enqueued_s <= p.ttl_s);
        if self.chain_expect.is_some() && !self.pending.iter().any(|p| p.chain_follow == self.chain_expect) {
            self.chain_expect = None;
        }

        self.try_launch(true);
        self.try_launch(false);
    }
}

impl TxRequest {
    /// Link a controller call (`lead` = chain id) with its readback (`follow` = same id).
    pub fn chain(mut self, lead: u64, follow: Option<u64>) -> Self {
        self.chain_lead = Some(lead);
        self.chain_follow = follow;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radio_active(q: &CaptionQueue) -> usize {
        q.active.iter().filter(|c| c.channel == "RADIO").count()
    }

    #[test]
    fn radio_is_half_duplex_under_heavy_load() {
        let mut q = CaptionQueue::default();
        let mut x: u64 = 12345;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let cats = [CaptionCategory::Radio, CaptionCategory::GroundCrew, CaptionCategory::Emergency, CaptionCategory::Radio, CaptionCategory::Colleague];
        let mut last_end: Option<f32> = None;
        let mut t = 0.0f32;
        let mut seen_ids = std::collections::HashSet::new();
        let mut max_gap_violation = 0.0f32;
        let mut started_total = 0;
        for step in 0..12000 {
            // 0.05 s ticks = 600 s
            if next() % 4 == 0 {
                let r = next();
                let cat = cats[(r % cats.len() as u64) as usize];
                let who = format!("UNITED {}", 100 + (next() % 30));
                let text = format!("Tower, {} request taxi with information {} number {} for departure", who, r % 9, step);
                match r % 3 {
                    0 => q.push(&who, "REQUEST", cat, text, 4.0, 600.0),
                    1 => q.push_paced(&who, "RAMP", cat, text, 5.0, 600.0, r % 2 == 0, true),
                    _ => q.push_exchange("Tower", "TWR", format!("{who}, runway 28L cleared to land"), &who, "CLR", format!("Cleared to land runway 28L {who} #{step}"), 600.0),
                }
            }
            q.tick(0.05);
            t += 0.05;
            assert!(radio_active(&q) <= 1, "two radio captions active at t={t}: {:?}", q.active.iter().map(|c| &c.text).collect::<Vec<_>>());
            let local = q.active.iter().filter(|c| c.channel == "LOCAL" && c.category != CaptionCategory::System).count();
            assert!(local <= 1, "two local conversations overlap at t={t}");
            for c in q.active.iter().filter(|c| c.channel == "RADIO") {
                if seen_ids.insert(c.id) {
                    started_total += 1;
                    if let Some(e) = last_end {
                        let gap = t - e;
                        if gap < 0.3 {
                            max_gap_violation = max_gap_violation.max(0.3 - gap);
                        }
                    }
                }
            }
            if radio_active(&q) == 1 {
                last_end = Some(t + q.active.iter().filter(|c| c.channel == "RADIO").map(|c| c.remaining_s).fold(0.0, f32::max));
            }
            assert!(q.pending.len() <= MAX_RADIO_PENDING + MAX_LOCAL_PENDING);
        }
        assert!(started_total > 20, "load test should have produced traffic, got {started_total}");
        assert!(max_gap_violation < 0.06, "gap between consecutive transmissions too short by {max_gap_violation}");
    }

    #[test]
    fn instructions_go_before_routine_and_chain_stays_together() {
        let mut q = CaptionQueue::default();
        q.push("A1", "X", CaptionCategory::Radio, "Tower, Alpha one on the ramp ready to taxi", 3.0, 0.0);
        q.tick(0.05); // A1 is on the air
        q.push_paced("B2", "REQ", CaptionCategory::Radio, "Tower, Bravo two ready", 3.0, 0.0, false, false);
        q.push_paced("C3", "REQ", CaptionCategory::Radio, "Tower, Charlie three ready", 3.0, 0.0, false, false);
        q.push_exchange("Tower", "TWR", "Delta four, cleared to land", "D4", "RB", "Cleared to land Delta four", 0.0);
        q.push_paced("E5", "MAYDAY", CaptionCategory::Emergency, "Mayday mayday mayday Echo five", 3.0, 0.0, true, false);
        let mut order = vec![];
        for _ in 0..4000 {
            q.tick(0.05);
            for c in &q.active {
                if c.channel == "RADIO" && !order.contains(&c.speaker) {
                    order.push(c.speaker.clone());
                }
            }
        }
        assert_eq!(order, vec!["A1", "E5", "Tower", "D4", "B2", "C3"], "order was {order:?}");
    }

    #[test]
    fn repeated_nags_do_not_stack_and_queue_is_capped() {
        let mut q = CaptionQueue::default();
        q.push("X1", "Y", CaptionCategory::Radio, "Tower, long transmission one two three four five six seven", 3.0, 0.0);
        q.tick(0.05);
        for i in 0..6 {
            q.push("N9", "REQUEST", CaptionCategory::Radio, format!("Tower, November nine again, holding short {i}"), 4.0, 0.0);
        }
        assert_eq!(q.pending.len(), 1, "same speaker nags must collapse into one queued call");
        assert!(q.pending[0].text.ends_with('5'), "newest wording wins");
        for i in 0..40 {
            q.push(format!("P{i}"), "R", CaptionCategory::Radio, format!("Tower request number {i}"), 3.0, 0.0);
        }
        assert!(q.pending.len() <= MAX_RADIO_PENDING);
    }

    #[test]
    fn stale_messages_expire() {
        let mut q = CaptionQueue::default();
        q.push_paced("A", "X", CaptionCategory::Radio, "Alpha is talking for quite a long time about nothing in particular here", 3.0, 0.0, false, false);
        q.tick(0.05);
        q.push_paced("B", "X", CaptionCategory::Radio, "Bravo waits", 3.0, 0.0, false, false);
        q.pending[0].ttl_s = 1.0;
        for _ in 0..40 {
            q.tick(0.05);
        }
        assert!(q.pending.is_empty() || q.pending.iter().all(|p| p.speaker != "B") || radio_active(&q) == 1);
        let mut q = CaptionQueue::default();
        q.push_paced("A", "X", CaptionCategory::Radio, "Alpha is talking for quite a long time about nothing in particular here", 3.0, 0.0, false, false);
        q.tick(0.05);
        q.push_paced("B", "X", CaptionCategory::Radio, "Bravo waits", 3.0, 0.0, false, false);
        q.pending[0].ttl_s = 0.5;
        for _ in 0..40 {
            q.tick(0.05);
        }
        assert!(q.pending.is_empty(), "stale pending message must be dropped");
    }

    #[test]
    fn local_conversations_overlap_radio_but_not_each_other() {
        let mut q = CaptionQueue::default();
        q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0, 0.0);
        q.push("Anna", "GND", CaptionCategory::Colleague, "Looks busy today", 3.0, 0.0);
        q.push("Ben", "LOC", CaptionCategory::Colleague, "Coffee anyone", 3.0, 0.0);
        q.tick(0.05);
        assert_eq!(q.active.len(), 2, "one radio and one local at once");
        assert_eq!(q.pending.len(), 1);
    }

    #[test]
    fn spoken_duration_overrides_estimate() {
        let mut q = CaptionQueue::default();
        q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0, 0.0);
        q.tick(0.05);
        let id = q.active[0].id;
        assert_eq!(q.take_started().len(), 1);
        q.set_spoken_duration(id, 7.0);
        assert!((q.active[0].total_s - 7.25).abs() < 1e-3);
        assert!(q.active[0].remaining_s > 7.0);
    }

    #[test]
    fn duration_follows_speech_rate() {
        let short = estimate_speech_s("Wilco, United four five six.", SpeakerKind::Pilot);
        let long = estimate_speech_s("United four five six, runway two eight left, cleared to land, wind two seven zero at one one", SpeakerKind::Controller);
        assert!(short < long);
        let words = 17.0;
        let wps = words / long;
        assert!((2.2..3.4).contains(&wps), "controller rate {wps} w/s");
    }

    #[test]
    fn system_captions_are_immediate_and_silent() {
        let mut q = CaptionQueue::default();
        q.push("UAL1", "X", CaptionCategory::Radio, "Tower, United one checking in", 3.0, 0.0);
        q.tick(0.05);
        q.push("System", "INFO", CaptionCategory::System, "Saved.", 2.0, 0.0);
        assert_eq!(q.active.len(), 2);
        assert!(!q.active[1].spoken);
        assert_eq!(q.take_started().len(), 1);
    }
}
