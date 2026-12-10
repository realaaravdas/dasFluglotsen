//! Spatial-audio math (pure functions, unit tested) and the volume settings struct.
//!
//! Coordinates match the sim: `[x_east, y_up, z_south]`, yaw 0 = north (-z), 90 = east (+x).

use std::f32::consts::PI;

/// Volume settings. All values 0..1. Expose these to the UI (sliders) via `AudioEngine::settings`.
///
/// * `master`   multiplies everything
/// * `voice`    radio + cab voices
/// * `ambience` procedural beds (engines, vehicles, wind, rain)
/// * `music`    reserved for a future music bed (not used yet)
/// * `muted`    M key
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioSettings {
    pub master: f32,
    pub music: f32,
    pub voice: f32,
    pub ambience: f32,
    pub muted: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { master: 0.8, music: 0.6, voice: 0.9, ambience: 0.7, muted: false }
    }
}

impl AudioSettings {
    pub fn voice_gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.master.clamp(0.0, 1.0) * self.voice.clamp(0.0, 1.0) }
    }
    pub fn ambience_gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.master.clamp(0.0, 1.0) * self.ambience.clamp(0.0, 1.0) }
    }
}

/// Where the player's ears are.
#[derive(Debug, Clone, Copy, Default)]
pub struct Listener {
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    /// Open balcony / drone: no glass between the listener and the airfield.
    pub outdoors: bool,
}

pub const LOCAL_REF_DIST: f32 = 1.0;
pub const LOCAL_CUTOFF_DIST: f32 = 28.0;

pub fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Inverse-distance rolloff: 1.0 inside `ref_d`, `ref_d / d` beyond, fading to exactly 0 at `cutoff`
/// (the last 20 % of the range is a smooth fade so voices do not pop out of existence).
pub fn distance_gain(d: f32, ref_d: f32, cutoff: f32) -> f32 {
    if d >= cutoff {
        return 0.0;
    }
    let g = ref_d / d.max(ref_d);
    let fade_start = cutoff * 0.8;
    if d > fade_start {
        let t = ((d - fade_start) / (cutoff - fade_start)).clamp(0.0, 1.0);
        g * (1.0 - t * t * (3.0 - 2.0 * t))
    } else {
        g
    }
}

/// Low-pass cutoff (Hz) for a source `d` metres away (air + obstacles eat the highs): 9 kHz close, ~1.4 kHz at 28 m.
pub fn voice_cutoff_hz(d: f32) -> f32 {
    (9000.0 / (1.0 + d / 4.5)).clamp(1200.0, 9000.0)
}

/// Equal-power stereo gains `(left, right)` for a source relative to the listener's yaw.
/// A source straight ahead / behind is centred, 90 degrees to the right is fully right.
pub fn pan_gains(l: &Listener, src: [f32; 3]) -> (f32, f32) {
    let dx = src[0] - l.pos[0];
    let dz = src[2] - l.pos[2];
    let len = (dx * dx + dz * dz).sqrt();
    if len < 0.3 {
        return (std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2);
    }
    let yaw = l.yaw_deg.to_radians();
    // right vector of a listener facing (sin yaw, -cos yaw) is (cos yaw, sin yaw)
    let pan = ((dx * yaw.cos() + dz * yaw.sin()) / len).clamp(-1.0, 1.0);
    let a = (pan + 1.0) * PI / 4.0;
    (a.cos(), a.sin())
}

/// Doppler pitch factor for a source moving with `vel` (m/s) heard from `listener`.
pub fn doppler_factor(src: [f32; 3], vel: [f32; 3], listener: [f32; 3]) -> f32 {
    const C: f32 = 343.0;
    let d = [listener[0] - src[0], listener[1] - src[1], listener[2] - src[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0);
    let toward = (vel[0] * d[0] + vel[1] * d[1] + vel[2] * d[2]) / len;
    (C / (C - toward.clamp(-120.0, 120.0))).clamp(0.8, 1.25)
}

/// Radio signal quality multiplier for an aircraft `d` metres from the tower: clean inside 1.5 km, weak at 8 km+.
pub fn radio_distance_factor(d: f32) -> f32 {
    (1.0 - ((d - 1500.0) / 6500.0).clamp(0.0, 1.0) * 0.55).clamp(0.45, 1.0)
}

/// How "thin" (band narrowed) a far aircraft sounds, 0..1.
pub fn radio_thinness(d: f32) -> f32 {
    ((d - 1500.0) / 6500.0).clamp(0.0, 1.0) * 0.8
}

/// Apply one-pole low-pass in place.
pub fn lowpass_in_place(buf: &mut [f32], cutoff_hz: f32, rate: f32) {
    let a = 1.0 - (-2.0 * PI * cutoff_hz / rate).exp();
    let mut y = 0.0;
    for s in buf.iter_mut() {
        y += a * (*s - y);
        *s = y;
    }
}

/// Interleaved stereo from mono with a pan, gain and distance low-pass (two cascaded poles).
pub fn spatialise_mono(mono: &[f32], rate: u32, gain: f32, pan: (f32, f32), cutoff_hz: f32) -> Vec<f32> {
    let mut m = mono.to_vec();
    lowpass_in_place(&mut m, cutoff_hz, rate as f32);
    lowpass_in_place(&mut m, cutoff_hz * 1.4, rate as f32);
    let mut out = Vec::with_capacity(m.len() * 2);
    for s in m {
        out.push(s * gain * pan.0);
        out.push(s * gain * pan.1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuation_curve() {
        assert_eq!(distance_gain(0.2, 1.0, 28.0), 1.0);
        assert_eq!(distance_gain(1.0, 1.0, 28.0), 1.0);
        assert!((distance_gain(2.0, 1.0, 28.0) - 0.5).abs() < 1e-6);
        assert!((distance_gain(4.0, 1.0, 28.0) - 0.25).abs() < 1e-6);
        assert_eq!(distance_gain(28.0, 1.0, 28.0), 0.0);
        assert_eq!(distance_gain(100.0, 1.0, 28.0), 0.0);
        // monotonic non-increasing
        let mut prev = 2.0;
        for i in 0..300 {
            let g = distance_gain(i as f32 * 0.1, 1.0, 28.0);
            assert!(g <= prev + 1e-6, "not monotonic at {i}");
            prev = g;
        }
        assert!(voice_cutoff_hz(1.0) > voice_cutoff_hz(10.0));
        assert!(voice_cutoff_hz(100.0) >= 1200.0);
    }

    #[test]
    fn panning_follows_listener_yaw() {
        let l = Listener { pos: [0.0, 0.0, 0.0], yaw_deg: 0.0, outdoors: false };
        // facing north: east is on the right, west on the left, north centred
        let (ll, rr) = pan_gains(&l, [10.0, 0.0, 0.0]);
        assert!(rr > 0.99 && ll < 0.05, "{ll} {rr}");
        let (ll, rr) = pan_gains(&l, [-10.0, 0.0, 0.0]);
        assert!(ll > 0.99 && rr < 0.05);
        let (ll, rr) = pan_gains(&l, [0.0, 0.0, -10.0]);
        assert!((ll - rr).abs() < 1e-3);
        // facing east the north source is on the left
        let l = Listener { yaw_deg: 90.0, ..l };
        let (ll, rr) = pan_gains(&l, [0.0, 0.0, -10.0]);
        assert!(ll > 0.99 && rr < 0.05, "{ll} {rr}");
        // equal power
        for yaw in [0.0, 33.0, 200.0] {
            let l = Listener { pos: [1.0, 0.0, 2.0], yaw_deg: yaw, outdoors: false };
            let (a, b) = pan_gains(&l, [5.0, 0.0, -3.0]);
            assert!((a * a + b * b - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn doppler_and_radio_distance() {
        let approaching = doppler_factor([0.0, 0.0, -1000.0], [0.0, 0.0, 80.0], [0.0, 0.0, 0.0]);
        let receding = doppler_factor([0.0, 0.0, -1000.0], [0.0, 0.0, -80.0], [0.0, 0.0, 0.0]);
        assert!(approaching > 1.2 - 0.0 && receding < 0.85, "{approaching} {receding}");
        assert!((doppler_factor([0.0, 0.0, -500.0], [0.0; 3], [0.0; 3]) - 1.0).abs() < 1e-6);
        assert_eq!(radio_distance_factor(500.0), 1.0);
        assert!(radio_distance_factor(9000.0) < 0.5);
        assert!(radio_thinness(9000.0) > radio_thinness(3000.0));
    }

    #[test]
    fn settings_mute_and_gains() {
        let mut s = AudioSettings::default();
        assert!(s.voice_gain() > 0.5 && s.ambience_gain() > 0.3);
        s.muted = true;
        assert_eq!(s.voice_gain(), 0.0);
        assert_eq!(s.ambience_gain(), 0.0);
    }

    #[test]
    fn spatialise_pans_and_filters() {
        let mono: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.7).sin()).collect();
        let st = spatialise_mono(&mono, 16000, 0.5, (0.0, 1.0), 2000.0);
        assert_eq!(st.len(), 8000);
        assert!(st.iter().step_by(2).all(|v| *v == 0.0));
        assert!(st.iter().skip(1).step_by(2).any(|v| v.abs() > 0.01));
    }
}
