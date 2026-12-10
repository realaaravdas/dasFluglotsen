//! Procedural environmental beds (no assets): jet / vehicle engines per emitter, wind, rain, and a muffling
//! low-pass for the closed cab. [`AmbSynth`] is plain DSP (testable); the rodio glue lives in `mod.rs`.

use std::f32::consts::PI;

pub const MAX_EMITTERS: usize = 8;
pub const AMB_RATE: u32 = 22_050;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmKind {
    #[default]
    Jet,
    Vehicle,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Emitter {
    pub active: bool,
    pub kind: EmKind,
    /// Jet: thrust 0..1 (idle ~0.1, takeoff 1.0). Vehicle: load 0..1.
    pub level: f32,
    pub gain_l: f32,
    pub gain_r: f32,
    /// Distance low-pass cutoff in Hz.
    pub cutoff_hz: f32,
    /// Doppler pitch factor (1 = none).
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct AmbParams {
    pub emitters: [Emitter; MAX_EMITTERS],
    /// 0..1
    pub wind: f32,
    pub rain: f32,
    /// Overall ambience gain (master * ambience * mute).
    pub gain: f32,
    /// 0 = outdoors / open balcony, 1 = closed cab (glass).
    pub muffle: f32,
}

impl Default for AmbParams {
    fn default() -> Self {
        Self { emitters: [Emitter::default(); MAX_EMITTERS], wind: 0.0, rain: 0.0, gain: 0.0, muffle: 1.0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    ph1: f32,
    ph2: f32,
    hiss: f32,
    rumble: f32,
    dist_l: f32,
    dist_l2: f32,
    level: f32,
    gl: f32,
    gr: f32,
    pitch: f32,
    cutoff: f32,
}

pub struct AmbSynth {
    rate: f32,
    rng: u32,
    slots: [Slot; MAX_EMITTERS],
    wind_a: f32,
    wind_b: f32,
    gust: f32,
    rain_lp: f32,
    out_l: f32,
    out_r: f32,
    wind_s: f32,
    rain_s: f32,
    gain_s: f32,
    muffle_s: f32,
}

fn coef(fc: f32, rate: f32) -> f32 {
    1.0 - (-2.0 * PI * fc.clamp(10.0, rate * 0.45) / rate).exp()
}

impl AmbSynth {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: rate as f32,
            rng: 0x1234_5678,
            slots: [Slot::default(); MAX_EMITTERS],
            wind_a: 0.0,
            wind_b: 0.0,
            gust: 0.0,
            rain_lp: 0.0,
            out_l: 0.0,
            out_r: 0.0,
            wind_s: 0.0,
            rain_s: 0.0,
            gain_s: 0.0,
            muffle_s: 1.0,
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Render interleaved stereo frames into `out` (len = 2 * frames).
    pub fn render(&mut self, p: &AmbParams, out: &mut [f32]) {
        let sm = 0.0008; // parameter smoothing per sample (~50 ms)
        let rumble_c = coef(110.0, self.rate);
        let mut active: [bool; MAX_EMITTERS] = [false; MAX_EMITTERS];
        for (i, e) in p.emitters.iter().enumerate() {
            active[i] = e.active;
        }
        for frame in out.chunks_exact_mut(2) {
            self.wind_s += (p.wind - self.wind_s) * sm;
            self.rain_s += (p.rain - self.rain_s) * sm;
            self.gain_s += (p.gain - self.gain_s) * sm;
            self.muffle_s += (p.muffle - self.muffle_s) * 0.0004;
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let n1 = self.noise();
            let n2 = self.noise();
            for i in 0..MAX_EMITTERS {
                let e = &p.emitters[i];
                let tgt_l = if active[i] { e.gain_l } else { 0.0 };
                let tgt_r = if active[i] { e.gain_r } else { 0.0 };
                let s = &mut self.slots[i];
                s.gl += (tgt_l - s.gl) * sm;
                s.gr += (tgt_r - s.gr) * sm;
                if s.gl < 1e-5 && s.gr < 1e-5 && !active[i] {
                    continue;
                }
                s.level += (e.level - s.level) * 0.0004;
                s.pitch += (e.pitch.max(0.5) - s.pitch) * 0.0015;
                s.cutoff += (e.cutoff_hz.max(200.0) - s.cutoff) * 0.002;
                let lv = s.level.clamp(0.0, 1.0);
                let m = match e.kind {
                    EmKind::Jet => {
                        let hc = coef((450.0 + 2600.0 * lv) * s.pitch, self.rate);
                        s.hiss += hc * (n1 - s.hiss);
                        s.rumble += rumble_c * (n2 - s.rumble);
                        let f0 = (170.0 + 520.0 * lv) * s.pitch;
                        s.ph1 = (s.ph1 + f0 / self.rate).fract();
                        s.ph2 = (s.ph2 + f0 * 2.013 / self.rate).fract();
                        let whine = (2.0 * PI * s.ph1).sin() * 0.5 + (2.0 * PI * s.ph2).sin() * 0.25;
                        let amp = 0.04 + 0.55 * lv.powf(1.3);
                        (s.hiss * (0.5 + 0.9 * lv) * 2.4 + s.rumble * 3.0 + whine * 0.25 * lv * lv) * amp
                    }
                    EmKind::Vehicle => {
                        let f0 = (38.0 + 34.0 * lv) * s.pitch;
                        s.ph1 = (s.ph1 + f0 / self.rate).fract();
                        let saw = s.ph1 * 2.0 - 1.0;
                        s.hiss += coef(380.0, self.rate) * (saw - s.hiss);
                        s.rumble += coef(160.0, self.rate) * (n2 - s.rumble);
                        (s.hiss * 0.9 + s.rumble * 1.2) * (0.14 + 0.18 * lv)
                    }
                };
                // distance low-pass (two poles)
                let dc = coef(s.cutoff, self.rate);
                s.dist_l += dc * (m - s.dist_l);
                s.dist_l2 += dc * (s.dist_l - s.dist_l2);
                l += s.dist_l2 * s.gl;
                r += s.dist_l2 * s.gr;
            }
            // wind: low-passed noise with slow gusts
            self.gust = (self.gust + 0.00006 * (1.0 + 2.0 * self.wind_s)).fract();
            let gm = 1.0 + 0.4 * (2.0 * PI * self.gust).sin() * (0.5 + 0.5 * (2.0 * PI * self.gust * 0.37).sin());
            self.wind_a += coef(260.0 + 700.0 * self.wind_s, self.rate) * (n1 - self.wind_a);
            self.wind_b += coef(160.0 + 300.0 * self.wind_s, self.rate) * (self.wind_a - self.wind_b);
            let in_cab = self.muffle_s;
            let wind = self.wind_b * 3.0 * self.wind_s * (0.1 + 0.9 * self.wind_s) * gm * (1.0 - 0.6 * in_cab);
            // rain: bright hiss with drops
            self.rain_lp += coef(2200.0, self.rate) * (n2 - self.rain_lp);
            let rain = (n2 - self.rain_lp) * 0.22 * self.rain_s * (1.0 - 0.45 * in_cab);
            l += wind + rain;
            r += wind + rain;
            // closed cab: glass muffles everything outside
            let fc = 11000.0 - 10300.0 * self.muffle_s;
            let oc = coef(fc, self.rate);
            self.out_l += oc * (l - self.out_l);
            self.out_r += oc * (r - self.out_r);
            let g = self.gain_s * (1.0 - 0.3 * self.muffle_s);
            frame[0] = (self.out_l * g).tanh();
            frame[1] = (self.out_r * g).tanh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    fn run(p: &AmbParams, secs: f32) -> Vec<f32> {
        let mut s = AmbSynth::new(AMB_RATE);
        let mut out = vec![0.0; (AMB_RATE as f32 * secs) as usize * 2];
        s.render(p, &mut out);
        out[out.len() / 2..].to_vec() // skip the smoothing ramp
    }

    fn jet(level: f32, gain: f32) -> AmbParams {
        let mut p = AmbParams { gain: 1.0, muffle: 0.0, ..Default::default() };
        p.emitters[0] = Emitter { active: true, kind: EmKind::Jet, level, gain_l: gain, gain_r: gain, cutoff_hz: 6000.0, pitch: 1.0 };
        p
    }

    #[test]
    fn silent_without_sources_and_bounded() {
        let out = run(&AmbParams::default(), 0.5);
        assert!(rms(&out) < 1e-4);
        let out = run(&jet(1.0, 1.0), 1.0);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        assert!(rms(&out) > 0.01);
    }

    #[test]
    fn thrust_and_distance_change_loudness() {
        let idle = rms(&run(&jet(0.1, 0.5), 1.5));
        let full = rms(&run(&jet(1.0, 0.5), 1.5));
        let far = rms(&run(&jet(1.0, 0.05), 1.5));
        assert!(full > idle * 2.0, "idle {idle} full {full}");
        assert!(far < full * 0.3, "far {far} full {full}");
    }

    #[test]
    fn closed_cab_muffles_highs() {
        let hf = |p: &AmbParams| {
            let o = run(p, 1.5);
            // crude high-frequency energy: first difference
            let d: Vec<f32> = o.windows(2).map(|w| w[1] - w[0]).collect();
            rms(&d) / rms(&o).max(1e-6)
        };
        let open = jet(1.0, 0.5);
        let mut closed = open;
        closed.muffle = 1.0;
        assert!(hf(&closed) < hf(&open) * 0.6, "closed {} open {}", hf(&closed), hf(&open));
    }

    #[test]
    fn wind_and_rain_levels() {
        let mut p = AmbParams { gain: 1.0, muffle: 0.0, ..Default::default() };
        let calm = rms(&run(&p, 1.0));
        p.wind = 1.0;
        let windy = rms(&run(&p, 1.0));
        p.rain = 1.0;
        let wet = rms(&run(&p, 1.0));
        assert!(windy > calm + 0.005 && wet > windy);
    }
}
