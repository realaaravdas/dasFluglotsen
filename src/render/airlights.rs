//! Night / dusk airfield lighting: runway, approach, PAPI, threshold, stop-bar and apron flood lighting, taxiway guidance
//! signs with real lettering, light pools on the pavement, glare halos, wet-surface reflections, road lamp lines with
//! moving light streams and the rotating airport beacon.  Everything is instanced; positions are generated per frame from
//! the runway / geo tables (cheap arithmetic) or from small per-airport caches.
use super::SceneBatches;
use crate::data::airports::AirportDef;
use crate::data::real::geo::{self, GeoData};
use crate::render::mesh::{inst, make_transform, MeshKind};
use crate::sim::Simulation;
use glam::{Vec2, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

thread_local! {
    static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

/// Call once per frame (top of `build_scene`) so vehicles / aircraft pushed before the airfield pass can add lights.
pub fn begin_frame(sim: &Simulation, night: f32, t: f32) {
    CTX.with(|c| *c.borrow_mut() = Some(Ctx::new(sim, night, t)));
}

/// Core + halo through the per-frame context (for callers outside this module).
pub fn light(b: &mut SceneBatches, p: Vec3, col: [f32; 3], k: f32, size: f32, halo_r: f32, halo_a: f32) {
    with_ctx(|c| {
        let kk = c.k();
        if c.seen(p) {
            lamp(b, c, p, col, k * kk, size, halo_r, halo_a * kk);
        }
    });
}

/// Haze / scatter factor of the current weather (0 clear .. ~1.4 fog).
pub fn haze() -> f32 {
    CTX.with(|x| x.borrow().as_ref().map(|c| c.haze)).unwrap_or(0.0)
}

fn with_ctx<R>(f: impl FnOnce(&mut Ctx) -> R) -> Option<R> {
    let mut c = CTX.with(|x| x.borrow_mut().take())?;
    let r = f(&mut c);
    CTX.with(|x| *x.borrow_mut() = Some(c));
    Some(r)
}

pub const WHITE: [f32; 3] = [1.0, 0.95, 0.84];
pub const LED: [f32; 3] = [0.86, 0.93, 1.0];
pub const YELLOW: [f32; 3] = [1.0, 0.60, 0.05];
pub const RED: [f32; 3] = [1.0, 0.045, 0.02];
pub const GREEN: [f32; 3] = [0.03, 1.0, 0.26];
pub const BLUE: [f32; 3] = [0.06, 0.22, 1.0];
pub const SODIUM: [f32; 3] = [1.0, 0.58, 0.20];

/// Per-frame lighting context.
pub struct Ctx {
    pub cam: Vec3,
    pub look: Vec3,
    pub t: f32,
    /// 0 day .. 1 full dark: how much the airfield lighting is "on" (dusk turns it on early)
    pub on: f32,
    pub wet: f32,
    pub haze: f32,
    pub budget: i32,
}

impl Ctx {
    pub fn new(sim: &Simulation, night: f32, t: f32) -> Self {
        let sun_y = sim.env.sun_dir[1];
        let dusk = ((0.20 - sun_y) / 0.28).clamp(0.0, 1.0);
        let on = night.max(dusk).clamp(0.0, 1.0);
        // blended weather so halos swell / shrink with the transition instead of popping
        let w = &sim.env.wx;
        let rainy = (w.rain + w.storm).min(1.0);
        let cloudy = ((w.cover - 0.30) / 0.34).clamp(0.0, 1.0) * (1.0 - rainy - w.fog - w.snow).max(0.0);
        let wet = rainy.max(w.fog * 0.3);
        let haze = rainy * 0.6 + w.fog * 1.4 + w.snow * 0.9 + cloudy * 0.2;
        Self { cam: crate::render::crew::cam_pos(), look: crate::render::crew::cam_dir(), t, on, wet, haze, budget: 16000 }
    }
    /// Lamp brightness multiplier: bright when dark, a faint glimmer in daylight (lamps are never fully off at dusk).
    #[inline]
    pub fn k(&self) -> f32 {
        0.10 + 0.90 * smooth(0.02, 0.55, self.on)
    }
    #[inline]
    pub fn dist(&self, p: Vec3) -> f32 {
        (p - self.cam).length()
    }
    /// Cheap frustum rejection (view direction known, very generous angle).
    #[inline]
    pub fn seen(&self, p: Vec3) -> bool {
        let v = p - self.cam;
        let d = v.length();
        d < 40.0 || v.dot(self.look) > -0.30 * d
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn stride_for(d: f32) -> usize {
    if d < 650.0 {
        1
    } else if d < 1500.0 {
        2
    } else if d < 3000.0 {
        4
    } else {
        8
    }
}

/// An emissive light point.  While it shines its size never drops below ~1.6 px so far lights stay stable and the bloom
/// pass can turn them into stars instead of aliasing out of existence.  A lamp at its daylight glimmer (k well under 1:
/// runway, taxiway, approach and flood lights by day) is instead a small lit fixture at its true size: a pale lens on a
/// fitting, which from the tower is a speck at most, not a white dot every 60 m along every runway.
pub fn core(b: &mut SceneBatches, c: &mut Ctx, p: Vec3, col: [f32; 3], k: f32, size: f32) {
    if c.budget <= 0 {
        return;
    }
    c.budget -= 1;
    let d = c.dist(p);
    let lit = smooth(0.6, 2.0, k);
    let s = size.max(d * 0.0017 * lit);
    let body = [
        col[0] * 0.30 + 0.20 + (col[0] * 0.70 - 0.20) * lit,
        col[1] * 0.30 + 0.20 + (col[1] * 0.70 - 0.20) * lit,
        col[2] * 0.30 + 0.20 + (col[2] * 0.70 - 0.20) * lit,
    ];
    b.push(MeshKind::Box, inst(make_transform(p, 0.0, 0.0, 0.0, Vec3::splat(s)), body, 1.0, col, k, 0.3, 0.0, 0.0, lit > 0.5), false);
}

/// Soft glare halo (pair of domes drawn with the volumetric-light shading mode so the rim fades out like a gaussian).
pub fn halo(b: &mut SceneBatches, c: &mut Ctx, p: Vec3, col: [f32; 3], radius: f32, strength: f32) {
    if c.budget <= 4 || strength < 0.01 {
        return;
    }
    let d = c.dist(p);
    if p.y < 1.2 && d < 150.0 {
        return; // ground-level fixtures: the HDR core + bloom carry the glare when close (a dome halo would show its rim)
    }
    c.budget -= 2;
    // a real eye/lens spreads a point light into a tight glare, not a big glowing ball: kept ~20 % smaller and fainter than
    // the first pass (the bloom pass adds the soft wide part)
    let r = (radius * 0.8 * (1.0 + c.haze * 0.8)).max(d * 0.0036).min(radius * 4.8 + 3.2);
    // fog / rain scatter makes the glare broader and a touch dimmer
    let a = (strength * 0.85 * (1.0 + 0.3 * c.haze) * smooth(6.0, 70.0, d)).min(1.0);
    for flip in [1.0f32, -1.0] {
        b.push(
            MeshKind::Dome,
            inst(make_transform(p, 0.0, 0.0, 0.0, Vec3::new(r * 2.0, r * 2.0 * flip, r * 2.0)), col, a, col, 2.4, 0.5, 0.0, 7.0, true),
            true,
        );
    }
}

/// Core + halo in one go.
pub fn lamp(b: &mut SceneBatches, c: &mut Ctx, p: Vec3, col: [f32; 3], k: f32, size: f32, halo_r: f32, halo_a: f32) {
    core(b, c, p, col, k, size);
    if halo_r > 0.0 {
        let d = c.dist(p);
        // halos only where the lamp is big enough on screen to matter
        if d < 2600.0 {
            halo(b, c, p, col, halo_r, halo_a);
        }
    }
}

/// Soft pool of light on the pavement: concentric translucent discs approximating a cos^3 falloff.
pub fn pool(b: &mut SceneBatches, c: &mut Ctx, p: Vec3, h: f32, rmax: f32, col: [f32; 3], strength: f32, layers: usize) {
    let n = layers as f32 + 1.0;
    let per = strength / layers as f32;
    for j in 1..=layers {
        let r = (h * (((n / j as f32).powf(2.0 / 3.0) - 1.0).max(0.0)).sqrt() * 1.25).min(rmax);
        if r < 0.5 || c.budget <= 0 {
            continue;
        }
        c.budget -= 1;
        b.push(
            MeshKind::Cylinder,
            inst(make_transform(Vec3::new(p.x, p.y + 0.09, p.z), 0.0, 0.0, 0.0, Vec3::new(r * 2.0, 0.015, r * 2.0)), [0.0; 3], per, col, 0.55, 1.0, 0.0, 0.0, true),
            true,
        );
    }
}

/// Mirror streak of a light on wet pavement: stretches from the lamp foot toward the viewer.
fn wet_streak(b: &mut SceneBatches, c: &mut Ctx, p: Vec3, h: f32, col: [f32; 3], k: f32) {
    if c.wet < 0.15 || c.budget < 3 {
        return;
    }
    let d2 = Vec2::new(c.cam.x - p.x, c.cam.z - p.z);
    let dist = d2.length();
    if dist < 6.0 || dist > 900.0 {
        return;
    }
    let dir = d2 / dist;
    let len = (dist * h / (c.cam.y.max(2.0) + h)).clamp(0.6, 70.0);
    let yaw = dir.x.atan2(-dir.y).to_degrees();
    let w = 0.35 + dist * 0.0016;
    for (f, a) in [(1.0f32, 0.10f32), (0.55, 0.13), (0.22, 0.16)] {
        let l = len * f;
        let m = Vec3::new(p.x + dir.x * l * 0.5, 0.075, p.z + dir.y * l * 0.5);
        c.budget -= 1;
        b.push(
            MeshKind::Box,
            inst(make_transform(m, yaw, 0.0, 0.0, Vec3::new(w, 0.01, l)), [0.0; 3], a * c.wet * smooth(0.0, 0.4, c.on), col, k * 0.5, 1.0, 0.0, 0.0, true),
            true,
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  runways
// ---------------------------------------------------------------------------------------------------------------------
struct Rw {
    ctr: Vec2,
    f: Vec2,
    r: Vec2,
    half: f32,
    hw: f32,
    ils: bool,
    glide: f32,
}

impl Rw {
    fn at(&self, u: f32, v: f32, y: f32) -> Vec3 {
        let p = self.ctr + self.f * u + self.r * v;
        Vec3::new(p.x, y, p.y)
    }
}

fn runway_lights(b: &mut SceneBatches, c: &mut Ctx, rw: &Rw) {
    let cam2 = Vec2::new(c.cam.x, c.cam.z);
    let vu = (cam2 - rw.ctr).dot(rw.f);
    let k = c.k();
    let len = rw.half * 2.0;
    let near_end = |u: f32| -> bool { (u.abs() - rw.half).abs() < 3000.0 };
    let _ = near_end;

    // ---- edge lights: white, amber over the last 610 m as seen by the pilot looking toward that end
    let n_edge = (len / 60.0).ceil().max(2.0) as usize;
    for i in 0..=n_edge {
        let u = -rw.half + len * i as f32 / n_edge as f32;
        for sg in [-1.0f32, 1.0] {
            let p = rw.at(u, sg * (rw.hw + 2.5), 0.32);
            if !c.seen(p) {
                continue;
            }
            let d = c.dist(p);
            if i % stride_for(d) != 0 {
                continue;
            }
            let rem = if vu < u { rw.half - u } else { u + rw.half };
            let col = if rem < 610.0 && rem >= 0.0 { YELLOW } else { WHITE };
            core(b, c, p, col, 5.0 * k, 0.34);
            if d < 900.0 {
                halo(b, c, p, col, 1.7, 0.16 * k);
                wet_streak(b, c, p, 0.4, col, 5.0 * k);
            }
        }
    }

    // ---- centreline lights every 15 m (white -> alternating red/white -> red in the last 300 m, seen from the pilot's side)
    let n_cl = ((len - 60.0) / 15.0) as usize;
    for i in 0..=n_cl {
        let u = -rw.half + 30.0 + i as f32 * 15.0;
        let p = rw.at(u, 0.0, 0.05);
        if !c.seen(p) {
            continue;
        }
        let d = c.dist(p);
        if i % stride_for(d) != 0 {
            continue;
        }
        let rem = if vu < u { rw.half - u } else { u + rw.half };
        let col = if rem < 300.0 {
            RED
        } else if rem < 900.0 {
            if i % 2 == 0 {
                RED
            } else {
                WHITE
            }
        } else {
            WHITE
        };
        core(b, c, p, col, 3.6 * k, 0.24);
        if d < 500.0 {
            wet_streak(b, c, p, 0.2, col, 3.6 * k);
        }
    }

    for s in [-1.0f32, 1.0] {
        // ---- threshold (green outward / red from the runway side) + runway end lights
        let end_u = s * rw.half;
        let outside = (vu - end_u) * s > 0.0;
        let tcol = if outside { GREEN } else { RED };
        let n_t = ((rw.hw * 2.0) / 3.0).round() as i32;
        for i in 0..=n_t {
            let v = -rw.hw + rw.hw * 2.0 * i as f32 / n_t as f32;
            let p = rw.at(end_u + s * 0.6, v, 0.18);
            if c.seen(p) {
                core(b, c, p, tcol, 6.0 * k, 0.3);
            }
        }
        for sg in [-1.0f32, 1.0] {
            for j in 1..=4 {
                let p = rw.at(end_u + s * 0.6, sg * (rw.hw + j as f32 * 3.0), 0.18);
                if c.seen(p) {
                    core(b, c, p, GREEN, 6.0 * k, 0.3);
                }
            }
        }
        let mid = rw.at(end_u + s * 0.6, 0.0, 0.6);
        if c.seen(mid) && c.dist(mid) < 3500.0 {
            halo(b, c, mid, tcol, (rw.hw * 1.5).min(40.0), 0.10 * k);
        }

        // ---- touchdown zone barrettes (3 lights, every 30 m from 90 m to 900 m)
        let tdz_n = if rw.half > 700.0 { 27 } else { 12 };
        for i in 0..tdz_n {
            let u = s * (rw.half - 90.0 - i as f32 * 30.0);
            let pc = rw.at(u, 0.0, 0.05);
            if !c.seen(pc) {
                continue;
            }
            let d = c.dist(pc);
            for sg in [-1.0f32, 1.0] {
                if d < 900.0 {
                    for j in 0..3 {
                        let p = rw.at(u, sg * (4.4 + j as f32 * 1.5), 0.05);
                        core(b, c, p, WHITE, 3.6 * k, 0.22);
                    }
                } else if i % 2 == 0 {
                    core(b, c, rw.at(u, sg * 5.9, 0.05), WHITE, 3.6 * k, 0.7);
                }
            }
        }

        if rw.ils {
            approach_lights(b, c, rw, s, k, outside);
        }
        papi(b, c, rw, s, k);
        // runway end identifier lights (REIL): twin white strobes either side of the threshold
        let strobe = ((c.t * 1.0).fract() < 0.08) as i32 as f32;
        if strobe > 0.0 {
            for sg in [-1.0f32, 1.0] {
                let p = rw.at(end_u - s * 12.0, sg * (rw.hw + 9.0), 0.5);
                if c.seen(p) && !rw.ils {
                    lamp(b, c, p, [1.0, 1.0, 1.0], 12.0, 0.5, 2.5, 0.35);
                }
            }
        }
    }
}

fn approach_lights(b: &mut SceneBatches, c: &mut Ctx, rw: &Rw, s: f32, k: f32, _outside: bool) {
    // ALSF-2: barrettes every 30 m for 720 m, red side rows to 300 m, 300 m & 150 m crossbars, sequenced flashers beyond.
    let tu = s * rw.half;
    let out = s; // outward direction along f
    let rabbit_pos = ((c.t * 2.0).fract() * 16.0) as i32; // 0 = farthest station
    for i in 1..=24i32 {
        let u = tu + out * (i as f32 * 30.0 + 3.0);
        let y = 1.0 + i as f32 * 0.02;
        let pc = rw.at(u, 0.0, y);
        if !c.seen(pc) {
            continue;
        }
        let d = c.dist(pc);
        // centreline barrette: 5 lights across 3 m
        let near = d < 700.0;
        if near {
            for j in -2..=2 {
                core(b, c, rw.at(u, j as f32 * 0.76, y), WHITE, 4.5 * k, 0.28);
            }
        } else {
            core(b, c, pc, WHITE, 4.5 * k, 1.2);
        }
        // red side rows (stations 1..9)
        if i <= 9 {
            for sg in [-1.0f32, 1.0] {
                for j in 0..3 {
                    let p = rw.at(u, sg * (5.0 + j as f32 * 0.76), y);
                    if near || j == 1 {
                        core(b, c, p, RED, 4.5 * k, 0.28);
                    }
                }
            }
        }
        // crossbars
        let bar = i == 10 || i == 5;
        if bar {
            let reach = if i == 10 { 15.0 } else { 9.0 };
            let mut v = 3.0;
            while v <= reach {
                for sg in [-1.0f32, 1.0] {
                    let p = rw.at(u, sg * v, y);
                    if near || (v - 3.0) % 3.0 < 1.0 {
                        core(b, c, p, WHITE, 4.5 * k, 0.28);
                    }
                }
                v += 1.5;
            }
        }
        // sequenced flashers (stations 11..24): the "rabbit" runs toward the threshold twice a second
        if i >= 11 {
            let seq = 24 - i; // 0 for the outermost
            let diff = rabbit_pos - seq * 16 / 14;
            let hot = diff == 0;
            let trail = diff == 1 || diff == 2;
            let kk = if hot { 24.0 } else if trail { 4.0 } else { 0.0 };
            if kk > 0.0 {
                let p = rw.at(u, 0.0, y + 0.3);
                lamp(b, c, p, [0.95, 0.97, 1.0], kk * k, 0.5, 7.0, if hot { 0.7 } else { 0.18 } * k);
            }
        }
        // steady glow of the whole approach system
        if i % 3 == 0 && d < 3000.0 {
            halo(b, c, pc, WHITE, 3.0, 0.07 * k);
        }
    }
    // terminating bar (red wing row at 30 m handled by side rows); green wing bars are in the threshold code
}

fn papi(b: &mut SceneBatches, c: &mut Ctx, rw: &Rw, s: f32, k: f32) {
    // pilot lands toward -s*f; PAPI on the left, 300 m past the threshold
    let d = -rw.f * s;
    let left = Vec2::new(d.y, -d.x);
    let base = rw.ctr + rw.f * (s * (rw.half - 300.0)) + left * (rw.hw + 16.0);
    let cam2 = Vec2::new(c.cam.x, c.cam.z);
    let rel = cam2 - base;
    let dd = rel.dot(-d); // distance in front of the PAPI along the approach path
    let lat = rel.dot(left);
    let in_cone = dd > 60.0 && (lat.abs() / dd) < 0.42;
    let angle = (c.cam.y - 0.8).atan2(dd.max(1.0)).to_degrees();
    let g = rw.glide;
    let trans = [g - 0.5, g - 0.17, g + 0.17, g + 0.5];
    for u in 0..4 {
        let p2 = base + left * (9.0 * u as f32);
        let p = Vec3::new(p2.x, 0.55, p2.y);
        if !c.seen(p) {
            continue;
        }
        // housing
        b.push(
            MeshKind::Box,
            inst(make_transform(p - Vec3::Y * 0.2, 0.0, 0.0, 0.0, Vec3::new(1.0, 0.7, 1.2)), [0.55, 0.57, 0.6], 1.0, [0.0; 3], 0.0, 0.5, 0.2, 0.0, false),
            false,
        );
        // inner unit is the lowest transition (nearest the runway)
        let white = angle > trans[3 - u];
        let col = if white { [1.0, 0.97, 0.9] } else { RED };
        let vis = if in_cone { 1.0 } else { 0.12 };
        lamp(b, c, p + Vec3::Y * 0.15, col, 9.0 * k * vis, 0.45, 2.4, 0.30 * k * vis);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  signs with lettering
// ---------------------------------------------------------------------------------------------------------------------
pub(crate) fn glyph(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        _ => [0; 7],
    }
}

/// Lettering on a sign face. `origin` is the face centre, `right` the viewer's right (unit, xz), `yaw` the box yaw.
fn lettering(b: &mut SceneBatches, c: &mut Ctx, text: &str, origin: Vec3, right: Vec2, yaw: f32, face_normal: Vec2, height: f32, col: [f32; 3], emis: f32) {
    let px = height / 7.0;
    let n = text.chars().count() as f32;
    let width = (n * 6.0 - 1.0) * px;
    let mut cx = -width * 0.5;
    for ch in text.chars() {
        let rows = glyph(ch);
        for (ry, bits) in rows.iter().enumerate() {
            let mut x = 0;
            while x < 5 {
                if bits & (1 << (4 - x)) != 0 {
                    let mut e = x;
                    while e + 1 < 5 && bits & (1 << (4 - (e + 1))) != 0 {
                        e += 1;
                    }
                    let w = (e - x + 1) as f32 * px;
                    let lx = cx + (x as f32) * px + w * 0.5;
                    let ly = height * 0.5 - (ry as f32 + 0.5) * px;
                    let p = origin + Vec3::new(right.x * lx + face_normal.x * 0.03, ly, right.y * lx + face_normal.y * 0.03);
                    if c.budget > 0 {
                        c.budget -= 1;
                        b.push(
                            MeshKind::Box,
                            inst(make_transform(p, yaw, 0.0, 0.0, Vec3::new(w, px * 1.02, 0.035)), col, 1.0, col, emis, 0.4, 0.0, 0.0, emis > 0.0),
                            false,
                        );
                    }
                    x = e + 1;
                } else {
                    x += 1;
                }
            }
        }
        cx += 6.0 * px;
    }
}

struct Sign {
    pos: Vec2,
    /// travel direction of the pilot who reads it
    d: Vec2,
    text: String,
    kind: u8, // 0 location (yellow on black), 1 mandatory (white on red), 2 direction (black on yellow)
}

fn sign_face(b: &mut SceneBatches, c: &mut Ctx, s: &Sign, k: f32) {
    let p0 = Vec3::new(s.pos.x, 0.0, s.pos.y);
    if !c.seen(p0) {
        return;
    }
    let dist = c.dist(p0);
    if dist > 1800.0 {
        return;
    }
    let right = Vec2::new(-s.d.y, s.d.x);
    let yaw = s.d.x.atan2(-s.d.y).to_degrees();
    let n = s.text.chars().count() as f32;
    let h = 0.62;
    let w = (n * 6.0 * h / 7.0 + 0.5).max(1.5);
    let (face, txt, emis, face_k) = match s.kind {
        0 => ([0.02, 0.02, 0.02], YELLOW, 2.4 * k, 0.0),
        1 => ([0.9, 0.04, 0.03], [1.0, 1.0, 1.0], 2.2 * k, 1.1 * k),
        _ => ([0.98, 0.72, 0.03], [0.02, 0.02, 0.02], 0.0, 1.5 * k),
    };
    let centre = Vec3::new(s.pos.x, 0.95 + 0.3, s.pos.y);
    // body (sign cabinet) and posts
    b.push(MeshKind::Box, inst(make_transform(centre, yaw, 0.0, 0.0, Vec3::new(w + 0.12, h + 0.35, 0.12)), [0.05, 0.05, 0.06], 1.0, [0.0; 3], 0.0, 0.6, 0.2, 0.0, false), false);
    for sg in [-1.0f32, 1.0] {
        let pp = s.pos + right * (sg * (w * 0.4));
        b.push(MeshKind::Cylinder, inst(make_transform(Vec3::new(pp.x, 0.5, pp.y), 0.0, 0.0, 0.0, Vec3::new(0.08, 1.0, 0.08)), [0.5, 0.5, 0.52], 1.0, [0.0; 3], 0.0, 0.5, 0.6, 0.0, false), false);
    }
    // lit face (translucent look through emission)
    let fp = centre + Vec3::new(-s.d.x * 0.07, 0.0, -s.d.y * 0.07);
    b.push(MeshKind::Box, inst(make_transform(fp, yaw, 0.0, 0.0, Vec3::new(w, h + 0.2, 0.03)), face, 1.0, face, face_k, 0.5, 0.0, 0.0, true), false);
    if dist < 200.0 {
        lettering(b, c, &s.text, fp, right, yaw, -s.d * 1.0, h, txt, emis);
    } else {
        // distant: an average-brightness text bar
        let bar = [txt[0] * 0.6 + face[0] * 0.4, txt[1] * 0.6 + face[1] * 0.4, txt[2] * 0.6 + face[2] * 0.4];
        b.push(MeshKind::Box, inst(make_transform(fp + Vec3::new(-s.d.x * 0.02, 0.0, -s.d.y * 0.02), yaw, 0.0, 0.0, Vec3::new(w * 0.7, h * 0.5, 0.03)), bar, 1.0, bar, emis.max(0.5) * 0.7, 0.5, 0.0, 0.0, true), false);
    }
    if dist < 400.0 {
        // glow of the lit panel on the ground / air
        halo(b, c, centre - Vec3::new(s.d.x, 0.0, s.d.y) * 0.5, face, 2.0, 0.05 * k);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  per-airport caches
// ---------------------------------------------------------------------------------------------------------------------
struct Cache {
    masts: Vec<(Vec3, f32, u8)>, // position, height, kind (0 high mast, 1 lot light)
    signs: Vec<Sign>,
    holds: Vec<(Vec2, Vec2, f32)>, // position, direction toward the runway, taxiway width
    lamps: Vec<Vec3>,
    socks: Vec<Vec3>,
}

fn dist_seg(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_squared().max(1e-6);
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn pip(poly: &[[f32; 2]], p: Vec2) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (pi, pj) = (poly[i], poly[j]);
        if (pi[1] > p.y) != (pj[1] > p.y) && p.x < (pj[0] - pi[0]) * (p.y - pi[1]) / (pj[1] - pi[1] + 1e-9) + pi[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn poly_edge_dist(poly: &[[f32; 2]], p: Vec2) -> f32 {
    let n = poly.len();
    let mut m = f32::MAX;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        m = m.min(dist_seg(p, Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1])));
    }
    m
}

fn build_cache(ap: &AirportDef, g: &GeoData) -> Cache {
    use geo::*;
    let mut taxi: Vec<(Vec2, Vec2)> = Vec::new();
    let mut run: Vec<(Vec2, Vec2)> = Vec::new();
    for l in &g.lines {
        let tgt = match l.kind {
            L_TAXIWAY | L_TAXILANE | L_SERVICE => &mut taxi,
            L_RUNWAY => &mut run,
            _ => continue,
        };
        for w in l.pts.windows(2) {
            tgt.push((Vec2::new(w[0][0], w[0][1]), Vec2::new(w[1][0], w[1][1])));
        }
    }
    let stands: Vec<Vec2> = ap.gate_nodes().map(|n| Vec2::new(n.pos[0], n.pos[1])).collect();
    let solid: Vec<&Vec<[f32; 2]>> = g.polys.iter().filter(|p| matches!(p.kind, P_TERMINAL | P_BUILDING | P_HANGAR) && p.pts.len() >= 3).map(|p| &p.pts).collect();
    let mut masts: Vec<(Vec3, f32, u8)> = Vec::new();
    for poly in g.polys.iter().filter(|p| (p.kind == P_APRON || p.kind == P_PARKING) && p.pts.len() >= 3) {
        let lot = poly.kind == P_PARKING;
        let step = if lot { 38.0 } else { 82.0 };
        let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for q in &poly.pts {
            x0 = x0.min(q[0]);
            x1 = x1.max(q[0]);
            z0 = z0.min(q[1]);
            z1 = z1.max(q[1]);
        }
        if (x1 - x0) * (z1 - z0) < 2500.0 || x1 - x0 > 6000.0 {
            continue;
        }
        let mut x = x0 + step * 0.5;
        while x < x1 {
            let mut z = z0 + step * 0.5;
            while z < z1 {
                let p = Vec2::new(x, z);
                z += step;
                if !pip(&poly.pts, p) || poly_edge_dist(&poly.pts, p) < 6.0 {
                    continue;
                }
                if p.length() > 3600.0 {
                    continue;
                }
                if !lot {
                    if taxi.iter().any(|(a, b)| dist_seg(p, *a, *b) < 30.0) || run.iter().any(|(a, b)| dist_seg(p, *a, *b) < 90.0) {
                        continue;
                    }
                    if stands.iter().any(|s| s.distance(p) < 42.0) {
                        continue;
                    }
                }
                if solid.iter().any(|q| pip(q, p) || poly_edge_dist(q, p) < 9.0) {
                    continue;
                }
                masts.push((Vec3::new(x, 0.0, p.y), if lot { 9.0 } else { 24.0 }, lot as u8));
            }
            x += step;
        }
        let _ = z1;
    }
    // keep the nearest ones to the field centre so the budget goes where the player looks
    masts.sort_by(|a, b| (a.0.x.hypot(a.0.z)).partial_cmp(&b.0.x.hypot(b.0.z)).unwrap_or(std::cmp::Ordering::Equal));
    masts.truncate(260);

    // ---- hold-short points, signs
    let mut signs: Vec<Sign> = Vec::new();
    let mut holds: Vec<(Vec2, Vec2, f32)> = Vec::new();
    // taxiway names by nearest named edge
    let node = |id: &str| ap.taxi_nodes.iter().find(|n| n.id == id).map(|n| Vec2::new(n.pos[0], n.pos[1]));
    let named: Vec<(Vec2, Vec2, &str)> = ap
        .taxi_edges
        .iter()
        .filter(|e| e.taxiway != "T" && !e.taxiway.chars().next().map(|ch| ch.is_ascii_digit()).unwrap_or(true))
        .filter_map(|e| Some((node(e.from)?, node(e.to)?, e.taxiway)))
        .collect();
    for pt in g.points.iter().filter(|p| p.kind == PT_HOLD) {
        let p = Vec2::new(pt.x, pt.z);
        if p.length() > 3800.0 {
            continue;
        }
        // taxi segment direction
        let mut best: Option<(f32, Vec2, f32)> = None;
        for l in g.lines.iter().filter(|l| l.kind == L_TAXIWAY || l.kind == L_TAXILANE) {
            for w in l.pts.windows(2) {
                let (a, bb) = (Vec2::new(w[0][0], w[0][1]), Vec2::new(w[1][0], w[1][1]));
                let dd = dist_seg(p, a, bb);
                if best.map(|b| dd < b.0).unwrap_or(true) {
                    best = Some((dd, (bb - a).normalize_or_zero(), l.width));
                }
            }
        }
        let Some((dd, dir, width)) = best else { continue };
        if dd > 25.0 || dir == Vec2::ZERO {
            continue;
        }
        // nearest runway centre line
        let mut rbest: Option<(f32, usize, Vec2)> = None;
        for (i, rw) in ap.runways.iter().enumerate() {
            let h = rw.heading_deg.to_radians();
            let f = Vec2::new(h.sin(), -h.cos());
            let c0 = Vec2::new(rw.center[0], rw.center[1]);
            let (a, bb) = (c0 - f * rw.length_m * 0.5, c0 + f * rw.length_m * 0.5);
            let dd = dist_seg(p, a, bb);
            if rbest.map(|b| dd < b.0).unwrap_or(true) {
                let t = ((p - a).dot(bb - a) / (bb - a).length_squared()).clamp(0.0, 1.0);
                rbest = Some((dd, i, a + (bb - a) * t));
            }
        }
        let Some((rd, ri, rpt)) = rbest else { continue };
        if rd > 140.0 {
            continue;
        }
        let toward = (rpt - p).normalize_or_zero();
        let d = if dir.dot(toward) >= 0.0 { dir } else { -dir };
        let w = width.clamp(14.0, 40.0);
        holds.push((p, d, w));
        let right = Vec2::new(-d.y, d.x);
        let rname = ap.runways[ri].name.replace('/', "-");
        // taxiway name from the nearest named edge
        let tw = named
            .iter()
            .map(|(a, bb, n)| (dist_seg(p, *a, *bb), *n))
            .filter(|(dd, _)| *dd < 45.0)
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(_, n)| n.to_string());
        for sg in [-1.0f32, 1.0] {
            let lat = right * (sg * (w * 0.5 + 6.5));
            signs.push(Sign { pos: p - d * 1.5 + lat, d, text: rname.clone(), kind: 1 });
        }
        if let Some(n) = tw {
            let lat = right * (-(w * 0.5 + 6.5));
            signs.push(Sign { pos: p - d * 1.5 + lat - d * 4.5, d, text: n, kind: 0 });
        }
    }
    // direction signs at taxiway junctions
    {
        let mut deg: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in ap.taxi_edges.iter() {
            deg.entry(e.from).or_default().push(e.taxiway);
            deg.entry(e.to).or_default().push(e.taxiway);
        }
        let mut count = 0;
        for n in ap.taxi_nodes.iter() {
            if count > 70 || !matches!(n.kind, crate::data::airports::TaxiNodeKind::Taxi) {
                continue;
            }
            let Some(v) = deg.get(n.id) else { continue };
            let mut names: Vec<&str> = v.iter().copied().filter(|t| *t != "T" && !t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)).collect();
            names.sort();
            names.dedup();
            if names.len() < 2 {
                continue;
            }
            let p = Vec2::new(n.pos[0], n.pos[1]);
            if p.length() > 2600.0 {
                continue;
            }
            // direction along the taxi segment nearest to the node
            let mut best: Option<(f32, Vec2, f32)> = None;
            for (a, bb) in &taxi {
                let dd = dist_seg(p, *a, *bb);
                if best.map(|q| dd < q.0).unwrap_or(true) {
                    best = Some((dd, (*bb - *a).normalize_or_zero(), 0.0));
                }
            }
            let Some((dd, dir, _)) = best else { continue };
            if dd > 6.0 || dir == Vec2::ZERO {
                continue;
            }
            if solid.iter().any(|q| pip(q, p)) {
                continue;
            }
            let right = Vec2::new(-dir.y, dir.x);
            let text = format!("{}>{}", names[0], names[1]);
            signs.push(Sign { pos: p + right * 19.0, d: dir, text, kind: 2 });
            count += 1;
        }
    }
    signs.truncate(220);

    let lamps: Vec<Vec3> = g.points.iter().filter(|p| p.kind == PT_LAMP).take(2600).map(|p| Vec3::new(p.x, 7.4, p.z)).collect();
    let socks: Vec<Vec3> = g.points.iter().filter(|p| p.kind == PT_WINDSOCK).map(|p| Vec3::new(p.x, 9.6, p.z)).collect();
    Cache { masts, signs, holds, lamps, socks }
}

fn cache_for(ap: &AirportDef) -> Arc<Cache> {
    static C: OnceLock<Mutex<HashMap<String, Arc<Cache>>>> = OnceLock::new();
    let m = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = m.lock().unwrap().get(ap.icao) {
        return v.clone();
    }
    let cache = match geo::load_geo(ap.icao) {
        Some(g) => build_cache(ap, &g),
        None => Cache { masts: Vec::new(), signs: Vec::new(), holds: Vec::new(), lamps: Vec::new(), socks: Vec::new() },
    };
    let a = Arc::new(cache);
    m.lock().unwrap().insert(ap.icao.to_string(), a.clone());
    a
}

// ---------------------------------------------------------------------------------------------------------------------
//  entry point
// ---------------------------------------------------------------------------------------------------------------------
pub fn push_airfield_lights(b: &mut SceneBatches, sim: &Simulation, night: f32, time_s: f32) {
    let ap = sim.current_airport();
    let mut c = CTX.with(|x| x.borrow_mut().take()).unwrap_or_else(|| Ctx::new(sim, night, time_s));
    let k = c.k();
    let on_s = smooth(0.03, 0.5, c.on);

    for rw in ap.runways {
        let h = rw.heading_deg.to_radians();
        let f = Vec2::new(h.sin(), -h.cos());
        let r = Vec2::new(h.cos(), h.sin());
        let r = Rw {
            ctr: Vec2::new(rw.center[0], rw.center[1]),
            f,
            r,
            half: rw.length_m * 0.5,
            hw: rw.width_m * 0.5,
            ils: rw.has_ils || rw.length_m > 2400.0,
            glide: if rw.steep_approach_deg > 0.5 { rw.steep_approach_deg } else { 3.0 },
        };
        runway_lights(b, &mut c, &r);
    }

    let cache = cache_for(ap);

    // ---- apron / car-park flood masts with light pools
    for (p, hgt, kind) in cache.masts.iter() {
        let top = Vec3::new(p.x, *hgt, p.z);
        if !c.seen(top) {
            continue;
        }
        let d = c.dist(top);
        if d > 3200.0 {
            continue;
        }
        let col = if *kind == 0 { [1.0, 0.93, 0.80] } else { SODIUM };
        // pole + head (hardware is also visible by day)
        if d < 1400.0 {
            b.push(MeshKind::Cylinder, inst(make_transform(Vec3::new(p.x, hgt * 0.5, p.z), 0.0, 0.0, 0.0, Vec3::new(0.55, *hgt, 0.55)), [0.46, 0.48, 0.52], 1.0, [0.0; 3], 0.0, 0.45, 0.7, 0.0, false), false);
            b.push(MeshKind::Box, inst(make_transform(top + Vec3::Y * 0.3, 0.0, 0.0, 0.0, Vec3::new(3.4, 0.3, 3.4)), [0.2, 0.2, 0.22], 1.0, [0.0; 3], 0.0, 0.5, 0.4, 0.0, false), false);
        }
        if *kind == 0 {
            let n = if d < 500.0 { 6 } else { 1 };
            for i in 0..n {
                let a = i as f32 * std::f32::consts::TAU / n as f32;
                let q = top + Vec3::new(a.cos() * 1.2, 0.0, a.sin() * 1.2);
                core(b, &mut c, q, col, 7.0 * k, 0.55);
            }
        } else {
            core(b, &mut c, top + Vec3::new(0.0, 0.1, 0.0), col, 6.0 * k, 0.6);
        }
        if d < 2600.0 {
            halo(b, &mut c, top, col, if *kind == 0 { 7.0 } else { 3.2 }, 0.42 * k);
        }
        if d < 1100.0 && c.on > 0.03 {
            let rmax = if *kind == 0 { 62.0 } else { 26.0 };
            pool(b, &mut c, Vec3::new(p.x, 0.0, p.z), *hgt, rmax, col, 0.20 * on_s, if d < 450.0 { 14 } else { 8 });
            wet_streak(b, &mut c, top - Vec3::Y * 0.5, *hgt * 0.6, col, 6.0 * k);
        }
    }

    // ---- road / car-park lamps from baked data: glow + pools near the camera
    if c.on > 0.02 {
        for (i, p) in cache.lamps.iter().enumerate() {
            if !c.seen(*p) {
                continue;
            }
            let d = c.dist(*p);
            if d > 1800.0 || i % stride_for(d * 0.6) != 0 {
                continue;
            }
            let col = if i % 5 == 0 { LED } else { SODIUM };
            if d < 700.0 {
                halo(b, &mut c, *p, col, 2.4, 0.26 * k);
            }
            if d < 260.0 {
                pool(b, &mut c, Vec3::new(p.x, 0.0, p.z), 7.4, 15.0, col, 0.16 * on_s, 4);
            }
            core(b, &mut c, *p, col, 5.0 * k, 0.5);
        }
    }

    // ---- illuminated windsocks: a floodlight ring on the pole top washing the orange cone
    for p in cache.socks.iter() {
        if c.seen(*p) && c.dist(*p) < 3000.0 {
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::TAU / 3.0;
                core(b, &mut c, *p + Vec3::new(a.cos() * 0.5, 0.0, a.sin() * 0.5), WHITE, 6.0 * k, 0.3);
            }
            halo(b, &mut c, *p, [1.0, 0.8, 0.5], 3.4, 0.3 * k);
            pool(b, &mut c, Vec3::new(p.x, 0.0, p.z), 9.0, 9.0, [1.0, 0.82, 0.55], 0.12 * on_s, 3);
        }
    }

    // ---- stop bars + wig-wag guard lights at runway holds, taxiway guidance signs
    for (p, d, w) in cache.holds.iter() {
        let p3 = Vec3::new(p.x, 0.1, p.y);
        if !c.seen(p3) || c.dist(p3) > 2200.0 {
            continue;
        }
        let right = Vec2::new(-d.y, d.x);
        let n = (w / 1.9) as i32;
        let near = c.dist(p3) < 700.0;
        for i in 0..=n {
            if !near && i % 3 != 0 {
                continue;
            }
            let o = -w * 0.5 + w * i as f32 / n as f32;
            let q = *p + right * o + *d * 0.8;
            core(b, &mut c, Vec3::new(q.x, 0.1, q.y), RED, 7.0 * k, 0.26);
        }
        // wig-wag
        let ph = (c.t * 0.9).fract() < 0.5;
        for (sg, on) in [(-1.0f32, ph), (1.0, !ph)] {
            let q = *p - *d * 1.0 + right * (sg * (w * 0.5 + 5.0));
            lamp(b, &mut c, Vec3::new(q.x, 0.9, q.y), YELLOW, if on { 8.0 * k } else { 0.4 }, 0.45, 2.0, if on { 0.3 * k } else { 0.0 });
        }
    }
    for s in cache.signs.iter() {
        sign_face(b, &mut c, s, k);
    }

    // ---- rotating airport beacon on the tower (white / green alternating, 12 rpm)
    if let Some(tw) = ap.towers.first() {
        let top = Vec3::new(tw.pos[0], tw.cab_height_m + 9.0, tw.pos[2]);
        let rev = (c.t / 5.0).fract();
        let flash = |centre: f32| -> f32 {
            let d = ((rev - centre + 0.5).rem_euclid(1.0) - 0.5).abs();
            (1.0 - d / 0.035).clamp(0.0, 1.0)
        };
        let wf = flash(0.0).max(flash(0.5) * 0.0);
        let gf = flash(0.5);
        let beacon_on = smooth(0.02, 0.5, c.on);
        if wf > 0.01 {
            lamp(b, &mut c, top, [1.0, 1.0, 0.96], 14.0 * wf * beacon_on, 0.8, 9.0, 0.7 * wf * beacon_on);
        }
        if gf > 0.01 {
            lamp(b, &mut c, top, GREEN, 14.0 * gf * beacon_on, 0.8, 9.0, 0.7 * gf * beacon_on);
        }
        core(b, &mut c, top, [0.3, 0.3, 0.3], 0.4, 0.5);
    }

    road_lights(b, &mut c, ap);
    city_lights(b, &mut c, ap);
    CTX.with(|x| *x.borrow_mut() = Some(c));
}

// ---------------------------------------------------------------------------------------------------------------------
//  roads: street lamps + moving headlight / taillight streams
// ---------------------------------------------------------------------------------------------------------------------
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn road_at(rd: &crate::render::geomesh::RoadPath, s: f32) -> (Vec3, Vec2) {
    let i = match rd.cum.binary_search_by(|c| c.partial_cmp(&s).unwrap_or(std::cmp::Ordering::Equal)) {
        Ok(i) => i.min(rd.pts.len() - 2),
        Err(i) => i.saturating_sub(1).min(rd.pts.len() - 2),
    };
    let (a, b) = (rd.pts[i], rd.pts[i + 1]);
    let t = ((s - rd.cum[i]) / (rd.cum[i + 1] - rd.cum[i]).max(1e-3)).clamp(0.0, 1.0);
    let d = Vec2::new(b[0] - a[0], b[2] - a[2]).normalize_or_zero();
    (Vec3::new(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t), d)
}

fn road_lights(b: &mut SceneBatches, c: &mut Ctx, ap: &AirportDef) {
    let roads = crate::render::geomesh::road_paths(ap.icao, ap.elevation_ft);
    let left_hand = ap.icao.starts_with("EG") || ap.icao.starts_with("VI") || ap.icao.starts_with("VA") || ap.icao.starts_with("VH");
    let k = c.k();
    let mut lamp_budget = 2000i32;
    let mut car_budget = 2600i32;
    for (ri, rd) in roads.iter().enumerate() {
        if rd.pts.len() < 2 {
            continue;
        }
        let step = (rd.pts.len() / 6).max(1);
        let dmin = rd.pts.iter().step_by(step).map(|p| c.dist(Vec3::new(p[0], p[1], p[2]))).fold(f32::MAX, f32::min);
        if dmin > 4200.0 {
            continue;
        }
        // street lamps along major roads
        if rd.major && c.on > 0.02 && lamp_budget > 0 {
            let spacing = 46.0;
            let n = (rd.total / spacing) as usize;
            for i in 0..n {
                let (p, d) = road_at(rd, i as f32 * spacing + 6.0);
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let off = Vec2::new(-d.y, d.x) * (side * (rd.width * 0.5 + 1.2));
                let q = Vec3::new(p.x + off.x, p.y + 8.6, p.z + off.y);
                if !c.seen(q) {
                    continue;
                }
                let dist = c.dist(q);
                if dist > 3800.0 || i % stride_for(dist * 0.7) != 0 {
                    continue;
                }
                lamp_budget -= 1;
                let col = if (hash(ri as u32 * 31 + i as u32) % 7) == 0 { LED } else { SODIUM };
                core(b, c, q, col, 4.2 * k, 0.5);
                if dist < 650.0 {
                    halo(b, c, q, col, 2.8, 0.22 * k);
                }
                if dist < 120.0 {
                    pool(b, c, Vec3::new(p.x, p.y - 0.1, p.z), 8.6, 16.0, col, 0.15 * smooth(0.03, 0.5, c.on), 4);
                }
            }
        }
        // moving car light streams, white heads in one lane, red tails in the other
        if car_budget > 0 {
            let spacing = if rd.major { 36.0 } else { 95.0 };
            let n = ((rd.total / spacing) as usize).clamp(1, 80);
            for k_i in 0..n {
                let h = hash(ri as u32 * 977 + k_i as u32 * 131 + 17);
                let dir = if k_i % 2 == 0 { 1.0f32 } else { -1.0 };
                let speed = if rd.major { 10.0 + (h % 600) as f32 / 100.0 } else { 5.0 + (h % 350) as f32 / 100.0 };
                let base = (k_i as f32 + 0.5) * spacing + ((h >> 8) % 1000) as f32 / 1000.0 * spacing * 0.6;
                let s = (base + dir * speed * c.t).rem_euclid(rd.total);
                let (p, d) = road_at(rd, s);
                let fwd = d * dir;
                let side = if left_hand { -1.0 } else { 1.0 };
                let right = Vec2::new(-fwd.y, fwd.x);
                let lane = right * (-side * rd.width * 0.25);
                let q = Vec3::new(p.x + lane.x, p.y + 0.7, p.z + lane.y);
                if !c.seen(q) {
                    continue;
                }
                let dist = c.dist(q);
                if dist < 70.0 || dist > 4200.0 {
                    continue;
                }
                // headlights seen only when the car drives toward the camera, tail lights when it drives away
                let to_cam = Vec2::new(c.cam.x - q.x, c.cam.z - q.z).normalize_or_zero();
                let facing = fwd.dot(to_cam);
                car_budget -= 1;
                if facing > 0.15 {
                    core(b, c, q, [1.0, 0.96, 0.85], 5.0 * k * (0.5 + facing * 0.5), 0.9);
                    if dist < 900.0 {
                        halo(b, c, q, [1.0, 0.95, 0.8], 2.0, 0.25 * k);
                    }
                } else if facing < -0.15 {
                    core(b, c, q, RED, 3.2 * k, 0.7);
                } else {
                    core(b, c, q, [1.0, 0.6, 0.2], 1.5 * k, 0.5);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  vehicles & aircraft lighting, called from scene.rs
// ---------------------------------------------------------------------------------------------------------------------
/// Head / tail lights, rotating beacons and emergency bars with glare for a ground vehicle.
#[allow(clippy::too_many_arguments)]
pub fn vehicle_lights(
    b: &mut SceneBatches,
    pos: Vec3,
    heading_deg: f32,
    half_w: f32,
    half_l: f32,
    roof_h: f32,
    moving: bool,
    emergency: bool,
    beacon: bool,
    id: u32,
    tail_only: bool,
) {
    with_ctx(|c| {
        let d = c.dist(pos);
        if d > 1800.0 || !c.seen(pos) {
            return;
        }
        let rad = heading_deg.to_radians();
        let f = Vec2::new(rad.sin(), -rad.cos());
        let r = Vec2::new(rad.cos(), rad.sin());
        let k = c.k();
        let lights_on = c.on > 0.08 || moving;
        let at = |fl: f32, rl: f32, y: f32| Vec3::new(pos.x + f.x * fl + r.x * rl, pos.y + y, pos.z + f.y * fl + r.y * rl);
        if lights_on {
            let hk = if moving { 1.0 } else { 0.25 };
            for sg in [-1.0f32, 1.0] {
                if !tail_only {
                    let hp = at(half_l, sg * half_w * 0.68, 0.78);
                    lamp(b, c, hp, [1.0, 0.97, 0.88], 6.0 * k * hk, 0.28, 1.5, 0.30 * k * hk);
                }
                let tp = at(-half_l, sg * half_w * 0.72, 0.85);
                lamp(b, c, tp, RED, 3.4 * k * if moving { 1.0 } else { 0.6 }, 0.22, 0.9, 0.2 * k);
            }
            if moving && !tail_only && d < 380.0 && c.on > 0.05 {
                // headlight pool on the pavement ahead
                let p = at(half_l + 9.0, 0.0, 0.0);
                for (sc, a) in [(1.0f32, 0.05f32), (0.66, 0.06), (0.36, 0.07)] {
                    c.budget -= 1;
                    b.push(
                        MeshKind::Cylinder,
                        inst(make_transform(Vec3::new(p.x, pos.y + 0.1, p.z), heading_deg, 0.0, 0.0, Vec3::new(half_w * 3.2 * sc + 2.0, 0.015, 22.0 * sc + 3.0)), [0.0; 3], a * smooth(0.05, 0.4, c.on), [1.0, 0.95, 0.82], 0.8, 1.0, 0.0, 0.0, true),
                        true,
                    );
                }
            }
        }
        if beacon {
            let (col, flashing): ([f32; 3], bool) = if emergency {
                let ph = ((c.t * 3.2 + id as f32 * 0.31).fract() * 4.0) as i32;
                (if ph % 2 == 0 { [1.0, 0.04, 0.03] } else { [0.15, 0.3, 1.0] }, ph != 1 && ph != 3 || (c.t * 12.0 + id as f32).sin() > 0.0)
            } else {
                (SODIUM, (c.t * 2.4 + id as f32 * 0.37).fract() < 0.42)
            };
            let top = at(0.0, 0.0, roof_h + 0.25);
            if flashing {
                lamp(b, c, top, col, 10.0, 0.45, 3.2, 0.55);
                if d < 320.0 {
                    // coloured wash on the surrounding pavement
                    c.budget -= 1;
                    b.push(
                        MeshKind::Cylinder,
                        inst(make_transform(Vec3::new(pos.x, pos.y + 0.1, pos.z), 0.0, 0.0, 0.0, Vec3::new(14.0, 0.015, 14.0)), [0.0; 3], 0.10, col, 0.9, 1.0, 0.0, 0.0, true),
                        true,
                    );
                }
            } else {
                core(b, c, top, [col[0] * 0.3, col[1] * 0.3, col[2] * 0.3], 0.8, 0.4);
            }
        }
    });
}

/// Full external lighting rig of an airliner: nav lights (red/green/white), double-flash white strobes, red anti-collision
/// beacons, landing / taxi lights with their pool on the pavement.
#[allow(clippy::too_many_arguments)]
pub fn aircraft_lights(
    b: &mut SceneBatches,
    ac: &crate::sim::aircraft::Aircraft,
    meta: Option<&crate::render::models::ModelMeta>,
    xf: glam::Mat4,
    root: Vec3,
    len: f32,
    span: f32,
    diam: f32,
) {
    with_ctx(|c| {
        let d = c.dist(root);
        if d > 6000.0 {
            return;
        }
        let rad = ac.heading_deg.to_radians();
        let f = Vec3::new(rad.sin(), 0.0, -rad.cos());
        let r = Vec3::new(rad.cos(), 0.0, rad.sin());
        let k = c.k();
        let powered = !matches!(ac.phase, crate::sim::aircraft::FlightPhase::AtGateTurnaround) || ac.beacon_flash > 0.0;
        let tip = |side: f32| match meta {
            Some(m) => xf.transform_point3(Vec3::new(m.tip[0] * side, m.tip[1], m.tip[2])),
            None => root + r * (span * 0.5 * side) - f * (len * 0.11) + Vec3::Y * (diam * 0.25),
        };
        let tail = match meta {
            Some(m) => xf.transform_point3(Vec3::from(m.tail)),
            None => root - f * (len * 0.5) + Vec3::Y * (diam * 0.7),
        };
        let rolling = ac.pos[1] > 1.0 || ac.speed_kts > 30.0;
        // nav lights are steady
        if powered {
            for (side, col) in [(-1.0f32, RED), (1.0, GREEN)] {
                let t = tip(side);
                lamp(b, c, t, col, (2.6 + 1.6 * c.on) * if d < 300.0 { 1.0 } else { 1.4 }, 0.3, 0.7, 0.2 * k.max(0.15));
            }
            lamp(b, c, tail + Vec3::Y * 0.2, [1.0, 0.97, 0.9], 3.0, 0.25, 0.6, 0.16 * k.max(0.15));
        }
        // strobes: double flash every 1.24 s, wingtips + tail
        if rolling {
            let ph = (c.t / 1.24 + ac.id as f32 * 0.371).fract();
            let on = ph < 0.035 || (0.115..0.15).contains(&ph);
            if on {
                for side in [-1.0f32, 1.0] {
                    let t = tip(side) + Vec3::Y * 0.2;
                    lamp(b, c, t, [1.0, 1.0, 1.0], 30.0, 0.4, 2.6, 0.55 * k.max(0.25));
                }
                lamp(b, c, tail + Vec3::Y * 0.4, [1.0, 1.0, 1.0], 24.0, 0.35, 2.2, 0.5 * k.max(0.25));
            }
        }
        // red anti-collision beacons (top + belly)
        if ac.beacon_flash > 0.65 {
            let (top, bot) = match meta {
                Some(m) => (xf.transform_point3(Vec3::from(m.beacon_top)), xf.transform_point3(Vec3::from(m.beacon_bottom))),
                None => (root + Vec3::Y * (diam * 0.68), root - Vec3::Y * (diam * 0.54)),
            };
            for p in [top, bot] {
                lamp(b, c, p, RED, 14.0, 0.28, 1.4, 0.4 * k.max(0.2));
            }
            if d < 260.0 && c.on > 0.05 {
                // red flash washes the fuselage / pavement
                c.budget -= 1;
                b.push(
                    MeshKind::Cylinder,
                    inst(make_transform(Vec3::new(root.x, 0.1, root.z), 0.0, 0.0, 0.0, Vec3::new(span * 0.55, 0.015, span * 0.55)), [0.0; 3], 0.07, RED, 0.9, 1.0, 0.0, 0.0, true),
                    true,
                );
            }
        }
        // landing / taxi lights
        if ac.landing_lights {
            let nose = match meta {
                Some(m) => xf.transform_point3(Vec3::from(m.nose)),
                None => root + f * (len * 0.48) + Vec3::Y * (-0.3),
            };
            let landing_col = [1.0, 0.97, 0.88];
            for sg in [-1.0f32, 1.0] {
                let p = nose - f * (len * 0.04) + r * (sg * (span * 0.05)) + Vec3::Y * (-diam * 0.35);
                lamp(b, c, p, landing_col, 9.0, 0.5, 2.2, 0.55 * k.max(0.2));
            }
            lamp(b, c, nose - Vec3::Y * 0.9, landing_col, 7.0, 0.35, 1.6, 0.45 * k.max(0.2));
            // ground spot ahead of the aircraft
            if c.on > 0.04 && ac.pos[1] < 120.0 {
                let h = ac.pos[1].max(0.0);
                let ahead = (h / 0.14).clamp(55.0, 360.0);
                let gp = Vec3::new(ac.pos[0] + f.x * ahead, 0.1, ac.pos[2] + f.z * ahead);
                let fade = (1.0 - h / 130.0).clamp(0.0, 1.0) * smooth(0.04, 0.4, c.on);
                let wdt = 10.0 + h * 0.35;
                let lng = 38.0 + h * 0.9;
                for (sc, a) in [(1.0f32, 0.045f32), (0.7, 0.055), (0.42, 0.07)] {
                    c.budget -= 1;
                    b.push(
                        MeshKind::Cylinder,
                        inst(make_transform(gp, ac.heading_deg, 0.0, 0.0, Vec3::new(wdt * sc, 0.015, lng * sc)), [0.0; 3], a * fade, [1.0, 0.97, 0.88], 0.9, 1.0, 0.0, 0.0, true),
                        true,
                    );
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------------
//  distant city: warm street / window lights scattered over the built-up land cover
// ---------------------------------------------------------------------------------------------------------------------
struct CityLight {
    p: Vec3,
    col: [f32; 3],
    size: f32,
}

fn build_city(icao: &str, elev_ft: i32) -> Vec<CityLight> {
    let mut out = Vec::new();
    let Some(lc) = geo::load_landcover(icao) else { return out };
    let dem = geo::load_dem(icao);
    let elev_m = elev_ft as f32 * 0.3048;
    let sea_y = -elev_m;
    let e = geo::LC_HALF_EXTENT_M;
    let s = lc.size as f32;
    let lc_at = |x: f32, z: f32| -> Option<[u8; 4]> {
        if x.abs() >= e || z.abs() >= e {
            return None;
        }
        let px = (((x + e) / (2.0 * e) * s) as usize).min(lc.size as usize - 1);
        let pz = (((z + e) / (2.0 * e) * s) as usize).min(lc.size as usize - 1);
        let o = (pz * lc.size as usize + px) * 4;
        Some([lc.rgba[o], lc.rgba[o + 1], lc.rgba[o + 2], lc.rgba[o + 3]])
    };
    let dem_h = |x: f32, z: f32| -> f32 {
        let Some(d) = &dem else { return elev_m };
        let n = d.size as f32;
        let fx = ((x + geo::DEM_SIZE_M * 0.5) / geo::DEM_SIZE_M * n - 0.5).clamp(0.0, n - 1.001);
        let fz = ((z + geo::DEM_SIZE_M * 0.5) / geo::DEM_SIZE_M * n - 0.5).clamp(0.0, n - 1.001);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let sz = d.size as usize;
        let g = |xx: usize, zz: usize| d.heights[zz * sz + xx];
        g(x0, z0) * (1.0 - tx) * (1.0 - tz) + g(x0 + 1, z0) * tx * (1.0 - tz) + g(x0, z0 + 1) * (1.0 - tx) * tz + g(x0 + 1, z0 + 1) * tx * tz
    };
    let ground = |x: f32, z: f32| -> f32 {
        let r = (x * x + z * z).sqrt();
        let f = smooth(1700.0, 4300.0, r);
        ((dem_h(x, z) - elev_m) * f).max(sea_y + 0.45)
    };
    let step = 48.0f32;
    let mut gz = -5900.0f32;
    let mut n = 0u32;
    while gz < 5900.0 {
        let mut gx = -5900.0f32;
        while gx < 5900.0 {
            n = n.wrapping_add(1);
            let h = hash(n.wrapping_mul(2654435761) ^ (gx as i32 as u32).wrapping_mul(97) ^ (gz as i32 as u32).wrapping_mul(131));
            let jx = (h & 0xff) as f32 / 255.0 * step;
            let jz = ((h >> 8) & 0xff) as f32 / 255.0 * step;
            let (x, z) = (gx + jx, gz + jz);
            gx += step;
            let r = (x * x + z * z).sqrt();
            if r < 420.0 {
                continue;
            }
            let Some(c) = lc_at(x, z) else { continue };
            if c[1] > 110 || c[2] < 100 || c[0] > 190 {
                continue;
            }
            if ((h >> 16) & 0xff) as f32 / 255.0 > 0.42 {
                continue;
            }
            let g = ground(x, z);
            if g <= sea_y + 0.6 {
                continue;
            }
            let k = (h >> 24) as f32 / 255.0;
            let col = if k < 0.55 {
                [1.0, 0.62 + k * 0.3, 0.30 + k * 0.25]
            } else if k < 0.85 {
                [0.95, 0.92, 0.82]
            } else {
                [0.72, 0.84, 1.0]
            };
            let hgt = 2.5 + ((h >> 4) & 0xff) as f32 / 255.0 * 11.0;
            out.push(CityLight { p: Vec3::new(x, g + hgt, z), col, size: 0.7 + ((h >> 12) & 0xf) as f32 / 15.0 * 0.8 });
        }
        gz += step;
    }
    out
}

fn city_for(ap: &AirportDef) -> Arc<Vec<CityLight>> {
    static C: OnceLock<Mutex<HashMap<String, Arc<Vec<CityLight>>>>> = OnceLock::new();
    let m = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = m.lock().unwrap().get(ap.icao) {
        return v.clone();
    }
    let a = Arc::new(build_city(ap.icao, ap.elevation_ft));
    m.lock().unwrap().insert(ap.icao.to_string(), a.clone());
    a
}

fn city_lights(b: &mut SceneBatches, c: &mut Ctx, ap: &AirportDef) {
    if c.on < 0.04 {
        return;
    }
    let city = city_for(ap);
    let k = c.k();
    let mut left = 5200i32;
    for (i, l) in city.iter().enumerate() {
        if left <= 0 {
            break;
        }
        if !c.seen(l.p) {
            continue;
        }
        let d = c.dist(l.p);
        if d > 6500.0 || i % stride_for(d * 0.8) != 0 {
            continue;
        }
        left -= 1;
        // gentle twinkle in the haze
        let tw = 0.82 + 0.18 * ((c.t * 1.3 + i as f32 * 1.7).sin());
        core(b, c, l.p, l.col, 4.2 * k * tw, l.size);
    }
}
