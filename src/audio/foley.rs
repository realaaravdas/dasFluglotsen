//! Procedural player foley: footsteps per surface (terrazzo, carpet, asphalt, grass, metal stairs), breathing, UI
//! clicks, the elevator chime, buggy bumps and jet-blast rumble.  Everything is synthesised from filtered noise and
//! decaying sines, mono at `RATE`, so there are no assets.  `AudioEngine::pump` turns `sim.player.audio_events` into
//! these buffers; the radio engine is not involved.
use crate::sim::player::AudioEvent;
use crate::sim::walk::Surface;

pub const RATE: u32 = 22_050;

/// Tiny deterministic noise generator (xorshift) so buffers are repeatable in tests.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn env_ad(t: f32, attack: f32, decay: f32) -> f32 {
    if t < attack {
        t / attack.max(1e-4)
    } else {
        (-(t - attack) / decay.max(1e-4)).exp()
    }
}

/// One footstep.  `seed` varies the pitch / timbre so successive steps are not identical.
pub fn footstep(surface: Surface, vol: f32, sprint: bool, seed: u32) -> Vec<f32> {
    let mut n = Noise(seed.wrapping_mul(2_654_435_761).max(1));
    let dur = match surface {
        Surface::Carpet => 0.16,
        Surface::Grass => 0.2,
        Surface::Metal => 0.34,
        _ => 0.22,
    };
    let len = (dur * RATE as f32) as usize;
    let mut out = vec![0.0f32; len];
    let jitter = 0.9 + 0.2 * (n.next() * 0.5 + 0.5);
    let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
    let (cut, thump_hz, thump_amp, click, ring_hz, ring_amp, decay) = match surface {
        Surface::Terrazzo => (0.32, 95.0, 0.55, 0.55, 2300.0, 0.05, 0.035),
        Surface::Carpet => (0.07, 70.0, 0.55, 0.0, 0.0, 0.0, 0.05),
        Surface::Asphalt => (0.22, 85.0, 0.5, 0.25, 0.0, 0.0, 0.045),
        Surface::Grass => (0.12, 60.0, 0.3, 0.0, 0.0, 0.0, 0.07),
        Surface::Metal => (0.42, 110.0, 0.4, 0.5, 780.0, 0.32, 0.1),
    };
    let sprint_k = if sprint { 1.25 } else { 1.0 };
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let nz = n.next();
        lp1 += (nz - lp1) * cut;
        lp2 += (lp1 - lp2) * (cut * 1.4).min(0.9);
        let body = lp2 * env_ad(t, 0.004, decay * 1.3);
        let thump = (t * thump_hz * jitter * std::f32::consts::TAU).sin() * env_ad(t, 0.003, 0.05) * thump_amp;
        let tick = nz * env_ad(t, 0.0005, 0.006) * click;
        let ring = if ring_hz > 0.0 { (t * ring_hz * jitter * std::f32::consts::TAU).sin() * env_ad(t, 0.001, 0.09) * ring_amp } else { 0.0 };
        *o = (body * 1.6 + thump + tick + ring) * vol * sprint_k * 0.55;
    }
    out
}

/// One breath: `strength` 0..1 (loud, ragged gasp when exhausted).
pub fn breath(strength: f32, seed: u32) -> Vec<f32> {
    let mut n = Noise(seed.wrapping_mul(40_503).max(7));
    let dur = 0.55 + 0.5 * strength;
    let len = (dur * RATE as f32) as usize;
    let mut out = vec![0.0f32; len];
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / len as f32;
        // inhale swell then a shorter, softer exhale
        let env = if t < 0.45 { (t / 0.45).powf(1.5) } else { (1.0 - (t - 0.45) / 0.55).max(0.0).powf(1.2) * 0.8 };
        let nz = n.next();
        a += (nz - a) * 0.16;
        b += (a - b) * 0.2;
        let formant = (i as f32 * 0.0007 * (1.0 + t)).sin() * 0.25 + 0.75;
        *o = b * env * formant * (0.25 + 0.75 * strength) * 1.4;
    }
    out
}

pub fn click() -> Vec<f32> {
    let mut n = Noise(12345);
    (0..(0.05 * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            (n.next() * 0.3 + (t * 1800.0 * std::f32::consts::TAU).sin() * 0.5) * env_ad(t, 0.0004, 0.008) * 0.5
        })
        .collect()
}

pub fn pickup() -> Vec<f32> {
    let mut n = Noise(777);
    (0..(0.18 * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let rustle = n.next() * env_ad(t, 0.01, 0.05) * 0.18;
            let thunk = (t * 140.0 * std::f32::consts::TAU).sin() * env_ad(t, 0.002, 0.04) * 0.35;
            rustle + thunk
        })
        .collect()
}

/// Two-tone elevator chime.
pub fn elevator_ding() -> Vec<f32> {
    (0..(1.4 * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let a = (t * 1175.0 * std::f32::consts::TAU).sin() * env_ad(t, 0.002, 0.35);
            let t2 = (t - 0.28).max(0.0);
            let b = if t > 0.28 { (t2 * 880.0 * std::f32::consts::TAU).sin() * env_ad(t2, 0.002, 0.55) } else { 0.0 };
            (a * 0.28 + b * 0.32) * 0.8
        })
        .collect()
}

/// Short UI cues for the shift score (F-GAME-01): soft bell arpeggios, a falling pair for a lost streak.
pub fn chime(kind: u8) -> Vec<f32> {
    let notes: &[(f32, f32)] = match kind {
        0 => &[(784.0, 0.0), (1175.0, 0.09)],
        1 => &[(659.0, 0.0), (880.0, 0.08), (1319.0, 0.16), (1760.0, 0.26)],
        2 => &[(523.0, 0.0), (659.0, 0.12), (784.0, 0.24), (1047.0, 0.36)],
        _ => &[(440.0, 0.0), (330.0, 0.14)],
    };
    let len = notes.last().map(|n| n.1).unwrap_or(0.0) + 0.9;
    (0..(len * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let mut v = 0.0;
            for &(f, t0) in notes {
                if t >= t0 {
                    let u = t - t0;
                    // bell: fundamental + a quiet inharmonic partial
                    let w = (u * f * std::f32::consts::TAU).sin() + 0.25 * (u * f * 2.76 * std::f32::consts::TAU).sin() * (-u * 9.0).exp();
                    v += w * env_ad(u, 0.003, 0.32);
                }
            }
            v * 0.16
        })
        .collect()
}

pub fn bump(strength: f32) -> Vec<f32> {
    let mut n = Noise(4242);
    let mut lp = 0.0;
    (0..(0.3 * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            lp += (n.next() - lp) * 0.12;
            (lp * 1.2 + (t * 70.0 * std::f32::consts::TAU).sin() * 0.6) * env_ad(t, 0.002, 0.08) * strength.clamp(0.1, 1.0) * 0.8
        })
        .collect()
}

pub fn blast(strength: f32) -> Vec<f32> {
    let mut n = Noise(99);
    let (mut a, mut b) = (0.0, 0.0);
    (0..(1.6 * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            a += (n.next() - a) * 0.05;
            b += (a - b) * 0.08;
            b * 3.2 * env_ad(t, 0.15, 0.7) * strength.clamp(0.2, 1.0)
        })
        .collect()
}

/// The cab espresso machine, about 3.3 s: a burr-grinder whir (0-0.8 s), the click of the group handle, then the
/// vibration pump's 50 Hz buzz with its rattle, the hiss of steam and the gurgle and drip of the shot.
pub fn espresso(seed: u32) -> Vec<f32> {
    let mut n = Noise(seed.wrapping_mul(97_531).max(11));
    let tau = std::f32::consts::TAU;
    let len = (3.3 * RATE as f32) as usize;
    let (mut g1, mut g2, mut h1, mut h2, mut d1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut drip_t = -1.0f32;
    let mut out = vec![0.0f32; len];
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let nz = n.next();
        // grinder: band-limited noise amplitude-modulated by the burr rotation, spinning up and down
        let g_env = if t < 0.8 { (t / 0.06).min(1.0) * (1.0 - ((t - 0.7) / 0.1).clamp(0.0, 1.0)) } else { 0.0 };
        g1 += (nz - g1) * 0.45;
        g2 += (g1 - g2) * 0.35;
        let burr = 0.6 + 0.4 * (t * 37.0 * tau).sin().abs();
        let grind = (g1 - g2) * burr * g_env * 0.9 + (t * 210.0 * tau).sin() * g_env * 0.05;
        // the portafilter locking into the group
        let lock = if (0.95..1.05).contains(&t) { nz * env_ad(t - 0.95, 0.0005, 0.012) * 0.5 } else { 0.0 };
        // vibration pump: 50 Hz with strong odd harmonics, slightly rattly
        let p_env = ((t - 1.1) / 0.08).clamp(0.0, 1.0) * (1.0 - ((t - 3.0) / 0.15).clamp(0.0, 1.0));
        let ph = t * 50.0 * tau;
        let pump = (ph.sin() + 0.45 * (3.0 * ph).sin() + 0.2 * (5.0 * ph).sin() + 0.12 * (7.0 * ph).sin()) * (0.85 + 0.15 * nz);
        // steam hiss and the shot gurgling through (low-passed noise bursts)
        h1 += (nz - h1) * 0.6;
        h2 += (h1 - h2) * 0.5;
        let hiss = (h1 - h2) * p_env * (0.25 + 0.2 * (t * 3.1).sin().abs());
        d1 += (nz - d1) * 0.05;
        let gurgle = d1 * p_env * (0.5 + 0.5 * (t * 9.0 * tau).sin().max(0.0)) * 1.4;
        // drips into the cup at irregular intervals once the shot runs
        if t > 1.6 && t < 3.25 && n.next() > 0.99965 && t - drip_t > 0.12 {
            drip_t = t;
        }
        let dt = t - drip_t;
        let drip = if drip_t > 0.0 && dt < 0.06 { ((900.0 + 900.0 * dt * 10.0) * dt * tau).sin() * env_ad(dt, 0.001, 0.015) * 0.18 } else { 0.0 };
        *o = (grind * 0.5 + lock + pump * p_env * 0.07 + hiss * 0.5 + gurgle * 0.35 + drip).clamp(-1.0, 1.0);
    }
    out
}

/// Buffer for one event, with a stereo pan (-1..1 irrelevant for foley, always centred).
pub fn render(e: &AudioEvent, seed: u32) -> Vec<f32> {
    match *e {
        AudioEvent::Footstep { surface, vol, sprint } => footstep(surface, vol, sprint, seed),
        AudioEvent::Breath { strength } => breath(strength, seed),
        AudioEvent::Click => click(),
        AudioEvent::Pickup => pickup(),
        AudioEvent::ElevatorDing => elevator_ding(),
        AudioEvent::Bump { strength } => bump(strength),
        AudioEvent::Blast { strength } => blast(strength),
        AudioEvent::Espresso => espresso(seed),
        AudioEvent::Chime { kind } => chime(kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    #[test]
    fn footsteps_exist_for_every_surface_and_stay_in_range() {
        for s in [Surface::Terrazzo, Surface::Carpet, Surface::Asphalt, Surface::Grass, Surface::Metal] {
            let v = footstep(s, 1.0, false, 5);
            assert!(v.len() > 1000);
            assert!(rms(&v) > 0.003, "{s:?} is audible");
            assert!(v.iter().all(|x| x.abs() <= 1.0 && x.is_finite()), "{s:?} stays in range");
        }
    }

    #[test]
    fn hard_floors_click_more_than_carpet_and_sprint_is_louder() {
        let hard = footstep(Surface::Terrazzo, 1.0, false, 3);
        let soft = footstep(Surface::Carpet, 1.0, false, 3);
        let hi = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / v.len() as f32;
        assert!(hi(&hard) > hi(&soft));
        assert!(rms(&footstep(Surface::Asphalt, 1.0, true, 3)) > rms(&footstep(Surface::Asphalt, 1.0, false, 3)));
    }

    #[test]
    fn espresso_grinds_then_pumps_and_stays_in_range() {
        let v = espresso(3);
        assert!(v.len() as f32 / RATE as f32 > 3.0);
        let seg = |a: f32, b: f32| rms(&v[(a * RATE as f32) as usize..(b * RATE as f32) as usize]);
        assert!(seg(0.1, 0.6) > 0.01, "grinder audible");
        assert!(seg(1.4, 2.8) > 0.01, "pump audible");
        assert!(v.iter().all(|x| x.abs() <= 1.0 && x.is_finite()));
    }

    #[test]
    fn breath_grows_with_exertion() {
        assert!(rms(&breath(1.0, 1)) > rms(&breath(0.2, 1)) * 1.5);
    }
}
