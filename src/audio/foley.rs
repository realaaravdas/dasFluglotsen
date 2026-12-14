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
    fn breath_grows_with_exertion() {
        assert!(rms(&breath(1.0, 1)) > rms(&breath(0.2, 1)) * 1.5);
    }
}
