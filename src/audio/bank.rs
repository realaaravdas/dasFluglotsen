//! Voice banks: `assets/audio/<voice_id>.bank` (raw mono PCM s16le) + `<voice_id>.json` (index) and the
//! deterministic voice registry (callsign/airline/colleague -> stable voice).

use crate::state::captions::SpeakerKind;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const BANK_RATE: u32 = 16_000;

#[derive(Debug, Clone, Default)]
pub struct VoiceMeta {
    pub id: String,
    pub gender: String,
    pub accent: String,
    pub roles: Vec<String>,
    pub description: String,
}

impl VoiceMeta {
    fn from_json(v: &Value) -> Option<Self> {
        let id = v.get("id").or_else(|| v.get("voice_id"))?.as_str()?.to_string();
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let roles = v
            .get("roles")
            .and_then(|r| r.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| x.to_lowercase()).collect())
            .unwrap_or_default();
        Some(Self { id, gender: s("gender"), accent: s("accent"), roles, description: s("description") })
    }
}

#[derive(Debug, Clone)]
pub struct VoiceBank {
    pub meta: VoiceMeta,
    pub sample_rate: u32,
    pcm: Vec<i16>,
    words: HashMap<String, (usize, usize)>,
    phrases: HashMap<String, (usize, usize)>,
    pub max_phrase_words: usize,
}

fn read_ranges(v: Option<&Value>, pcm_len: usize) -> HashMap<String, (usize, usize)> {
    let mut m = HashMap::new();
    if let Some(obj) = v.and_then(|x| x.as_object()) {
        for (k, val) in obj {
            if let Some(a) = val.as_array() {
                if a.len() >= 2 {
                    if let (Some(o), Some(l)) = (a[0].as_u64(), a[1].as_u64()) {
                        let (o, l) = (o as usize, l as usize);
                        if l > 0 && o.checked_add(l).map(|e| e <= pcm_len).unwrap_or(false) {
                            m.insert(k.to_lowercase(), (o, l));
                        }
                    }
                }
            }
        }
    }
    m
}

/// Alternative spellings tried when a token is not in a bank.
pub fn aliases(tok: &str) -> &'static [&'static str] {
    match tok {
        "three" => &["tree"],
        "tree" => &["three"],
        "four" => &["fower"],
        "fower" => &["four"],
        "five" => &["fife"],
        "fife" => &["five"],
        "nine" => &["niner"],
        "niner" => &["nine"],
        "alpha" => &["alfa"],
        "alfa" => &["alpha"],
        "juliett" => &["juliet"],
        "juliet" => &["juliett"],
        "xray" => &["x-ray", "x"],
        "center" => &["centre"],
        "centre" => &["center"],
        "point" => &["decimal"],
        "decimal" => &["point"],
        "okay" => &["ok"],
        _ => &[],
    }
}

impl VoiceBank {
    pub fn from_parts(
        meta: VoiceMeta,
        sample_rate: u32,
        pcm: Vec<i16>,
        words: HashMap<String, (usize, usize)>,
        phrases: HashMap<String, (usize, usize)>,
    ) -> Self {
        let max_phrase_words = phrases.keys().map(|k| k.split_whitespace().count()).max().unwrap_or(1);
        Self { meta, sample_rate: sample_rate.max(1), pcm, words, phrases, max_phrase_words }
    }

    pub fn load(dir: &Path, id: &str) -> Result<Self, String> {
        let jp = dir.join(format!("{id}.json"));
        let bp = dir.join(format!("{id}.bank"));
        let jtxt = std::fs::read_to_string(&jp).map_err(|e| format!("{}: {e}", jp.display()))?;
        let v: Value = serde_json::from_str(&jtxt).map_err(|e| format!("{}: {e}", jp.display()))?;
        let bytes = std::fs::read(&bp).map_err(|e| format!("{}: {e}", bp.display()))?;
        let pcm: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        let mut meta = VoiceMeta::from_json(&v).unwrap_or_default();
        if meta.id.is_empty() {
            meta.id = id.to_string();
        }
        let sr = v.get("sample_rate").and_then(|x| x.as_u64()).unwrap_or(BANK_RATE as u64) as u32;
        let words = read_ranges(v.get("words"), pcm.len());
        let phrases = read_ranges(v.get("phrases"), pcm.len());
        Ok(Self::from_parts(meta, sr, pcm, words, phrases))
    }

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn phrase(&self, key: &str) -> Option<&[i16]> {
        self.phrases.get(key).map(|&(o, l)| &self.pcm[o..o + l])
    }

    pub fn has_phrases(&self) -> bool {
        !self.phrases.is_empty()
    }

    pub fn word(&self, tok: &str) -> Option<&[i16]> {
        self.words.get(tok).map(|&(o, l)| &self.pcm[o..o + l])
    }

    /// Word lookup that also tries aliases ("three" <-> "tree", "juliett" <-> "juliet", ...) and a few
    /// punctuation-stripped variants.
    pub fn lookup_word(&self, tok: &str) -> Option<&[i16]> {
        if let Some(c) = self.word(tok) {
            return Some(c);
        }
        for a in aliases(tok) {
            if let Some(c) = self.word(a) {
                return Some(c);
            }
        }
        if tok.contains('\'') {
            let t: String = tok.chars().filter(|c| *c != '\'').collect();
            return self.word(&t);
        }
        None
    }
}

/// Where to look for `assets/audio`.
pub fn find_audio_dir() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("DFL_AUDIO_DIR") {
        cands.push(PathBuf::from(p));
    }
    cands.push(PathBuf::from("assets/audio"));
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..4 {
            if let Some(dir) = d {
                cands.push(dir.join("assets/audio"));
                d = dir.parent().map(|p| p.to_path_buf());
            } else {
                break;
            }
        }
    }
    cands.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/audio")));
    cands.into_iter().find(|p| p.is_dir())
}

fn role_matches(kind: SpeakerKind, role: &str) -> bool {
    let r = role.to_lowercase();
    let any = |names: &[&str]| names.iter().any(|n| r.contains(n));
    match kind {
        SpeakerKind::Controller => any(&["controller", "atc", "tower"]),
        SpeakerKind::Pilot => any(&["pilot", "captain", "airline", "crew_air"]),
        SpeakerKind::Ground => any(&["ground", "ramp", "ops", "vehicle", "crew"]),
        SpeakerKind::Colleague => any(&["colleague", "controller", "atc", "supervisor", "tower"]),
        SpeakerKind::Other => true,
    }
}

pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    // final avalanche so that similar keys ("united 456"/"united 457") spread over the voices
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h
}

#[derive(Default)]
pub struct VoiceRegistry {
    pub dir: Option<PathBuf>,
    voices: Vec<VoiceMeta>,
    banks: HashMap<String, Option<Arc<VoiceBank>>>,
    assigned: HashMap<String, String>,
    pub scan_age_s: f32,
    controller_override: Option<String>,
}

impl VoiceRegistry {
    pub fn new() -> Self {
        let mut r = Self { dir: find_audio_dir(), controller_override: std::env::var("DFL_CONTROLLER_VOICE").ok(), ..Default::default() };
        r.scan();
        r
    }

    /// Registry over in-memory banks (tests).
    pub fn from_banks(banks: Vec<VoiceBank>) -> Self {
        let mut r = Self::default();
        for b in banks {
            r.voices.push(b.meta.clone());
            r.banks.insert(b.meta.id.clone(), Some(Arc::new(b)));
        }
        r.voices.sort_by(|a, b| a.id.cmp(&b.id));
        r
    }

    /// (Re)read the voice list: `voices.json` if present, otherwise every `<id>.json` that has a `.bank`.
    pub fn scan(&mut self) {
        self.scan_age_s = 0.0;
        let Some(dir) = self.dir.clone().or_else(find_audio_dir) else { return };
        self.dir = Some(dir.clone());
        let mut found: Vec<VoiceMeta> = Vec::new();
        if let Ok(txt) = std::fs::read_to_string(dir.join("voices.json")) {
            if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&txt) {
                found.extend(a.iter().filter_map(VoiceMeta::from_json));
            }
        }
        if found.is_empty() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|x| x.to_str()) == Some("json") && p.file_stem().and_then(|x| x.to_str()) != Some("voices") {
                        if let Ok(txt) = std::fs::read_to_string(&p) {
                            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                if let Some(mut m) = VoiceMeta::from_json(&v) {
                                    if m.id.is_empty() {
                                        m.id = p.file_stem().and_then(|x| x.to_str()).unwrap_or("").to_string();
                                    }
                                    found.push(m);
                                }
                            }
                        }
                    }
                }
            }
        }
        found.retain(|m| dir.join(format!("{}.bank", m.id)).is_file() && dir.join(format!("{}.json", m.id)).is_file());
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found.dedup_by(|a, b| a.id == b.id);
        if found.len() != self.voices.len() || found.iter().zip(&self.voices).any(|(a, b)| a.id != b.id) {
            self.assigned.clear();
            // forget failed loads so that banks that appeared meanwhile are retried
            self.banks.retain(|_, v| v.is_some());
        }
        self.voices = found;
    }

    /// Rescan now and then while no voice is available yet (banks may still be generated).
    pub fn tick(&mut self, dt: f32) {
        self.scan_age_s += dt;
        if self.voices.is_empty() && self.scan_age_s > 15.0 {
            self.scan();
        }
    }

    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }

    pub fn voices(&self) -> &[VoiceMeta] {
        &self.voices
    }

    fn candidates(&self, kind: SpeakerKind, controller_voice: Option<&str>) -> Vec<&VoiceMeta> {
        let mut c: Vec<&VoiceMeta> = self.voices.iter().filter(|v| v.roles.iter().any(|r| role_matches(kind, r))).collect();
        if c.is_empty() {
            c = self.voices.iter().collect();
        }
        if kind != SpeakerKind::Controller {
            if let Some(cv) = controller_voice {
                if c.len() > 1 {
                    let filtered: Vec<&VoiceMeta> = c.iter().copied().filter(|v| v.id != cv).collect();
                    if !filtered.is_empty() {
                        c = filtered;
                    }
                }
            }
        }
        c
    }

    fn load_bank(&mut self, id: &str) -> Option<Arc<VoiceBank>> {
        if let Some(b) = self.banks.get(id) {
            return b.clone();
        }
        let dir = self.dir.clone()?;
        let b = match VoiceBank::load(&dir, id) {
            Ok(b) => Some(Arc::new(b)),
            Err(e) => {
                eprintln!("[audio] cannot load voice '{id}': {e}");
                None
            }
        };
        self.banks.insert(id.to_string(), b.clone());
        b
    }

    /// The id of the voice used for the player's controller calls.
    fn controller_voice_id(&self) -> Option<String> {
        if let Some(o) = &self.controller_override {
            if self.voices.iter().any(|v| &v.id == o) {
                return Some(o.clone());
            }
        }
        let cands = self.candidates(SpeakerKind::Controller, None);
        if cands.is_empty() {
            return None;
        }
        Some(cands[(fnv1a("controller") % cands.len() as u64) as usize].id.clone())
    }

    /// Deterministic voice for a speaker: same key (callsign / airline flight / colleague name) -> same voice.
    pub fn voice_for(&mut self, key: &str, kind: SpeakerKind) -> Option<Arc<VoiceBank>> {
        if self.voices.is_empty() {
            return None;
        }
        let cache_key = format!("{:?}|{key}", kind);
        if let Some(id) = self.assigned.get(&cache_key).cloned() {
            if let Some(b) = self.load_bank(&id) {
                return Some(b);
            }
        }
        let cv = self.controller_voice_id();
        let id_list: Vec<String> = if kind == SpeakerKind::Controller {
            let mut l = vec![cv.clone().unwrap_or_default()];
            l.extend(self.candidates(kind, None).iter().map(|v| v.id.clone()));
            l.retain(|s| !s.is_empty());
            l
        } else {
            let cands: Vec<String> = self.candidates(kind, cv.as_deref()).iter().map(|v| v.id.clone()).collect();
            if cands.is_empty() {
                return None;
            }
            let start = (fnv1a(key) % cands.len() as u64) as usize;
            (0..cands.len()).map(|i| cands[(start + i) % cands.len()].clone()).collect()
        };
        for id in id_list {
            if let Some(b) = self.load_bank(&id) {
                self.assigned.insert(cache_key, id);
                return Some(b);
            }
        }
        None
    }
}

#[cfg(test)]
pub fn test_bank(id: &str, roles: &[&str], vocab: &[&str], base_hz: f32) -> VoiceBank {
    // every word is a sine of ~110 ms (+8 ms per character) with a slow vibrato, pitch derived from the word hash
    let mut pcm: Vec<i16> = Vec::new();
    let mut words = HashMap::new();
    for w in vocab {
        let len = (0.11 + 0.008 * w.len() as f32) * BANK_RATE as f32;
        let f = base_hz + (fnv1a(w) % 200) as f32;
        let start = pcm.len();
        for i in 0..len as usize {
            let t = i as f32 / BANK_RATE as f32;
            let env = ((i as f32 / len) * std::f32::consts::PI).sin().powf(0.5);
            let s = (2.0 * std::f32::consts::PI * f * t).sin() * 0.5 + (2.0 * std::f32::consts::PI * f * 2.0 * t).sin() * 0.2;
            pcm.push((s * env * 12000.0) as i16);
        }
        words.insert(w.to_string(), (start, pcm.len() - start));
    }
    let meta = VoiceMeta { id: id.to_string(), gender: "m".into(), accent: "us".into(), roles: roles.iter().map(|s| s.to_string()).collect(), description: String::new() };
    VoiceBank::from_parts(meta, BANK_RATE, pcm, words, HashMap::new())
}
