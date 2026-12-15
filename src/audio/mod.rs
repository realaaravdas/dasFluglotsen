//! Voice engine: turns caption transmissions into speech.
//!
//! * [`bank`]      voice banks (`assets/audio/<voice>.bank` + `.json`) and the deterministic voice registry
//! * [`normalise`] caption text -> aviation spoken token sequence
//! * [`synth`]     greedy phrase/word stitching with gaps, jitter and crossfades
//! * [`fx`]        VHF radio / cab effect chains
//! * [`AudioEngine`] playback (rodio), mute/volume, WAV debug capture and the per-frame [`AudioEngine::pump`]
//!
//! Everything is non-fatal: no banks => silent (captions only); no sound card => silent.

pub mod ambience;
pub mod bank;
pub mod foley;
pub mod fx;
pub mod normalise;
pub mod spatial;
pub mod synth;

use crate::state::captions::{CaptionCategory, SpeakerKind, StartedTx};
use bank::{fnv1a, VoiceRegistry};
use fx::{FxKind, FxParams};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::path::PathBuf;

/// A finished, effect-processed transmission.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub voice: String,
    pub duration_s: f32,
    pub missing: Vec<String>,
    pub local: bool,
}

fn fx_kind_for(tx: &StartedTx) -> FxKind {
    let radio = tx.channel == "RADIO";
    match tx.speaker_kind {
        SpeakerKind::Controller => FxKind::RadioController,
        SpeakerKind::Pilot => {
            if radio {
                FxKind::RadioPilot
            } else {
                FxKind::Cab
            }
        }
        SpeakerKind::Ground => {
            if radio {
                FxKind::RadioGround
            } else {
                FxKind::Cab
            }
        }
        SpeakerKind::Colleague => FxKind::Cab,
        SpeakerKind::Other => {
            if radio {
                FxKind::RadioPilot
            } else {
                FxKind::Pa
            }
        }
    }
}

/// Deterministic link quality for a speaker: most aircraft are strong, some are far / weak.
fn derive_quality(tx: &StartedTx, rng: &mut StdRng) -> f32 {
    if let Some(s) = tx.signal {
        return s.clamp(0.0, 1.0);
    }
    if tx.speaker_kind == SpeakerKind::Controller {
        return 0.98;
    }
    let h = (fnv1a(&tx.voice_key) % 1000) as f32 / 1000.0;
    let base = if h < 0.72 {
        0.86 + 0.14 * (h / 0.72)
    } else if h < 0.92 {
        0.64 + 0.2 * ((h - 0.72) / 0.2)
    } else {
        0.42 + 0.2 * ((h - 0.92) / 0.08)
    };
    let q = base + rng.gen_range(-0.05..0.05);
    if tx.category == CaptionCategory::Emergency {
        q.max(0.8)
    } else {
        q.clamp(0.3, 1.0)
    }
}

/// Synthesise and process one transmission. `None` when no voice / nothing sayable.
/// `radio_distance_m`: real distance of the transmitting aircraft from the tower (weaker, thinner, more static
/// when far); radio is never distance-attenuated or panned.
pub fn render_tx(registry: &mut VoiceRegistry, tx: &StartedTx, radio_distance_m: Option<f32>) -> Option<Rendered> {
    let bank = registry.voice_for(&tx.voice_key, tx.speaker_kind)?;
    let seed = fnv1a(&tx.voice_key) ^ tx.id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rng = StdRng::seed_from_u64(seed);
    let items = normalise::normalise(&tx.text);
    let jitter = rng.gen_range(-0.03..0.03);
    let res = synth::synthesize(&bank, &items, &mut rng, jitter);
    if res.clips == 0 || res.samples.is_empty() {
        return None;
    }
    let mut quality = derive_quality(tx, &mut rng);
    let mut thin = 0.0;
    if let (Some(d), true) = (radio_distance_m, tx.channel == "RADIO" && tx.speaker_kind == SpeakerKind::Pilot) {
        quality = (quality * spatial::radio_distance_factor(d)).clamp(0.25, 1.0);
        thin = spatial::radio_thinness(d);
    }
    let kind = fx_kind_for(tx);
    let out = fx::process(&res.samples, FxParams { kind, quality, thin }, &mut rng);
    let duration_s = out.len() as f32 / synth::SR as f32;
    Some(Rendered {
        samples: out,
        sample_rate: synth::SR,
        voice: bank.meta.id.clone(),
        duration_s,
        missing: res.missing,
        local: tx.channel != "RADIO",
    })
}

/// Little-endian 16-bit mono WAV.
pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut v = Vec::with_capacity(44 + data_len);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in samples {
        v.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

struct WavCapture {
    path: PathBuf,
    remaining: usize,
    samples: Vec<f32>,
}

impl WavCapture {
    fn add(&mut self, r: &Rendered, label: &str) {
        if self.remaining == 0 {
            return;
        }
        self.remaining -= 1;
        self.samples.extend(std::iter::repeat(0.0).take((0.45 * r.sample_rate as f32) as usize));
        self.samples.extend_from_slice(&r.samples);
        eprintln!("[audio] wav <- {label} ({:.2}s, voice {})", r.duration_s, r.voice);
        let _ = std::fs::write(&self.path, wav_bytes(&self.samples, r.sample_rate));
        if self.remaining == 0 {
            eprintln!("[audio] wrote {}", self.path.display());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod output {
    use super::ambience::{AmbParams, AmbSynth, AMB_RATE};
    use rodio::buffer::SamplesBuffer;
    use rodio::{ChannelCount, OutputStream, OutputStreamBuilder, Sample, SampleRate, Sink, Source};
    use std::sync::{Arc, Mutex};

    /// Endless stereo source driven by the shared ambience parameters.
    struct AmbSource {
        synth: AmbSynth,
        shared: Arc<Mutex<AmbParams>>,
        buf: Vec<f32>,
        pos: usize,
    }

    impl Iterator for AmbSource {
        type Item = Sample;
        fn next(&mut self) -> Option<Sample> {
            if self.pos >= self.buf.len() {
                let p = self.shared.lock().map(|g| *g).unwrap_or_default();
                self.synth.render(&p, &mut self.buf);
                self.pos = 0;
            }
            let v = self.buf[self.pos];
            self.pos += 1;
            Some(v)
        }
    }

    impl Source for AmbSource {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            2
        }
        fn sample_rate(&self) -> SampleRate {
            AMB_RATE
        }
        fn total_duration(&self) -> Option<std::time::Duration> {
            None
        }
    }

    pub struct Output {
        _stream: OutputStream,
        radio: Sink,
        local: Sink,
        _amb: Sink,
        foley: Sink,
        /// Longer world one-shots (the espresso machine) so they do not hold up the footstep queue.
        fx: Sink,
        pub amb_params: Arc<Mutex<AmbParams>>,
    }

    impl Output {
        pub fn open() -> Option<Self> {
            let mut stream = OutputStreamBuilder::open_default_stream().ok()?;
            stream.log_on_drop(false);
            let radio = Sink::connect_new(stream.mixer());
            let local = Sink::connect_new(stream.mixer());
            let amb = Sink::connect_new(stream.mixer());
            let foley = Sink::connect_new(stream.mixer());
            let fx = Sink::connect_new(stream.mixer());
            let amb_params = Arc::new(Mutex::new(AmbParams::default()));
            amb.append(AmbSource { synth: AmbSynth::new(AMB_RATE), shared: amb_params.clone(), buf: vec![0.0; 1024], pos: 1024 });
            Some(Self { _stream: stream, radio, local, _amb: amb, foley, fx, amb_params })
        }
        pub fn set_voice_volume(&self, v: f32) {
            self.radio.set_volume(v);
            self.local.set_volume(v);
        }
        pub fn play(&self, local: bool, channels: u16, samples: Vec<f32>, rate: u32) {
            let sink = if local { &self.local } else { &self.radio };
            // never build a backlog: drop what is still queued if we fall behind
            while sink.len() > 3 {
                sink.skip_one();
            }
            sink.append(SamplesBuffer::new(channels, rate, samples));
        }
        /// Player foley (footsteps, breath, UI clicks): mono one-shots on their own sink.
        pub fn play_foley(&self, samples: Vec<f32>, rate: u32, volume: f32) {
            while self.foley.len() > 6 {
                self.foley.skip_one();
            }
            self.foley.set_volume(volume);
            self.foley.append(SamplesBuffer::new(1, rate, samples));
        }
        /// A longer mono one-shot on its own sink; a new one replaces whatever is still playing.
        pub fn play_fx(&self, samples: Vec<f32>, rate: u32, volume: f32) {
            while self.fx.len() > 0 {
                self.fx.skip_one();
            }
            self.fx.set_volume(volume);
            self.fx.append(SamplesBuffer::new(1, rate, samples));
        }
        pub fn stop_voices(&self) {
            while self.radio.len() > 0 {
                self.radio.skip_one();
            }
            while self.local.len() > 0 {
                self.local.skip_one();
            }
        }
    }
}

/// Listener (player camera) from the sim: tower eye, or the drone camera while it is flying.
pub fn listener_from_sim(sim: &crate::sim::Simulation) -> spatial::Listener {
    let ap = sim.current_airport();
    let idx = sim.state.current_tower_idx;
    let (pos, look, _, _) = sim.tower.camera_world_pose(ap, idx);
    let yaw = (look[0] - pos[0]).atan2(-(look[2] - pos[2])).to_degrees();
    let t = &ap.towers[idx % ap.towers.len()];
    let lp = sim.tower.player_local_pos;
    let inside = (lp[0] * lp[0] + lp[2] * lp[2]).sqrt() < t.cab_radius_m * 0.84;
    let outdoors = if sim.player.is_away() { !sim.player.indoors } else { sim.tower.drone.active || !inside };
    spatial::Listener { pos, yaw_deg: yaw, outdoors }
}

/// Jet thrust 0..1 for a flight phase (idle at the gate / taxi, reverse thrust on rollout, full power on takeoff).
pub fn engine_thrust(phase: crate::sim::aircraft::FlightPhase, speed_kts: f32) -> f32 {
    use crate::sim::aircraft::FlightPhase::*;
    match phase {
        InboundApproach | FinalApproach => 0.42,
        GoAround => 0.95,
        LandingRollout => {
            if speed_kts > 60.0 {
                0.85 // reverse thrust
            } else {
                0.25
            }
        }
        TaxiToGate | TaxiToDeIce | TaxiToRunway | Pushback => {
            if speed_kts > 1.0 {
                0.16
            } else {
                0.1
            }
        }
        AtGateTurnaround | DeIcing => 0.05,
        HoldShort | LineUpAndWait => 0.12,
        TakeoffRoll => 1.0,
        Climbout => 0.85,
        Departed => 0.0,
    }
}

/// Build the ambience parameters: nearest <= 8 engines (aircraft + ground vehicles) with distance gain, pan, low-pass
/// and Doppler, plus wind / rain by weather and the cab muffle. `slots` keeps emitters on stable synth slots.
pub fn build_ambience(sim: &crate::sim::Simulation, l: &spatial::Listener, slots: &mut [Option<u32>; ambience::MAX_EMITTERS], settings: &spatial::AudioSettings) -> ambience::AmbParams {
    use ambience::{AmbParams, EmKind, Emitter, MAX_EMITTERS};
    use crate::state::story::WeatherType;
    let mut p = AmbParams::default();
    if sim.state.mode == crate::state::GameMode::Landing {
        p.gain = 0.0;
        return p;
    }
    let mut cands: Vec<(f32, u32, Emitter)> = Vec::new();
    for ac in &sim.aircraft {
        let thrust = engine_thrust(ac.phase, ac.speed_kts);
        if thrust <= 0.0 {
            continue;
        }
        let d = spatial::dist3(l.pos, ac.pos).max(1.0);
        if d > 4000.0 {
            continue;
        }
        let g = (90.0 / d.max(90.0)) * 0.9;
        if g < 0.004 {
            continue;
        }
        let (pl, pr) = spatial::pan_gains(l, ac.pos);
        let v = ac.speed_kts * 0.5144;
        let h = ac.heading_deg.to_radians();
        let vel = [h.sin() * v, 0.0, -h.cos() * v];
        cands.push((
            d,
            ac.id,
            Emitter {
                active: true,
                kind: EmKind::Jet,
                level: thrust,
                gain_l: g * pl * 1.2,
                gain_r: g * pr * 1.2,
                cutoff_hz: (9000.0 / (1.0 + d / 300.0)).clamp(500.0, 9000.0),
                pitch: spatial::doppler_factor(ac.pos, vel, l.pos),
            },
        ));
    }
    for v in &sim.ground.vehicles {
        let d = spatial::dist3(l.pos, v.pos).max(1.0);
        if d > 140.0 {
            continue;
        }
        let g = (6.0 / d.max(6.0)) * 0.8;
        if g < 0.01 {
            continue;
        }
        let (pl, pr) = spatial::pan_gains(l, v.pos);
        cands.push((
            d,
            1_000_000 + v.id,
            Emitter {
                active: true,
                kind: EmKind::Vehicle,
                level: if v.speed_mps > 0.3 { 0.7 } else { 0.1 },
                gain_l: g * pl * 1.2,
                gain_r: g * pr * 1.2,
                cutoff_hz: (6000.0 / (1.0 + d / 25.0)).clamp(400.0, 6000.0),
                pitch: 1.0,
            },
        ));
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    cands.truncate(MAX_EMITTERS);
    // stable slot assignment
    let mut placed = [false; MAX_EMITTERS];
    let mut todo: Vec<usize> = Vec::new();
    for (ci, c) in cands.iter().enumerate() {
        if let Some(j) = slots.iter().position(|s| *s == Some(c.1)) {
            p.emitters[j] = c.2;
            placed[j] = true;
        } else {
            todo.push(ci);
        }
    }
    for ci in todo {
        if let Some(j) = (0..MAX_EMITTERS).find(|j| !placed[*j] && (slots[*j].is_none() || !cands.iter().any(|c| Some(c.1) == slots[*j]))) {
            slots[j] = Some(cands[ci].1);
            p.emitters[j] = cands[ci].2;
            placed[j] = true;
        }
    }
    for j in 0..MAX_EMITTERS {
        if !placed[j] {
            slots[j] = None;
        }
    }
    let wind_kts = sim.state.wind_speed_kts;
    p.wind = (wind_kts / 30.0).clamp(0.0, 1.0);
    p.rain = 0.0;
    match sim.state.weather {
        WeatherType::Rain => p.rain = 0.6,
        WeatherType::Thunderstorm => {
            p.rain = 1.0;
            p.wind = (p.wind + 0.3).min(1.0);
        }
        WeatherType::Snow => p.rain = 0.12,
        WeatherType::WindShear => p.wind = (p.wind + 0.25).min(1.0),
        _ => {}
    }
    // out on the tower balcony (~65 m up, no shelter) the wind roars harder than at ground level
    if l.outdoors && !sim.player.is_away() && !sim.tower.drone.active {
        p.wind = (p.wind * 1.35 + 0.22).min(1.0);
    }
    p.muffle = if l.outdoors { 0.0 } else { 1.0 };
    p.gain = settings.ambience_gain();
    p
}

pub struct AudioEngine {
    pub registry: VoiceRegistry,
    pub enabled: bool,
    /// Volume settings (master / music / voice / ambience / mute). Edit directly; applied every frame.
    pub settings: spatial::AudioSettings,
    wav: Option<WavCapture>,
    #[cfg(not(target_arch = "wasm32"))]
    out: Option<output::Output>,
    amb_slots: [Option<u32>; ambience::MAX_EMITTERS],
    amb_timer: f32,
    foley_seed: u32,
    pub verbose: bool,
}

impl AudioEngine {
    /// An engine that does nothing (captions only).
    pub fn disabled() -> Self {
        Self {
            registry: VoiceRegistry::default(),
            enabled: false,
            settings: spatial::AudioSettings::default(),
            wav: None,
            #[cfg(not(target_arch = "wasm32"))]
            out: None,
            amb_slots: [None; ambience::MAX_EMITTERS],
            amb_timer: 0.0,
            foley_seed: 1,
            verbose: false,
        }
    }

    /// Build from the environment:
    /// `DFL_AUDIO_DIR` bank directory, `DFL_VOLUME` master 0..1, `DFL_AUDIO_WAV=<file>` render voices to a WAV file
    /// instead of the sound card (`DFL_AUDIO_WAV_N` = number of transmissions, default 8), `DFL_AUDIO_LOG=1` log every line.
    /// Never fails: without a sound card or banks it is silent.
    pub fn new() -> Self {
        let mut e = Self::disabled();
        e.enabled = true;
        e.registry = VoiceRegistry::new();
        e.verbose = std::env::var("DFL_AUDIO_LOG").is_ok();
        if let Some(v) = std::env::var("DFL_VOLUME").ok().and_then(|v| v.parse::<f32>().ok()) {
            e.settings.master = v.clamp(0.0, 1.0);
        }
        if let Ok(p) = std::env::var("DFL_AUDIO_WAV") {
            let n = std::env::var("DFL_AUDIO_WAV_N").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
            e.wav = Some(WavCapture { path: PathBuf::from(p), remaining: n, samples: Vec::new() });
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                e.out = output::Output::open();
                if e.out.is_none() && e.verbose {
                    eprintln!("[audio] no output device, running silent");
                }
            }
        }
        if e.verbose {
            eprintln!("[audio] {} voices found in {:?}", e.registry.voice_count(), e.registry.dir);
        }
        e
    }

    pub fn has_voices(&self) -> bool {
        self.registry.voice_count() > 0
    }

    pub fn has_output(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.out.is_some() || self.wav.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.wav.is_some()
        }
    }

    pub fn is_muted(&self) -> bool {
        self.settings.muted
    }

    pub fn set_volume(&mut self, master: f32) {
        self.settings.master = master.clamp(0.0, 1.0);
    }

    pub fn set_muted(&mut self, m: bool) {
        self.settings.muted = m;
        #[cfg(not(target_arch = "wasm32"))]
        if m {
            if let Some(o) = &self.out {
                o.stop_voices();
            }
        }
    }

    pub fn toggle_mute(&mut self) -> bool {
        let m = !self.settings.muted;
        self.set_muted(m);
        m
    }

    fn play(&mut self, r: Rendered, label: &str, stereo: Option<Vec<f32>>) {
        if let Some(w) = &mut self.wav {
            w.add(&r, label);
            return;
        }
        if self.settings.muted {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(o) = &self.out {
            match stereo {
                Some(st) => o.play(r.local, 2, st, r.sample_rate),
                None => o.play(r.local, 1, r.samples, r.sample_rate),
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = stereo;
    }

    /// Footsteps, breathing and other world-player sounds queued by `sim::player` since the last frame.
    fn play_foley_events(&mut self, sim: &mut crate::sim::Simulation) {
        let events = std::mem::take(&mut sim.player.audio_events);
        if events.is_empty() || self.wav.is_some() || self.settings.muted {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(o) = &self.out {
            let vol = self.settings.ambience_gain().max(self.settings.voice_gain() * 0.6);
            for e in &events {
                self.foley_seed = self.foley_seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let buf = foley::render(e, self.foley_seed);
                if matches!(e, crate::sim::player::AudioEvent::Espresso) {
                    o.play_fx(buf, foley::RATE, vol);
                } else {
                    o.play_foley(buf, foley::RATE, vol);
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = events;
    }

    /// Where a local (cab) voice comes from, in world coordinates.
    fn local_source(sim: &crate::sim::Simulation, tx: &StartedTx) -> ([f32; 3], bool) {
        let ap = sim.current_airport();
        let t = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
        if let Some(c) = sim.tower.colleagues.iter().find(|c| c.name == tx.speaker) {
            return ([t.pos[0] + c.local_pos[0], t.cab_height_m + c.local_pos[1] + 1.5, t.pos[2] + c.local_pos[2]], true);
        }
        ([t.pos[0], t.cab_height_m + 1.5, t.pos[2] - 2.0], true)
    }

    fn radio_distance(sim: &crate::sim::Simulation, tx: &StartedTx) -> Option<f32> {
        if tx.channel != "RADIO" || tx.speaker_kind != SpeakerKind::Pilot {
            return None;
        }
        let want = tx.speaker.trim().to_lowercase();
        let ac = sim.aircraft.iter().find(|a| a.radio_callsign.to_lowercase() == want)?;
        let ap = sim.current_airport();
        let t = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
        Some(spatial::dist3([t.pos[0], t.cab_height_m, t.pos[2]], ac.pos))
    }

    /// Per-frame driver: synthesise + play everything that went on the air since the last frame (local voices
    /// positioned relative to the listener, radio constant in the headset), tell the caption queue how long each
    /// transmission really lasts (the radio channel stays busy exactly that long) and update the ambience beds.
    pub fn pump(&mut self, sim: &mut crate::sim::Simulation, dt: f32) {
        let started = sim.state.captions.take_started();
        if !self.enabled {
            return;
        }
        self.registry.tick(dt);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(o) = &self.out {
            o.set_voice_volume(self.settings.voice_gain());
        }
        let listener = listener_from_sim(sim);
        self.play_foley_events(sim);
        for tx in started {
            let dist = Self::radio_distance(sim, &tx);
            match render_tx(&mut self.registry, &tx, dist) {
                Some(r) => {
                    if self.verbose {
                        eprintln!("[audio] #{} {} [{}] {:.2}s dist={:?} missing={:?}: {}", tx.id, tx.speaker, r.voice, r.duration_s, dist, r.missing, tx.text);
                    }
                    sim.state.captions.set_spoken_duration(tx.id, r.duration_s);
                    let label = format!("#{} {}: {}", tx.id, tx.speaker, tx.text);
                    let mut stereo = None;
                    if r.local {
                        let (src, in_cab) = Self::local_source(sim, &tx);
                        let d = spatial::dist3(listener.pos, src);
                        let mut g = spatial::distance_gain(d, spatial::LOCAL_REF_DIST, spatial::LOCAL_CUTOFF_DIST);
                        let mut cutoff = spatial::voice_cutoff_hz(d);
                        if listener.outdoors && in_cab {
                            g *= 0.5;
                            cutoff = cutoff.min(1800.0);
                        }
                        if g < 0.003 {
                            // out of earshot: caption only
                            continue;
                        }
                        stereo = Some(spatial::spatialise_mono(&r.samples, r.sample_rate, g, spatial::pan_gains(&listener, src), cutoff));
                    }
                    self.play(r, &label, stereo);
                }
                None => {
                    if self.verbose {
                        eprintln!("[audio] #{} {} silent (no voice / nothing sayable): {}", tx.id, tx.speaker, tx.text);
                    }
                }
            }
        }
        // ambience beds (~12 Hz is plenty; the synth smooths parameter changes)
        self.amb_timer += dt;
        if self.amb_timer >= 0.08 {
            self.amb_timer = 0.0;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(o) = &self.out {
                let p = build_ambience(sim, &listener, &mut self.amb_slots, &self.settings);
                if let Ok(mut g) = o.amb_params.lock() {
                    *g = p;
                }
            }
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::disabled()
    }
}

/// Convenience free function: `audio::pump(&mut engine, &mut sim, dt)`.
pub fn pump(engine: &mut AudioEngine, sim: &mut crate::sim::Simulation, dt: f32) {
    engine.pump(sim, dt);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::captions::CaptionQueue;

    const VOCAB: &[&str] = &[
        "united", "delta", "fower", "fife", "six", "runway", "two", "eight", "left", "cleared", "to", "land", "wind", "calm", "tree", "one", "zero",
        "seven", "niner", "tower", "ground", "taxi", "via", "alpha", "bravo", "hold", "short", "heavy", "wilco", "roger", "point", "contact",
    ];

    fn registry() -> VoiceRegistry {
        VoiceRegistry::from_banks(vec![
            bank::test_bank("ctl_a", &["controller"], VOCAB, 150.0),
            bank::test_bank("pil_a", &["pilot"], VOCAB, 190.0),
            bank::test_bank("pil_b", &["pilot", "colleague"], VOCAB, 230.0),
            bank::test_bank("gnd_a", &["ground", "colleague"], VOCAB, 260.0),
        ])
    }

    #[test]
    fn voice_assignment_is_stable_and_role_aware() {
        let mut r = registry();
        let c1 = r.voice_for("controller", SpeakerKind::Controller).unwrap().meta.id.clone();
        assert_eq!(c1, "ctl_a");
        let p1 = r.voice_for("pilot:united 456", SpeakerKind::Pilot).unwrap().meta.id.clone();
        let p2 = r.voice_for("pilot:united 456", SpeakerKind::Pilot).unwrap().meta.id.clone();
        assert_eq!(p1, p2);
        assert!(p1.starts_with("pil_"));
        let mut seen = std::collections::HashSet::new();
        for i in 0..40 {
            seen.insert(r.voice_for(&format!("pilot:delta {i}"), SpeakerKind::Pilot).unwrap().meta.id.clone());
        }
        assert_eq!(seen.len(), 2, "pilots spread over both pilot voices: {seen:?}");
        let col = r.voice_for("colleague:anna", SpeakerKind::Colleague).unwrap().meta.id.clone();
        assert_ne!(col, "ctl_a", "colleagues do not share the player's voice when others exist");
    }

    #[test]
    fn missing_voices_are_silent_not_fatal() {
        let mut r = VoiceRegistry::default();
        let mut q = CaptionQueue::default();
        q.push("UNITED 456", "X", CaptionCategory::Radio, "Tower, United 456 ready", 2.0, 0.0);
        q.tick(0.05);
        let tx = q.take_started().pop().unwrap();
        assert!(render_tx(&mut r, &tx, None).is_none());
    }

    #[test]
    fn end_to_end_exchange_renders_and_sets_duration() {
        let mut r = registry();
        let mut q = CaptionQueue::default();
        q.push_exchange(
            "Tower",
            "TWR",
            "UNITED 456 Heavy, runway 28L, cleared to land, wind 270 at 11",
            "UNITED 456 Heavy",
            "RB",
            "Runway 28L, cleared to land, United 456 Heavy",
            600.0,
        );
        let mut rendered = vec![];
        for _ in 0..800 {
            q.tick(0.05);
            for tx in q.take_started() {
                let rd = render_tx(&mut r, &tx, None).expect("renderable");
                assert!(rd.duration_s > 1.0, "duration {}", rd.duration_s);
                assert!(rd.samples.iter().all(|s| s.is_finite()));
                q.set_spoken_duration(tx.id, rd.duration_s);
                rendered.push((tx.speaker.clone(), rd.voice.clone(), rd.duration_s));
            }
            if rendered.len() == 2 && !q.radio_busy() {
                break;
            }
        }
        assert_eq!(rendered.len(), 2);
        assert_eq!(rendered[0].0, "Tower");
        assert_eq!(rendered[0].1, "ctl_a");
        assert!(rendered[1].1.starts_with("pil_"));
    }

    #[test]
    fn ambience_picks_nearest_emitters_and_thrust_follows_phase() {
        use crate::sim::aircraft::FlightPhase::*;
        assert!(engine_thrust(TakeoffRoll, 100.0) > engine_thrust(TaxiToGate, 10.0) * 4.0);
        assert!(engine_thrust(LandingRollout, 120.0) > engine_thrust(LandingRollout, 20.0), "reverse thrust early in the rollout");
        let mut sim = crate::sim::Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), None);
        for _ in 0..1500 {
            sim.tick(0.1);
        }
        let l = listener_from_sim(&sim);
        let mut slots = [None; ambience::MAX_EMITTERS];
        let p = build_ambience(&sim, &l, &mut slots, &spatial::AudioSettings::default());
        let n = p.emitters.iter().filter(|e| e.active).count();
        assert!(n <= ambience::MAX_EMITTERS);
        assert!(p.gain > 0.0 && p.wind >= 0.0);
        for e in p.emitters.iter().filter(|e| e.active) {
            assert!(e.gain_l.is_finite() && e.gain_r.is_finite() && e.pitch > 0.7 && e.pitch < 1.3);
        }
        // slots are stable across consecutive builds
        let before = slots;
        let _ = build_ambience(&sim, &l, &mut slots, &spatial::AudioSettings::default());
        assert_eq!(before, slots);
    }

    /// Run with `cargo test --release --lib real_banks -- --ignored --nocapture` (set DFL_TEST_WAV=<dir> to keep the WAV).
    #[test]
    #[ignore]
    fn real_banks_smoke() {
        let mut r = VoiceRegistry::new();
        println!("voices: {:?}", r.voices().iter().map(|v| v.id.clone()).collect::<Vec<_>>());
        if r.voice_count() == 0 {
            return;
        }
        let mut q = CaptionQueue::default();
        q.push_exchange("Tower", "TWR", "UNITED 456 Heavy, runway 28L, cleared to land, wind 270 at 11", "UNITED 456 Heavy", "RB", "Runway 28L, cleared to land, United 456 Heavy", 0.0);
        q.push_exchange("Ground", "GND", "DELTA 789, runway 28R, taxi via A, B, hold short of runway 28L", "DELTA 789", "RB", "Runway 28R, taxi via A, B, hold short of runway 28L, Delta 789", 0.0);
        q.push("SPEEDBIRD 12", "REQ", CaptionCategory::Radio, "Tower, Speedbird 12, 7 miles out, runway 28L, information Charlie, altimeter 29.98", 3.0, 0.0);
        let mut all: Vec<f32> = vec![];
        for _ in 0..2400 {
            q.tick(0.05);
            for tx in q.take_started() {
                let dist = if tx.speaker.starts_with("SPEED") { Some(7000.0) } else { None };
                let rd = render_tx(&mut r, &tx, dist).expect("rendered");
                println!("{} [{}] {:.2}s missing={:?} :: {}", tx.speaker, rd.voice, rd.duration_s, rd.missing, tx.text);
                q.set_spoken_duration(tx.id, rd.duration_s);
                all.extend(std::iter::repeat(0.0).take(8000));
                all.extend(rd.samples);
            }
        }
        if let Ok(dir) = std::env::var("DFL_TEST_WAV") {
            let _ = std::fs::write(std::path::Path::new(&dir).join("real.wav"), wav_bytes(&all, synth::SR));
        }
    }

    #[test]
    fn headless_pump_over_a_running_sim_is_safe_and_half_duplex() {
        let mut sim = crate::sim::Simulation::new();
        sim.start_freeform("KSFO", Some(12.0), None);
        let mut eng = AudioEngine::disabled();
        eng.enabled = true;
        eng.registry = registry();
        let mut max_radio = 0;
        let mut spoken = 0;
        for i in 0..3000 {
            sim.tick(0.1);
            if i % 200 == 100 {
                if let Some(a) = sim.aircraft.first() {
                    let id = a.id;
                    let _ = sim.issue_command(crate::sim::AtcCommand::HoldShort { aircraft_id: id });
                }
            }
            eng.pump(&mut sim, 0.1);
            max_radio = max_radio.max(sim.state.captions.active.iter().filter(|c| c.channel == "RADIO").count());
            spoken += sim.state.captions.active.iter().filter(|c| c.spoken).count().min(1);
        }
        assert!(max_radio <= 1);
        assert!(spoken > 0, "traffic should have produced speech");
    }

    #[test]
    fn renders_a_wav_for_inspection() {
        // set DFL_TEST_WAV=/some/dir to keep the output for listening / spectrogram checks
        let mut r = registry();
        let mut q = CaptionQueue::default();
        q.push_exchange("Tower", "TWR", "DELTA 789, taxi via A, B, hold short runway 28L", "DELTA 789", "RB", "Taxi via A, B, hold short runway 28L, Delta 789", 0.0);
        let mut all: Vec<f32> = vec![];
        for _ in 0..600 {
            q.tick(0.05);
            for tx in q.take_started() {
                let rd = render_tx(&mut r, &tx, None).unwrap();
                q.set_spoken_duration(tx.id, rd.duration_s);
                all.extend(std::iter::repeat(0.0).take(8000));
                all.extend(rd.samples);
            }
        }
        let bytes = wav_bytes(&all, synth::SR);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(bytes.len(), 44 + all.len() * 2);
        if let Ok(dir) = std::env::var("DFL_TEST_WAV") {
            let _ = std::fs::write(std::path::Path::new(&dir).join("exchange.wav"), bytes);
        }
    }
}
