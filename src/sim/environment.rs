use crate::data::airports::{AirportDef, LandmarkKind};
use crate::state::story::{ShiftPeriod, WeatherType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbientTraffic {
    pub kind: AmbientKind,
    pub pos: [f32; 3],
    pub heading_deg: f32,
    pub speed_mps: f32,
    pub color: [f32; 3],
    pub track_offset: f32,
    pub track_len: f32,
    pub track_center: [f32; 2],
    pub track_yaw: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmbientKind {
    HighwayCar,
    HarborShip,
    MaglevTrain,
}

#[derive(Debug, Clone, Default)]
pub struct EnvironmentSim {
    pub sun_dir: [f32; 3],
    /// day of the year driving the sun's declination (1 = 1 Jan); late July by default, advances with each new shift day
    pub day_of_year: f32,
    pub sun_color: [f32; 3],
    pub ambient_color: [f32; 3],
    pub night_factor: f32, // 0.0 day .. 1.0 full night
    pub aurora_strength: f32,
    pub ambient_entities: Vec<AmbientTraffic>,
    /// Smoothly blended weather the renderer and lighting use (the sim's weather type switches instantly; what you see
    /// drifts toward it over about a minute).
    pub wx: WeatherBlend,
}

/// Continuous weather parameters eased toward the current [`WeatherType`].
#[derive(Debug, Clone, Default)]
pub struct WeatherBlend {
    /// Precipitation / fog kind weights 0..1.
    pub rain: f32,
    pub storm: f32,
    pub snow: f32,
    pub fog: f32,
    /// Cloud coverage, stratiform share (0 cumulus .. 1 flat deck), storm darkening, precipitation intensity.
    pub cover: f32,
    pub strat: f32,
    pub dark: f32,
    pub precip: f32,
    pub fog_rgb: [f32; 3],
    pub fog_density: f32,
    /// Ground wetness: soaks in fairly quickly under rain, dries over a few minutes.
    pub wet: f32,
    /// Wind at cloud level, m/s, blowing along `WIND_DIR`.
    pub wind_mps: f32,
    /// Integrated cloud drift (metres) so a change in wind speed never jumps the cloud field.
    pub cloud_off: [f32; 2],
    /// Lighting: direct sun dimming, sky-light dimming, desaturation; post-grade overcast and grey.
    pub sun_dim: f32,
    pub amb_dim: f32,
    pub grey: f32,
    pub overcast: f32,
    pub grade_grey: f32,
    init: bool,
}

/// Cloud-level wind direction (x east, z south), shared with the shader.
pub const WIND_DIR: [f32; 2] = [0.932, 0.362];

struct WxTarget {
    kind: [f32; 4],
    cloud: [f32; 4],
    fog_rgb: [f32; 3],
    fog_density: f32,
    wet: f32,
    wind: f32,
    light: [f32; 3],
    overcast: f32,
    grade_grey: f32,
}

fn wx_target(w: WeatherType) -> WxTarget {
    use WeatherType as W;
    let (kind, cloud) = match w {
        W::Clear => ([0.0, 0.0, 0.0, 0.0], [0.30, 0.0, 0.0, 0.0]),
        W::Cloudy => ([0.0, 0.0, 0.0, 0.0], [0.64, 0.35, 0.10, 0.0]),
        W::WindShear => ([0.0, 0.0, 0.0, 0.0], [0.60, 0.25, 0.25, 0.0]),
        W::Rain => ([1.0, 0.0, 0.0, 0.0], [0.95, 0.85, 0.55, 0.78]),
        W::Snow => ([0.0, 0.0, 1.0, 0.0], [0.97, 0.90, 0.30, 0.85]),
        W::Thunderstorm => ([0.0, 1.0, 0.0, 0.0], [1.00, 0.20, 1.00, 1.0]),
        W::Fog => ([0.0, 0.0, 0.0, 1.0], [1.00, 1.00, 0.20, 0.0]),
    };
    let (fog_rgb, fog_density, wet) = match w {
        W::Clear => ([0.66, 0.80, 0.94], 0.000018, 0.0),
        W::Cloudy => ([0.58, 0.67, 0.77], 0.00014, 0.1),
        W::Rain => ([0.36, 0.45, 0.56], 0.00038, 1.0),
        W::Fog => ([0.74, 0.79, 0.84], 0.00125, 0.35),
        W::Snow => ([0.80, 0.85, 0.92], 0.00052, 0.2),
        W::Thunderstorm => ([0.24, 0.28, 0.36], 0.00058, 1.0),
        W::WindShear => ([0.46, 0.52, 0.60], 0.00032, 0.6),
    };
    let light = match w {
        W::Clear => [1.0, 1.0, 0.0],
        W::Cloudy => [0.58, 0.88, 0.30],
        W::Rain => [0.20, 0.80, 0.62],
        W::WindShear => [0.46, 0.84, 0.40],
        W::Fog => [0.24, 0.84, 0.60],
        W::Snow => [0.30, 0.95, 0.55],
        W::Thunderstorm => [0.10, 0.58, 0.55],
    };
    let overcast = match w {
        W::Clear => 0.0,
        W::Cloudy => 0.55,
        W::WindShear => 0.6,
        _ => 1.0,
    };
    let grade_grey = match w {
        W::Clear => 0.0,
        W::Cloudy => 0.10,
        W::Rain => 0.22,
        W::Fog => 0.15,
        W::Snow => 0.10,
        W::Thunderstorm => 0.26,
        W::WindShear => 0.12,
    };
    let wind = 10.0 + kind[0] * 6.0 + kind[1] * 16.0 + kind[2] * 3.0 - kind[3] * 7.0;
    WxTarget { kind, cloud, fog_rgb, fog_density, wet, wind, light, overcast, grade_grey }
}

impl WeatherBlend {
    /// Ease toward `w`. Clouds build or break up with a ~25 s time constant (about a minute to settle), precipitation
    /// follows the cloud cover, the ground wets in ~40 s and dries in ~3 min. The first call snaps.
    pub fn update(&mut self, w: WeatherType, dt: f32) {
        let t = wx_target(w);
        let k = |tau: f32| if self.init { 1.0 - (-dt.max(0.0) / tau).exp() } else { 1.0 };
        let (kc, kp, kf) = (k(25.0), k(18.0), k(30.0));
        let ease = |v: &mut f32, target: f32, a: f32| *v += (target - *v) * a;
        ease(&mut self.cover, t.cloud[0], kc);
        ease(&mut self.strat, t.cloud[1], kc);
        ease(&mut self.dark, t.cloud[2], kc);
        // rain / snow only fall once the deck has thickened (and stop before it breaks up)
        let deck = if self.init { ((self.cover - 0.55) / 0.35).clamp(0.0, 1.0) } else { 1.0 };
        ease(&mut self.precip, t.cloud[3] * deck, kp);
        ease(&mut self.rain, t.kind[0], kp);
        ease(&mut self.storm, t.kind[1], kc);
        ease(&mut self.snow, t.kind[2], kp);
        ease(&mut self.fog, t.kind[3], kf);
        for i in 0..3 {
            ease(&mut self.fog_rgb[i], t.fog_rgb[i], kf);
        }
        // fog density eases in log space so 2e-5 -> 1e-3 doesn't sit near the top for most of the transition
        let ld = self.fog_density.max(1e-6).ln();
        self.fog_density = if self.init { (ld + (t.fog_density.ln() - ld) * kf).exp() } else { t.fog_density };
        let wet_k = if t.wet > self.wet { k(40.0) } else { k(180.0) };
        ease(&mut self.wet, t.wet, wet_k);
        ease(&mut self.wind_mps, t.wind, k(40.0));
        ease(&mut self.sun_dim, t.light[0], kc);
        ease(&mut self.amb_dim, t.light[1], kc);
        ease(&mut self.grey, t.light[2], kc);
        ease(&mut self.overcast, t.overcast, kc);
        ease(&mut self.grade_grey, t.grade_grey, kc);
        if self.init {
            self.cloud_off[0] += WIND_DIR[0] * self.wind_mps * dt;
            self.cloud_off[1] += WIND_DIR[1] * self.wind_mps * dt;
            // keep f32 precision: the shader's noise lattice repeats nowhere near this, so wrap far away
            for o in &mut self.cloud_off {
                if o.abs() > 2.0e6 {
                    *o = o.rem_euclid(2.0e6);
                }
            }
        }
        self.init = true;
    }

    /// Jump straight to `w` (new shift / airport).
    pub fn snap(&mut self, w: WeatherType) {
        self.init = false;
        self.update(w, 0.0);
    }
}

impl EnvironmentSim {
    pub fn init_for_airport(&mut self, ap: &AirportDef) {
        self.ambient_entities.clear();
        for lm in ap.landmarks {
            match lm.kind {
                LandmarkKind::Highway => {
                    let colors = [
                        [0.85, 0.22, 0.22],
                        [0.92, 0.92, 0.94],
                        [0.20, 0.48, 0.85],
                        [0.94, 0.78, 0.20],
                        [0.25, 0.28, 0.32],
                    ];
                    let len = lm.size[0].max(lm.size[2]);
                    for i in 0..14 {
                        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let offset = -len * 0.45 + (i as f32 / 14.0) * len * 0.9;
                        self.ambient_entities.push(AmbientTraffic {
                            kind: AmbientKind::HighwayCar,
                            pos: [lm.center[0], 0.8, lm.center[1]],
                            heading_deg: (lm.yaw_deg + if dir > 0.0 { 0.0 } else { 180.0 }) % 360.0,
                            speed_mps: (24.0 + (i % 4) as f32 * 4.0) * dir,
                            color: colors[i % colors.len()],
                            track_offset: offset,
                            track_len: len * 0.46,
                            track_center: lm.center,
                            track_yaw: lm.yaw_deg,
                        });
                    }
                }
                LandmarkKind::HarborShips => {
                    for i in 0..4 {
                        self.ambient_entities.push(AmbientTraffic {
                            kind: AmbientKind::HarborShip,
                            pos: [lm.center[0] + i as f32 * 180.0, 0.0, lm.center[1] - i as f32 * 120.0],
                            heading_deg: 65.0 + i as f32 * 25.0,
                            speed_mps: 6.5,
                            color: [0.65, 0.22, 0.18],
                            track_offset: i as f32 * 120.0 - 200.0,
                            track_len: 750.0,
                            track_center: lm.center,
                            track_yaw: 65.0,
                        });
                    }
                }
                LandmarkKind::MaglevTrack => {
                    self.ambient_entities.push(AmbientTraffic {
                        kind: AmbientKind::MaglevTrain,
                        pos: [lm.center[0], 8.5, lm.center[1]],
                        heading_deg: lm.yaw_deg,
                        speed_mps: 118.0, // ~425 km/h!
                        color: [0.95, 0.96, 0.99],
                        track_offset: -1200.0,
                        track_len: 1350.0,
                        track_center: lm.center,
                        track_yaw: lm.yaw_deg,
                    });
                }
                _ => {}
            }
        }
    }

    pub fn update_lighting_and_traffic(
        &mut self,
        hour: f32,
        latitude_deg: f32,
        weather: WeatherType,
        power_outage: bool,
        dt: f32,
    ) {
        // Real solar position (world: x east, y up, z south) from the airport latitude, the date and the local clock:
        // the sun rises in the east, crosses the southern sky (northern sky south of the tropics) and sets in the west,
        // so shadows swing and lengthen through the day. Clock = solar time + 1 h (summer time), so solar noon is 13:00.
        let (sin_alt, dir) = solar_direction(latitude_deg, if self.day_of_year < 1.0 { 203.0 } else { self.day_of_year }, hour - 1.0);
        let sun_elev = sin_alt;
        // keep the vector a little above the nadir (the sky / moon code reads it at night)
        let (mut sx, mut sy, mut sz) = (dir[0], dir[1], dir[2]);
        if sy < -0.32 {
            let h = (sx * sx + sz * sz).sqrt().max(1e-4);
            let k = (1.0 - 0.32f32 * 0.32).sqrt() / h;
            sx *= k;
            sz *= k;
            sy = -0.32;
        }
        let len = (sx * sx + sy * sy + sz * sz).sqrt().max(0.001);
        self.sun_dir = [sx / len, sy / len, sz / len];

        let day_t = ((sun_elev + 0.06) / 0.22).clamp(0.0, 1.0);
        self.night_factor = 1.0 - day_t;

        // Golden sunset / sunrise HDR warmth (16:30 - 19:15)
        let sunset_band = (1.0 - ((sun_elev - 0.12).abs() / 0.26).min(1.0)).max(0.0) * day_t;
        // (direct sun dimming, sky-light dimming, desaturation toward neutral grey): under overcast the sun is mostly
        // diffused (weak shadows, grey light) while the sky light stays comparatively bright.
        self.wx.update(weather, dt);
        let (sun_dim, amb_dim, grey) = (self.wx.sun_dim, self.wx.amb_dim, self.wx.grey);
        let desat = |c: [f32; 3], k: f32| {
            let l = c[0] * 0.30 + c[1] * 0.59 + c[2] * 0.11;
            [c[0] + (l - c[0]) * k, c[1] + (l - c[1]) * k, c[2] + (l - c[2]) * k]
        };

        // True Linear HDR Sun Radiance for AgX Filmic Tone Mapping
        let day_sun = [
            3.05 + 1.15 * sunset_band,
            2.88 - 0.32 * sunset_band,
            2.62 - 1.15 * sunset_band,
        ];
        let night_moon = [0.22, 0.30, 0.52];
        let sun_rgb = desat(
            [
                (day_sun[0] * day_t + night_moon[0] * self.night_factor) * sun_dim,
                (day_sun[1] * day_t + night_moon[1] * self.night_factor) * sun_dim,
                (day_sun[2] * day_t + night_moon[2] * self.night_factor) * sun_dim,
            ],
            grey * day_t,
        );
        self.sun_color = [sun_rgb[0].max(0.08), sun_rgb[1].max(0.10), sun_rgb[2].max(0.14)];

        let amb_scale = if power_outage { 0.16 } else { 1.0 };
        let amb_rgb = desat(
            [
                (0.10 + 0.28 * day_t + 0.08 * sunset_band) * amb_dim * amb_scale,
                (0.13 + 0.34 * day_t + 0.02 * sunset_band) * amb_dim * amb_scale,
                (0.24 + 0.44 * day_t - 0.05 * sunset_band) * amb_dim * amb_scale,
            ],
            grey * day_t * 0.8,
        );
        self.ambient_color = amb_rgb;

        self.aurora_strength = if latitude_deg > 60.0 {
            self.night_factor * 0.95
        } else {
            0.0
        };

        // Move ambient cars, ships, Maglev
        for ent in &mut self.ambient_entities {
            ent.track_offset += ent.speed_mps * dt;
            if ent.track_offset > ent.track_len {
                ent.track_offset = -ent.track_len;
            } else if ent.track_offset < -ent.track_len {
                ent.track_offset = ent.track_len;
            }
            let rad = ent.track_yaw.to_radians();
            let lane_shift = if ent.speed_mps >= 0.0 { 6.0 } else { -6.0 };
            ent.pos[0] = ent.track_center[0] + rad.cos() * ent.track_offset - rad.sin() * lane_shift;
            ent.pos[2] = ent.track_center[1] + rad.sin() * ent.track_offset + rad.cos() * lane_shift;
        }
    }
}

pub fn shift_from_hour(hour: f32) -> ShiftPeriod {
    if (6.0..14.0).contains(&hour) {
        ShiftPeriod::Morning
    } else if (14.0..22.0).contains(&hour) {
        ShiftPeriod::Afternoon
    } else {
        ShiftPeriod::Night
    }
}

pub fn visibility_for_weather(weather: WeatherType) -> f32 {
    match weather {
        WeatherType::Clear => 16000.0,
        WeatherType::Cloudy => 12000.0,
        WeatherType::Rain => 5800.0,
        WeatherType::Snow => 3400.0,
        WeatherType::Fog => 1600.0,
        WeatherType::Thunderstorm => 2800.0,
        WeatherType::WindShear => 6200.0,
    }
}

#[cfg(test)]
mod wx_tests {
    use super::*;

    #[test]
    fn weather_blends_over_about_a_minute_and_clouds_drift() {
        let mut b = WeatherBlend::default();
        b.snap(WeatherType::Clear);
        assert!((b.cover - 0.30).abs() < 1e-4 && b.precip == 0.0);
        let mut t = 0.0f32;
        let mut cover_at_10 = 0.0f32;
        while t < 120.0 {
            b.update(WeatherType::Rain, 0.1);
            t += 0.1;
            if (t - 10.0).abs() < 0.05 {
                cover_at_10 = b.cover;
                // the deck is still building: no rain falls from a broken sky yet
                assert!(b.precip < 0.25, "precip {} too early", b.precip);
            }
        }
        assert!(cover_at_10 > 0.35 && cover_at_10 < 0.75, "cover after 10 s: {cover_at_10}");
        assert!(b.cover > 0.92, "cover after 2 min: {}", b.cover);
        assert!(b.precip > 0.7 && b.rain > 0.95);
        assert!(b.fog_density > 3.0e-4);
        // clouds moved with the wind
        assert!(b.cloud_off[0].hypot(b.cloud_off[1]) > 1000.0);
        // and drying out is slower than wetting
        for _ in 0..600 {
            b.update(WeatherType::Clear, 0.1);
        }
        assert!(b.wet > 0.6 && b.wet < 0.85, "wet after 60 s of sun: {}", b.wet);
        assert!(b.precip < 0.05);
    }
}

/// Unit vector towards the sun (x east, y up, z south) and the sine of its altitude, for latitude `lat_deg`, day of year `n`
/// and local solar time `solar_h` (12 = solar noon). Standard declination / hour-angle formulas (Cooper 1969).
pub fn solar_direction(lat_deg: f32, n: f32, solar_h: f32) -> (f32, [f32; 3]) {
    let decl = (23.44f32).to_radians() * (std::f32::consts::TAU * (284.0 + n) / 365.0).sin();
    let ha = (15.0 * (solar_h - 12.0)).to_radians();
    let lat = lat_deg.to_radians();
    let up = lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos();
    let east = -decl.cos() * ha.sin();
    let north = lat.cos() * decl.sin() - lat.sin() * decl.cos() * ha.cos();
    (up, [east, up, -north])
}

#[cfg(test)]
mod solar_tests {
    use super::solar_direction;

    #[test]
    fn sun_rises_east_crosses_south_and_sets_west_at_sfo() {
        // San Francisco, 22 July
        let (s_noon, d_noon) = solar_direction(37.6, 203.0, 12.0);
        let alt = s_noon.asin().to_degrees();
        assert!((alt - 72.5).abs() < 1.5, "noon altitude {alt}");
        assert!(d_noon[2] > 0.0 && d_noon[0].abs() < 0.01, "noon sun is due south: {d_noon:?}");
        let (_, d_morn) = solar_direction(37.6, 203.0, 8.0);
        assert!(d_morn[0] > 0.5 && d_morn[1] > 0.2, "morning sun in the east: {d_morn:?}");
        let (_, d_eve) = solar_direction(37.6, 203.0, 18.0);
        assert!(d_eve[0] < -0.5 && d_eve[1] > 0.0, "evening sun in the west: {d_eve:?}");
        let (s_night, _) = solar_direction(37.6, 203.0, 0.0);
        assert!(s_night < -0.3, "midnight sun below the horizon");
        // southern hemisphere: the noon sun stands in the north
        let (_, d_s) = solar_direction(-33.9, 203.0, 12.0);
        assert!(d_s[2] < 0.0);
    }
}
