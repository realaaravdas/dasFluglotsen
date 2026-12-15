//! Particle effects: tyre smoke at touchdown / hard braking, engine-fire flames and smoke trails, gear-malfunction sparks,
//! and the burning wreck of a crash site. Particles live in world space (a smoke trail stays where the aircraft left it and
//! drifts with the wind). They are drawn as noise-eroded volumetric spheres (shader pattern modes 62 smoke / 63 flame).
//!
//! Debug: `DFL_FX=tire|fire|gear|crash` forces the effect on every aircraft (crash = a wreck burning next to the first one).

use crate::render::mesh::{inst, make_transform, MeshKind};
use crate::render::scene::SceneBatches;
use crate::sim::aircraft::{Aircraft, EmergencyKind, FlightPhase};
use crate::sim::Simulation;
use glam::{Mat4, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// white tyre smoke
    Tire,
    /// grey-brown smoke / dust
    Smoke,
    /// black oily smoke (fuel fire)
    Dark,
    Flame,
    /// big rounded blaze (crash site)
    Fire,
    Spark,
    /// water / foam jet droplets from ARFF tenders
    Spray,
}

struct P {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    r0: f32,
    r1: f32,
    kind: Kind,
    seed: f32,
    a: f32,
    /// heading (deg) the particle is stretched along (flames)
    hdg: f32,
}

const MAX_PARTICLES: usize = 1500;

struct State {
    ps: Vec<P>,
    last_t: f32,
    rng: u32,
    acc: HashMap<(u32, u8), f32>,
    wind: Vec3,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State { ps: Vec::new(), last_t: -1.0, rng: 0x9E37_79B9, acc: HashMap::new(), wind: Vec3::ZERO });
}

impl State {
    fn rnd(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / 16_777_216.0
    }
    fn rr(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rnd()
    }
    fn spawn(&mut self, p: P) {
        if self.ps.len() >= MAX_PARTICLES {
            // drop the oldest to make room
            self.ps.swap_remove(0);
        }
        self.ps.push(p);
    }
    /// Number of particles to emit this step for `rate` per second (fractional remainder carried per emitter slot).
    fn count(&mut self, key: (u32, u8), rate: f32, dt: f32) -> u32 {
        let a = self.acc.entry(key).or_insert(0.0);
        *a += rate * dt;
        let n = a.floor();
        *a -= n;
        (n as u32).min(40)
    }
}

fn dbg_mode() -> Option<&'static str> {
    use std::sync::OnceLock;
    static M: OnceLock<Option<String>> = OnceLock::new();
    M.get_or_init(|| std::env::var("DFL_FX").ok()).as_deref()
}

fn fwd(ac: &Aircraft) -> Vec3 {
    let r = ac.heading_deg.to_radians();
    Vec3::new(r.sin(), 0.0, -r.cos())
}

fn right(ac: &Aircraft) -> Vec3 {
    let r = ac.heading_deg.to_radians();
    Vec3::new(r.cos(), 0.0, r.sin())
}

/// World positions of the engines (model meta if there is an authored model, else the procedural nacelle positions).
fn engine_points(ac: &Aircraft) -> Vec<Vec3> {
    let len = ac.aircraft_type.length_m();
    let span = ac.aircraft_type.wingspan_m();
    let diam = (len * 0.095).clamp(1.6, 7.2);
    let f = fwd(ac);
    let r = right(ac);
    let pos = Vec3::from(ac.pos);
    if let Some(m) = crate::render::models::get(ac.aircraft_type.model_name()) {
        let body_y = m.meta.axis;
        let root = pos + Vec3::new(0.0, body_y, 0.0);
        let xf = Mat4::from_translation(root)
            * make_transform(Vec3::ZERO, ac.heading_deg, ac.pitch_deg, ac.bank_deg, Vec3::ONE)
            * Mat4::from_translation(Vec3::new(0.0, -body_y, 0.0));
        if !m.meta.engines.is_empty() {
            return m.meta.engines.iter().map(|e| xf.transform_point3(Vec3::from(*e))).collect();
        }
    }
    let body_y = if ac.gear_down { diam * 0.85 } else { 0.0 };
    let root = pos + Vec3::new(0.0, body_y, 0.0);
    [-1.0f32, 1.0]
        .iter()
        .map(|s| root + r * (span * 0.22 * s) + f * (len * 0.03) + Vec3::new(0.0, -diam * 0.42, 0.0))
        .collect()
}

/// Advance the particle system to `time_s`, emitting from the aircraft in the sim. Call once per frame.
pub fn update(sim: &Simulation, time_s: f32) {
    ST.with(|st| {
        let st = &mut *st.borrow_mut();
        let dt = if st.last_t < 0.0 { 0.0 } else { (time_s - st.last_t).clamp(0.0, 0.25) };
        st.last_t = time_s;
        // wind drift (blowing toward heading+180)
        let w = (sim.state.wind_dir_deg as f32 + 180.0).to_radians();
        let ws = sim.state.wind_speed_kts as f32 * 0.5144 * 0.55;
        st.wind = Vec3::new(w.sin() * ws, 0.0, -w.cos() * ws);

        if dt > 0.0 {
            // integrate
            let wind = st.wind;
            for p in &mut st.ps {
                p.age += dt;
                match p.kind {
                    Kind::Tire | Kind::Smoke | Kind::Dark => {
                        let drag = (-1.6 * dt).exp();
                        p.vel *= drag;
                        let rise = if p.kind == Kind::Dark { 1.5 } else if p.kind == Kind::Tire { 0.45 } else { 0.8 };
                        p.vel.y += rise * dt;
                        let k = 1.0 - (-0.35 * dt).exp();
                        p.vel.x += (wind.x - p.vel.x) * k;
                        p.vel.z += (wind.z - p.vel.z) * k;
                    }
                    Kind::Flame | Kind::Fire => {
                        p.vel *= (-2.5 * dt).exp();
                        p.vel.y += 2.2 * dt;
                    }
                    Kind::Spark => {
                        p.vel.y -= 9.0 * dt;
                    }
                    Kind::Spray => {
                        p.vel.y -= 9.5 * dt;
                        p.vel.x *= (-0.3 * dt).exp();
                        p.vel.z *= (-0.3 * dt).exp();
                    }
                }
                p.pos += p.vel * dt;
                if p.kind == Kind::Spark && p.pos.y < 0.05 {
                    p.pos.y = 0.05;
                    p.vel.y = p.vel.y.abs() * 0.3;
                    p.vel.x *= 0.6;
                    p.vel.z *= 0.6;
                }
            }
            st.ps.retain(|p| p.age < p.life);
        }

        let mode = dbg_mode();
        let mut first_ac: Option<(Vec3, f32)> = None;
        let mut target_ac: Option<(Vec3, f32)> = None;
        for ac in &sim.aircraft {
            let pos = Vec3::from(ac.pos);
            let f = fwd(ac);
            let r = right(ac);
            let len = ac.aircraft_type.length_m();
            let span = ac.aircraft_type.wingspan_m();
            let v = f * ac.speed_kts * 0.5144;
            if std::env::var("DFL_DBG").is_ok() {
                eprintln!("fx ac {} {:?} y={:.1} v={:.0}kt", ac.id, ac.phase, ac.pos[1], ac.speed_kts);
            }
            if first_ac.is_none() {
                first_ac = Some((pos, ac.heading_deg));
            }
            if let Ok(v) = std::env::var("DFL_AC") {
                let n: usize = v.split(',').next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
                let mut ids: Vec<u32> = sim.aircraft.iter().map(|a| a.id).collect();
                ids.sort();
                if ids.get(n) == Some(&ac.id) {
                    target_ac = Some((pos, ac.heading_deg));
                }
            }
            if dt <= 0.0 {
                continue;
            }

            // ---- tyre smoke: touchdown burst, then light smoke under heavy braking
            let landing = ac.phase == FlightPhase::LandingRollout && ac.pos[1] < 0.15 && ac.speed_kts > 40.0;
            let forced_tire = mode == Some("tire") && ac.pos[1] < 1.5 && ac.speed_kts > 8.0;
            if landing || forced_tire {
                let burst = if forced_tire { 1.0 } else { (ac.smoke_timer / 1.2).clamp(0.0, 1.0) };
                let brake = ((ac.speed_kts - 55.0) / 70.0).clamp(0.0, 1.0);
                for (slot, side) in [(0u8, -1.0f32), (1, 1.0)] {
                    let rate = 70.0 * burst + 5.0 * brake;
                    let n = st.count((ac.id, slot), rate, dt);
                    let gear = pos + f * (-len * 0.012) + r * (side * span * 0.07);
                    for _ in 0..n {
                        let back = st.rr(0.0, v.length() * dt.max(0.016));
                        let jitter = Vec3::new(st.rr(-0.5, 0.5), st.rr(0.05, 0.4), st.rr(-0.5, 0.5));
                        let big = burst > 0.2;
                        let vel = v * st.rr(0.12, 0.35) + r * (side * st.rr(0.2, 2.6)) + Vec3::new(0.0, st.rr(0.3, if big { 2.2 } else { 0.9 }), 0.0);
                        let (r1, a, life) = if big { (st.rr(3.5, 7.0), 0.5, st.rr(4.0, 7.0)) } else { (st.rr(1.8, 3.4), 0.2, st.rr(2.0, 3.5)) };
                        let sd = st.rnd();
                        st.spawn(P { pos: gear - f * back + jitter, vel, age: 0.0, life, r0: 0.7, r1, kind: Kind::Tire, seed: sd, a, hdg: 0.0 });
                    }
                }
            }

            // ---- engine fire: flames at the nacelle + a long black smoke trail
            let forced_fire = mode == Some("fire");
            if ac.emergency == EmergencyKind::EngineFire || forced_fire {
                let eng = engine_points(ac);
                if let Some(&e) = eng.last() {
                    let out = (1.0 - ac.arff_s / 12.0).clamp(0.15, 1.0);
                    let n = st.count((ac.id, 2), 34.0 * out, dt);
                    for _ in 0..n {
                        let back = st.rr(0.0, 2.8);
                        let sd = st.rnd();
                        let rv = Vec3::new(st.rr(-1.0, 1.0), st.rr(-0.4, 1.4), st.rr(-1.0, 1.0));
                        let (life, r1) = (st.rr(0.18, 0.38), st.rr(0.8, 1.3));
                        st.spawn(P { pos: e - f * back + Vec3::new(0.0, 0.2, 0.0), vel: v * 0.6 - f * 10.0 + rv, age: 0.0, life, r0: 0.25, r1, kind: Kind::Flame, seed: sd, a: 0.9, hdg: ac.heading_deg });
                    }
                    let n = st.count((ac.id, 3), 38.0, dt);
                    for _ in 0..n {
                        let back = st.rr(1.0, 4.0);
                        let sd = st.rnd();
                        let rv = Vec3::new(st.rr(-1.2, 1.2), st.rr(0.0, 1.5), st.rr(-1.2, 1.2));
                        let (life, r1) = (st.rr(6.0, 10.0), st.rr(8.0, 14.0));
                        st.spawn(P { pos: e - f * back, vel: v * 0.5 + rv, age: 0.0, life, r0: 1.4, r1, kind: Kind::Dark, seed: sd, a: 0.7, hdg: 0.0 });
                    }
                }
            }

            // ---- gear collapse / belly slide: sparks + scrape smoke
            let forced_gear = mode == Some("gear") && ac.pos[1] < 1.5 && ac.speed_kts > 8.0;
            if (ac.emergency == EmergencyKind::GearMalfunction && ac.pos[1] < 4.5 && ac.speed_kts > 15.0) || forced_gear {
                let belly = pos + f * (-len * 0.05) + Vec3::new(0.0, 0.3, 0.0);
                let n = st.count((ac.id, 4), 110.0, dt);
                for _ in 0..n {
                    let sd = st.rnd();
                    let vel = v * st.rr(0.1, 0.5) - f * st.rr(0.0, 5.0) + Vec3::new(st.rr(-5.0, 5.0), st.rr(1.5, 6.0), st.rr(-5.0, 5.0));
                    let life = st.rr(0.35, 0.9);
                    let off = r * st.rr(-3.0, 3.0) + f * st.rr(-5.0, 5.0);
                    st.spawn(P { pos: belly + off, vel, age: 0.0, life, r0: 0.18, r1: 0.12, kind: Kind::Spark, seed: sd, a: 1.0, hdg: 0.0 });
                }
                let n = st.count((ac.id, 5), 26.0, dt);
                for _ in 0..n {
                    let sd = st.rnd();
                    let vel = v * st.rr(0.1, 0.3) + Vec3::new(st.rr(-1.0, 1.0), st.rr(0.5, 2.0), st.rr(-1.0, 1.0));
                    let (life, r1) = (st.rr(3.0, 5.5), st.rr(4.0, 8.0));
                    let off = st.rr(-6.0, 4.0);
                    st.spawn(P { pos: belly + f * off, vel, age: 0.0, life, r0: 1.0, r1, kind: Kind::Smoke, seed: sd, a: 0.5, hdg: 0.0 });
                }
            }
        }

        // ---- ARFF tenders spraying foam / water at a wreck
        if dt > 0.0 {
            for v in &sim.ground.vehicles {
                if v.kind == crate::sim::ground::GroundVehicleKind::FireTruck && v.active_spray {
                    let tgt = sim
                        .crash_sites
                        .iter()
                        .map(|c| c.pos)
                        .min_by(|a, b| {
                            let da = (a[0] - v.pos[0]).hypot(a[1] - v.pos[2]);
                            let db = (b[0] - v.pos[0]).hypot(b[1] - v.pos[2]);
                            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .or_else(|| sim.arff.as_ref().map(|j| j.pos));
                    let Some(cp) = tgt else { continue };
                    let from = Vec3::new(v.pos[0], 3.6, v.pos[2]);
                    let to = Vec3::new(cp[0], 1.5, cp[1]);
                    let d = to - from;
                    let hv = Vec3::new(d.x, 0.0, d.z).normalize_or_zero() * (d.x.hypot(d.z).min(40.0) * 0.85);
                    let n = st.count((v.id + 700, 6), 70.0, dt);
                    for _ in 0..n {
                        let sd = st.rnd();
                        let vel = hv * st.rr(0.9, 1.15) + Vec3::new(st.rr(-1.5, 1.5), st.rr(7.0, 9.5), st.rr(-1.5, 1.5));
                        let life = st.rr(0.9, 1.4);
                        st.spawn(P { pos: from, vel, age: 0.0, life, r0: 0.25, r1: 1.4, kind: Kind::Spray, seed: sd, a: 0.5, hdg: 0.0 });
                    }
                }
            }
        }

        // ---- lost drone: a burst of sparks / plastic debris and a short puff of battery smoke where it came down
        if let Some((at, age)) = sim.tower.drone.crash {
            if dt > 0.0 && age < 6.0 {
                let c = Vec3::from(at);
                let burst = if age < 0.12 { st.count((9_100_000, 1), 900.0, dt) } else { 0 };
                for _ in 0..burst {
                    let sd = st.rnd();
                    let vel = Vec3::new(st.rr(-6.0, 6.0), st.rr(-1.0, 7.0), st.rr(-6.0, 6.0));
                    let life = st.rr(0.3, 0.9);
                    st.spawn(P { pos: c, vel, age: 0.0, life, r0: 0.06, r1: 0.04, kind: Kind::Spark, seed: sd, a: 1.0, hdg: 0.0 });
                }
                let n = st.count((9_100_000, 2), if age < 4.0 { 9.0 * (1.0 - age / 4.0) } else { 0.0 }, dt);
                for _ in 0..n {
                    let sd = st.rnd();
                    let vel = Vec3::new(st.rr(-0.4, 0.4), st.rr(0.6, 1.6), st.rr(-0.4, 0.4));
                    let ground = Vec3::new(c.x, c.y.min(0.3), c.z);
                    let (life, r1) = (st.rr(2.0, 3.5), st.rr(1.0, 2.0));
                    st.spawn(P { pos: ground, vel, age: 0.0, life, r0: 0.25, r1, kind: Kind::Dark, seed: sd, a: 0.55, hdg: 0.0 });
                }
            }
        }

        // ---- crash wrecks (persistent fire + smoke columns)
        let mut sites: Vec<(u32, Vec3, f32)> = sim.crash_sites.iter().map(|c| (c.id, Vec3::new(c.pos[0], 0.0, c.pos[1]), c.fire)).collect();
        if mode == Some("crash") {
            if let Some((p, h)) = target_ac.or(first_ac) {
                let r = h.to_radians();
                sites.push((9_000_001, p + Vec3::new(r.cos(), 0.0, r.sin()) * 60.0 + Vec3::new(r.sin(), 0.0, -r.cos()) * 20.0, 1.0));
            }
        }
        if dt > 0.0 {
            for (id, c, k) in sites {
                // k: 1 full blaze .. 0 fire out (smouldering smoke only)
                let n = st.count((id, 10), if k > 0.02 { 14.0 + 50.0 * k } else { 0.0 }, dt);
                for _ in 0..n {
                    let sd = st.rnd();
                    let a = st.rr(0.0, std::f32::consts::TAU);
                    let rad = st.rr(0.0, 11.0 * k.max(0.5));
                    let h = st.rr(0.2, 2.0);
                    let (life, r1) = (st.rr(0.5, 1.3), st.rr(3.0, 6.0));
                    let vel = Vec3::new(st.rr(-0.6, 0.6), st.rr(2.0, 5.0), st.rr(-0.6, 0.6));
                    st.spawn(P { pos: c + Vec3::new(a.cos() * rad, h, a.sin() * rad), vel, age: 0.0, life, r0: 1.8, r1, kind: Kind::Fire, seed: sd, a: 0.95, hdg: 0.0 });
                }
                let n = st.count((id, 11), 10.0 + 18.0 * k, dt);
                for _ in 0..n {
                    let sd = st.rnd();
                    let a = st.rr(0.0, std::f32::consts::TAU);
                    let rad = st.rr(0.0, 8.0);
                    let (life, r1) = (st.rr(14.0, 24.0), st.rr(18.0, 32.0));
                    let vel = Vec3::new(st.rr(-0.8, 0.8), st.rr(4.0, 7.5) * (0.5 + 0.5 * k), st.rr(-0.8, 0.8));
                    let kind = if k > 0.25 { Kind::Dark } else { Kind::Smoke };
                    st.spawn(P { pos: c + Vec3::new(a.cos() * rad, 3.0, a.sin() * rad), vel, age: 0.0, life, r0: 4.0, r1, kind, seed: sd, a: 0.35 + 0.45 * k, hdg: 0.0 });
                }
            }
        }
        // forget emitter accumulators of aircraft that are gone
        if st.acc.len() > 400 {
            st.acc.clear();
        }
    });
}

/// Queue the live particles (back to front).
pub fn push(batches: &mut SceneBatches, night: f32) {
    if std::env::var("DFL_DBG").is_ok() {
        eprintln!("fx: {} live particles", live_count());
        ST.with(|st| {
            let st = st.borrow();
            if let Some(p) = st.ps.last() {
                eprintln!("fx last p pos={:?} age={:.2}/{:.2} r1={:.1} cam={:?}", p.pos, p.age, p.life, p.r1, crate::render::crew::cam_pos());
            }
        });
    }
    let cam = crate::render::crew::cam_pos();
    ST.with(|st| {
        let st = st.borrow();
        let mut order: Vec<(f32, usize)> = st
            .ps
            .iter()
            .enumerate()
            .map(|(i, p)| ((p.pos - cam).length_squared(), i))
            .filter(|(d, _)| *d < 5200.0 * 5200.0)
            .collect();
        order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, i) in order {
            let p = &st.ps[i];
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let grow = 1.0 - (1.0 - t) * (1.0 - t);
            let r = p.r0 + (p.r1 - p.r0) * grow;
            match p.kind {
                Kind::Tire | Kind::Smoke | Kind::Dark => {
                    let fade_in = (p.age / 0.12).clamp(0.0, 1.0);
                    let alpha = p.a * fade_in * (1.0 - t).powf(1.4);
                    let (col, em, es) = match p.kind {
                        Kind::Tire => ([0.88 - 0.12 * t, 0.88 - 0.12 * t, 0.9 - 0.1 * t], [0.0; 3], 0.0),
                        Kind::Smoke => ([0.42, 0.38, 0.34], [0.0; 3], 0.0),
                        _ => ([0.035 + 0.05 * t, 0.034 + 0.048 * t, 0.036 + 0.05 * t], [1.0, 0.38, 0.1], 2.0 + night * 3.0),
                    };
                    batches.push(
                        MeshKind::Sphere,
                        inst(make_transform(p.pos, p.seed * 360.0, 0.0, 0.0, Vec3::splat(r * 2.0)), col, alpha, em, es, p.seed, t, 62.0, false),
                        true,
                    );
                }
                Kind::Flame => {
                    let alpha = p.a * (p.age / 0.05).clamp(0.0, 1.0);
                    batches.push(
                        MeshKind::Sphere,
                        inst(make_transform(p.pos, p.hdg, 0.0, 0.0, Vec3::new(r * 1.3, r * 1.5, r * 3.4)), [1.0, 0.5, 0.1], alpha, [1.0, 0.5, 0.1], 5.5, p.seed, t, 63.0, true),
                        true,
                    );
                }
                Kind::Fire => {
                    let alpha = p.a * (p.age / 0.15).clamp(0.0, 1.0);
                    batches.push(
                        MeshKind::Sphere,
                        inst(make_transform(p.pos, p.seed * 360.0, 0.0, 0.0, Vec3::new(r * 1.7, r * 2.4, r * 1.7)), [1.0, 0.5, 0.1], alpha, [1.0, 0.5, 0.1], 4.5, p.seed, t, 63.0, true),
                        true,
                    );
                }
                Kind::Spray => {
                    let alpha = p.a * (1.0 - t).powf(0.8) * (p.age / 0.05).clamp(0.0, 1.0);
                    batches.push(
                        MeshKind::Sphere,
                        inst(make_transform(p.pos, p.seed * 360.0, 0.0, 0.0, Vec3::splat(r * 2.0)), [0.93, 0.95, 0.98], alpha, [0.0; 3], 0.0, p.seed, t, 62.0, false),
                        true,
                    );
                }
                Kind::Spark => {
                    let a = 1.0 - t * t;
                    batches.push(
                        MeshKind::Sphere,
                        inst(make_transform(p.pos, 0.0, 0.0, 0.0, Vec3::splat(r * 2.0)), [1.0, 0.8, 0.4], a, [1.0, 0.75, 0.3], 14.0, 0.5, 0.0, 0.0, true),
                        true,
                    );
                }
            }
        }
    });
}

/// Number of live particles (diagnostics / tests).
pub fn live_count() -> usize {
    ST.with(|st| st.borrow().ps.len())
}
