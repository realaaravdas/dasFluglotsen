//! Radio / cab effect chains, all in plain Rust on the stitched buffer (mono f32).

use super::synth::SR;
use rand::Rng;
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    /// A pilot heard over VHF in the tower speaker.
    RadioPilot,
    /// The player's own transmission (clean sidetone, short PTT click).
    RadioController,
    /// Handheld radio of a ground crew: narrower, noisier.
    RadioGround,
    /// A colleague talking in the cab: clean, slightly roomy.
    Cab,
    /// Public address.
    Pa,
}

#[derive(Debug, Clone, Copy)]
pub struct FxParams {
    pub kind: FxKind,
    /// Signal quality 0..1 (1 = strong and clean, < 0.65 gets static and dropouts).
    pub quality: f32,
    /// Far aircraft sound thinner: narrows the voice band (0..1).
    pub thin: f32,
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }
    fn lowpass(f: f32, q: f32) -> Self {
        let w = 2.0 * PI * f / SR as f32;
        let (s, c) = (w.sin(), w.cos());
        let al = s / (2.0 * q);
        Self::norm((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }
    fn highpass(f: f32, q: f32) -> Self {
        let w = 2.0 * PI * f / SR as f32;
        let (s, c) = (w.sin(), w.cos());
        let al = s / (2.0 * q);
        Self::norm((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }
    fn peaking(f: f32, q: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let w = 2.0 * PI * f / SR as f32;
        let (s, c) = (w.sin(), w.cos());
        let al = s / (2.0 * q);
        Self::norm(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

struct Chain(Vec<Biquad>);

impl Chain {
    fn run(&mut self, buf: &mut [f32]) {
        for s in buf.iter_mut() {
            let mut v = *s;
            for f in &mut self.0 {
                v = f.process(v);
            }
            *s = v;
        }
    }
}

fn band(hp: f32, lp: f32) -> Chain {
    Chain(vec![Biquad::highpass(hp, 0.707), Biquad::highpass(hp, 0.9), Biquad::lowpass(lp, 0.707), Biquad::lowpass(lp, 0.9)])
}

fn ms(m: f32) -> usize {
    (m * SR as f32 / 1000.0) as usize
}

fn compress(buf: &mut [f32], th_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, makeup_db: f32) {
    let at = (-1.0 / (attack_ms * 0.001 * SR as f32)).exp();
    let rl = (-1.0 / (release_ms * 0.001 * SR as f32)).exp();
    let makeup = 10f32.powf(makeup_db / 20.0);
    let mut env = 0.0f32;
    for s in buf.iter_mut() {
        let a = s.abs();
        env = if a > env { at * env + (1.0 - at) * a } else { rl * env + (1.0 - rl) * a };
        let db = 20.0 * env.max(1e-6).log10();
        let gain_db = if db > th_db { (th_db - db) * (1.0 - 1.0 / ratio) } else { 0.0 };
        *s *= 10f32.powf(gain_db / 20.0) * makeup;
    }
}

/// Tube-like saturation: asymmetric soft clip with a touch of even harmonics.
fn saturate(buf: &mut [f32], drive: f32) {
    let norm = drive.tanh();
    let mut dc = 0.0f32;
    for s in buf.iter_mut() {
        let x = *s;
        let y = (drive * (x + 0.12 * x * x.abs())).tanh() / norm;
        // DC blocker (the asymmetric term shifts the mean)
        dc += 0.002 * (y - dc);
        *s = y - dc;
    }
}

fn reverb(buf: &mut Vec<f32>, taps: &[(f32, f32)], mix: f32, tail_ms: f32) {
    let tail = ms(tail_ms);
    let n = buf.len();
    buf.resize(n + tail, 0.0);
    let dry = buf.clone();
    let mut wet = vec![0.0f32; buf.len()];
    for i in 0..buf.len() {
        let mut acc = dry[i];
        for (d, g) in taps {
            let dl = ms(*d);
            if i >= dl {
                acc += g * wet[i - dl];
            }
        }
        wet[i] = acc;
    }
    for i in 0..buf.len() {
        buf[i] = dry[i] * (1.0 - mix * 0.5) + (wet[i] - dry[i]) * mix;
    }
}

fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0f32, |m, x| m.max(x.abs()))
}

fn normalise_peak(buf: &mut [f32], target: f32) {
    let p = peak(buf);
    if p > 1e-6 {
        let g = target / p;
        for s in buf.iter_mut() {
            *s *= g;
        }
    }
}

fn noise<R: Rng>(rng: &mut R, n: usize, hp: f32, lp: f32) -> Vec<f32> {
    let mut v: Vec<f32> = (0..n).map(|_| rng.gen_range(-1.0f32..1.0)).collect();
    band(hp, lp).run(&mut v);
    let p = (v.iter().map(|x| x * x).sum::<f32>() / n.max(1) as f32).sqrt().max(1e-6);
    for s in &mut v {
        *s /= p * 1.0;
    }
    v // unit RMS
}

/// Process the clean stitched speech into what is heard in the cab.
pub fn process<R: Rng>(speech: &[f32], p: FxParams, rng: &mut R) -> Vec<f32> {
    match p.kind {
        FxKind::Cab => process_cab(speech, rng, false),
        FxKind::Pa => process_cab(speech, rng, true),
        _ => process_radio(speech, p, rng),
    }
}

fn process_cab<R: Rng>(speech: &[f32], rng: &mut R, pa: bool) -> Vec<f32> {
    let mut x = speech.to_vec();
    if pa {
        band(400.0, 4500.0).run(&mut x);
        compress(&mut x, -22.0, 4.0, 4.0, 120.0, 8.0);
        saturate(&mut x, 1.9);
    } else {
        Chain(vec![Biquad::highpass(110.0, 0.707), Biquad::lowpass(7200.0, 0.707), Biquad::peaking(2800.0, 0.8, 1.5)]).run(&mut x);
        compress(&mut x, -22.0, 2.5, 8.0, 160.0, 4.0);
    }
    let mut out = vec![0.0f32; ms(60.0)];
    out.extend_from_slice(&x);
    out.extend(std::iter::repeat(0.0).take(ms(60.0)));
    if pa {
        reverb(&mut out, &[(41.0, 0.32), (83.0, 0.24), (131.0, 0.16), (197.0, 0.08)], 0.42, 450.0);
    } else {
        reverb(&mut out, &[(11.0, 0.22), (19.0, 0.16), (31.0, 0.12), (47.0, 0.08), (71.0, 0.05)], 0.22, 220.0);
    }
    // faint room tone that fades in and out around the voice
    let n = out.len();
    let tone = noise(rng, n, 60.0, 600.0);
    let fade = ms(120.0).min(n / 2).max(1);
    for i in 0..n {
        let e = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
        out[i] += tone[i] * 0.0016 * e;
    }
    normalise_peak(&mut out, if pa { 0.72 } else { 0.62 });
    out
}

fn process_radio<R: Rng>(speech: &[f32], p: FxParams, rng: &mut R) -> Vec<f32> {
    let q = p.quality.clamp(0.0, 1.0);
    let ground = p.kind == FxKind::RadioGround;
    let ctrl = p.kind == FxKind::RadioController;
    let mut x = speech.to_vec();

    // 1. band-limit to the VHF voice channel and add a little presence
    let (hp, lp) = if ground { (400.0, 3000.0) } else if ctrl { (280.0, 3600.0) } else { (300.0, 3400.0) };
    let (hp, lp) = (hp + 160.0 * p.thin, lp - 800.0 * p.thin);
    let mut chain = band(hp, lp);
    chain.0.push(Biquad::peaking(1800.0, 0.8, if ground { 4.5 } else { 3.0 }));
    chain.run(&mut x);

    // 2. squash + tube-ish saturation
    compress(&mut x, -19.0, if ctrl { 2.5 } else { 4.0 }, 4.0, 110.0, 7.0);
    let drive = 1.3 + if ground { 0.9 } else { 0.0 } + (1.0 - q) * 1.0 - if ctrl { 0.3 } else { 0.0 };
    saturate(&mut x, drive);
    normalise_peak(&mut x, 0.62 * (0.72 + 0.28 * q));

    // 3. weak signals: dropouts
    if !ctrl && q < 0.66 && x.len() > ms(600.0) {
        let n = rng.gen_range(1..=3 + ((0.66 - q) * 6.0) as usize);
        let mut gain = vec![1.0f32; x.len()];
        for _ in 0..n {
            let dur = ms(rng.gen_range(25.0..85.0));
            let start = rng.gen_range(ms(150.0)..x.len().saturating_sub(dur + ms(100.0)).max(ms(151.0)));
            for g in gain.iter_mut().skip(start).take(dur) {
                *g = 0.04;
            }
        }
        // smooth gain edges
        let mut s = 1.0f32;
        for (i, g) in gain.iter().enumerate() {
            s += (g - s) * 0.02;
            x[i] *= s;
        }
    }

    // 4. timeline: PTT lead-in + speech + squelch tail + kerchunk
    let lead = ms(if ctrl { 55.0 } else { rng.gen_range(80.0..130.0) });
    let tail_noise = ms(rng.gen_range(110.0..170.0));
    let thump = ms(45.0);
    let tail = tail_noise + thump + ms(30.0);
    let total = lead + x.len() + tail;
    let mut out = vec![0.0f32; total];
    for (i, s) in x.iter().enumerate() {
        out[lead + i] = *s;
    }

    // 5. noise floor: ducked by the voice, bursting open / shut at squelch
    let level = (0.004 + 0.030 * (1.0 - q).powf(1.3)) * if ground { 1.5 } else if ctrl { 0.35 } else { 1.0 };
    let nz = noise(rng, total, hp * 0.8, lp * 1.05);
    let mut env = 0.0f32;
    for i in 0..total {
        let sp = out[i].abs();
        env += (sp - env) * if sp > env { 0.01 } else { 0.0008 };
        let mut amp = level * (1.0 - 0.55 * (env * 2.5).min(1.0));
        if i < lead {
            // squelch opening burst
            let t = i as f32 / lead as f32;
            amp = level * (1.0 + 4.0 * (1.0 - t).powi(2));
        } else if i >= lead + x.len() {
            let t = (i - lead - x.len()) as f32 / tail_noise as f32;
            if t < 1.0 {
                amp = level * (1.0 + 5.0 * (1.0 - t).powi(2));
            } else {
                amp = 0.0;
            }
        }
        out[i] += nz[i] * amp;
    }
    // crackle for weak signals
    if !ctrl && q < 0.85 {
        let prob = (0.85 - q) * 0.0006;
        for i in lead..lead + x.len() {
            if rng.gen::<f32>() < prob {
                let a = rng.gen_range(0.05..0.22) * if rng.gen::<bool>() { 1.0 } else { -1.0 };
                for k in 0..ms(2.0) {
                    if i + k < total {
                        out[i + k] += a * (1.0 - k as f32 / ms(2.0) as f32);
                    }
                }
            }
        }
    }

    // 6. PTT click at the start, kerchunk at the end
    let click = ms(5.0);
    let ca = if ctrl { 0.10 } else { 0.18 };
    for k in 0..click {
        let t = k as f32 / click as f32;
        out[k] += ca * (1.0 - t).powi(2) * if k % 2 == 0 { 1.0 } else { -0.6 };
    }
    let kc = lead + x.len() + tail_noise;
    for k in 0..thump + ms(25.0) {
        if kc + k >= total {
            break;
        }
        let t = k as f32 / SR as f32;
        let f = 210.0 - 1800.0 * t.min(0.04);
        let env = (-t * 70.0).exp();
        out[kc + k] += 0.17 * env * (2.0 * PI * f * t).sin();
        if k < ms(2.0) {
            out[kc + k] += 0.14 * (1.0 - k as f32 / ms(2.0) as f32);
        }
    }

    // 7. tower speaker: a little cab ambience around it
    reverb(&mut out, &[(13.0, 0.12), (27.0, 0.08), (43.0, 0.05)], 0.12, 90.0);
    let n = out.len();
    let tone = noise(rng, n, 50.0, 500.0);
    let fade = ms(100.0).min(n / 2).max(1);
    for i in 0..n {
        let e = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
        out[i] += tone[i] * 0.0020 * e;
    }

    // 8. final limiter / level
    for s in &mut out {
        *s = (*s * 1.1).tanh() * 0.9;
    }
    let fade = ms(4.0).min(out.len() / 2);
    let l = out.len();
    for i in 0..fade {
        out[l - 1 - i] *= i as f32 / fade as f32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn tone(n: usize) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * 0.09).sin() * 0.3 * (1.0 + (i as f32 * 0.0007).sin())).collect()
    }

    #[test]
    fn radio_adds_lead_and_tail_and_stays_bounded() {
        let sp = tone(SR as usize);
        let mut rng = StdRng::seed_from_u64(3);
        for kind in [FxKind::RadioPilot, FxKind::RadioController, FxKind::RadioGround, FxKind::Cab, FxKind::Pa] {
            for q in [0.3, 0.7, 1.0] {
                let out = process(&sp, FxParams { kind, quality: q, thin: 0.0 }, &mut rng);
                assert!(out.len() > sp.len(), "{kind:?}");
                assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{kind:?} q={q}");
                assert!(peak(&out) > 0.2, "{kind:?} too quiet");
            }
        }
    }

    #[test]
    fn radio_is_band_limited() {
        // 100 Hz and 6.5 kHz tones should be strongly attenuated relative to 1 kHz by the voice-channel filter
        let mk = |f: f32| -> Vec<f32> { (0..SR as usize).map(|i| (2.0 * PI * f * i as f32 / SR as f32).sin() * 0.3).collect() };
        let rms = |v: &[f32]| (v[2000..].iter().map(|x| x * x).sum::<f32>() / (v.len() - 2000) as f32).sqrt();
        let run = |f: f32| {
            let mut v = mk(f);
            band(300.0, 3400.0).run(&mut v);
            rms(&v)
        };
        let (mid, low, high) = (run(1000.0), run(100.0), run(6500.0));
        assert!(low < mid * 0.2, "low {low} mid {mid}");
        assert!(high < mid * 0.2, "high {high} mid {mid}");
    }
}
