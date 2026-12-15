//! Animated airport ground crew: articulated workers (`worker`, `worker_wand`, `civ` models, see `tools/workers.py`),
//! seated vehicle drivers, fuelling hose/bonding choreography, baggage handling along the loader belt, marshalling,
//! wheel chocks and tow-bar work.  Everything is a pure function of sim clocks (`sim::ground::fuel_phase`,
//! `chock_phase`, `bag_stage` ...) so the live sim and the decorative gate fleets share one choreography.
use crate::render::mesh::{inst, make_transform, InstanceRaw, MeshKind};
use crate::render::models::{self, Anim, Ch, J_ABDL, J_ABDR, J_ARML, J_ARMR, J_ELBL, J_ELBR, J_HEAD, J_KNEEL, J_KNEER, J_LEGL, J_LEGR, J_STEER, J_TORSO, N_JOINTS};
use crate::render::scene::{push_veh_model, SceneBatches};
use crate::sim::aircraft::{dist2d, heading_to, Aircraft, FlightPhase};
use crate::sim::ground::{self, BagStage, ChockStage, FuelPhase, FuelStage, GroundVehicle, GroundVehicleKind, PersonRole, VehJob};
use crate::sim::Simulation;
use glam::{Mat4, Vec3};
use std::cell::Cell;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------------------------------------------
//  per-frame state: camera (for level of detail), instance budget, see-through glass switch
// ---------------------------------------------------------------------------------------------------------------
thread_local! {
    static CAM: Cell<Vec3> = const { Cell::new(Vec3::ZERO) };
    static LOOK: Cell<Vec3> = const { Cell::new(Vec3::NEG_Z) };
    static BUDGET: Cell<i32> = const { Cell::new(0) };
    static CLEAR: Cell<bool> = const { Cell::new(false) };
}

/// Radius inside which workers are fully animated / drawn at all.
const R_ANIM: f32 = 170.0;
const R_DRAW: f32 = 520.0;
const R_GLASS: f32 = 90.0;

fn env_look() -> Option<Vec3> {
    static C: OnceLock<Option<Vec3>> = OnceLock::new();
    *C.get_or_init(|| {
        let v: Vec<f32> = std::env::var("DFL_CAM").ok()?.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() >= 6).then(|| Vec3::new(v[3], v[4], v[5]))
    })
}

/// Camera position / unit view direction of the current frame (valid after `begin_frame`).
pub fn cam_pos() -> Vec3 {
    CAM.with(|c| c.get())
}
pub fn cam_dir() -> Vec3 {
    LOOK.with(|c| c.get())
}

fn env_cam() -> Option<Vec3> {
    static C: OnceLock<Option<Vec3>> = OnceLock::new();
    *C.get_or_init(|| {
        let v: Vec<f32> = std::env::var("DFL_CAM").ok()?.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() >= 6).then(|| Vec3::new(v[0], v[1], v[2]))
    })
}

/// Debug camera: `DFL_AC=<n>,<right>,<up>,<fwd>[,<look_up>]` puts the camera at an offset (heading frame, metres) from the
/// n-th aircraft (by id order) and looks at it; `DFL_CAM` otherwise.  Returns (position, look-at).
pub fn debug_cam(sim: &Simulation) -> Option<([f32; 3], [f32; 3])> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // DFL_CRASHCAM=right,up,fwd[,look_up]: same, relative to the first crash site
        if let (Ok(v), Some(c)) = (std::env::var("DFL_CRASHCAM"), sim.crash_sites.first()) {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() >= 3 {
                let r = c.heading_deg.to_radians();
                let (f, rt) = ([r.sin(), -r.cos()], [r.cos(), r.sin()]);
                let p = [c.pos[0] + rt[0] * v[0] + f[0] * v[2], v[1], c.pos[1] + rt[1] * v[0] + f[1] * v[2]];
                return Some((p, [c.pos[0], v.get(3).copied().unwrap_or(4.0), c.pos[1]]));
            }
        }
        if let Ok(v) = std::env::var("DFL_AC") {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() >= 4 {
                let mut ids: Vec<&crate::sim::aircraft::Aircraft> = sim.aircraft.iter().collect();
                ids.sort_by_key(|a| a.id);
                if let Some(a) = ids.get(v[0] as usize) {
                    let r = a.heading_deg.to_radians();
                    let (f, rt) = ([r.sin(), -r.cos()], [r.cos(), r.sin()]);
                    let p = [a.pos[0] + rt[0] * v[1] + f[0] * v[3], a.pos[1] + v[2], a.pos[2] + rt[1] * v[1] + f[1] * v[3]];
                    return Some((p, [a.pos[0], a.pos[1] + v.get(4).copied().unwrap_or(2.0), a.pos[2]]));
                }
            }
        }
    }
    match (env_cam(), env_look()) {
        (Some(c), Some(l)) => Some((c.to_array(), l.to_array())),
        _ => None,
    }
}

/// Call once at the top of `build_scene`.
pub fn begin_frame(sim: &Simulation) {
    let dbg = debug_cam(sim);
    let cam = dbg.map(|d| Vec3::from(d.0)).unwrap_or_else(|| {
        let ap = sim.current_airport();
        let (p, _, _, _) = sim.tower.camera_world_pose(ap, sim.state.current_tower_idx);
        Vec3::from(p)
    });
    CAM.with(|c| c.set(cam));
    let look_at = match dbg {
        Some(d) => Vec3::from(d.1),
        _ => {
            let ap = sim.current_airport();
            let (_, l, _, _) = sim.tower.camera_world_pose(ap, sim.state.current_tower_idx);
            Vec3::from(l)
        }
    };
    LOOK.with(|c| c.set((look_at - cam).normalize_or_zero()));
    BUDGET.with(|b| b.set(1500)); // animated figures per frame
    CLEAR.with(|c| c.set(false));
    pax_begin_frame(260, 1800);
}

fn cam_dist(p: Vec3) -> f32 {
    CAM.with(|c| c.get().distance(p))
}

/// While true, `push_model` draws windscreens of nearby vehicles as clear glass so the driver shows through.
pub fn set_glass_clear(on: bool) {
    CLEAR.with(|c| c.set(on));
}

pub fn glass_clear_at(xf: &Mat4) -> bool {
    CLEAR.with(|c| c.get()) && cam_dist(xf.w_axis.truncate()) < R_GLASS
}

// ---------------------------------------------------------------------------------------------------------------
//  rig
// ---------------------------------------------------------------------------------------------------------------
const HIP_Y: f32 = 0.93;
const L1: f32 = 0.27; // shoulder -> elbow
const L2: f32 = 0.28; // elbow -> hand centre

#[derive(Clone, Copy)]
pub struct Rig {
    pub j: [f32; N_JOINTS],
    pub dy: f32,
}

fn sm(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Rig {
    pub fn blank() -> Rig {
        Rig { j: [0.0; N_JOINTS], dy: 0.0 }
    }

    pub fn stand(t: f32, seed: f32) -> Rig {
        let mut r = Rig::blank();
        r.j[J_ARML] = 0.05 + 0.02 * (t * 1.1 + seed).sin();
        r.j[J_ARMR] = 0.05 + 0.02 * (t * 1.3 + seed + 1.0).sin();
        r.j[J_ELBL] = 0.22;
        r.j[J_ELBR] = 0.22;
        r.j[J_ABDL] = 0.07;
        r.j[J_ABDR] = 0.07;
        r.j[J_HEAD] = 0.45 * (t * 0.45 + seed).sin() * (t * 0.17 + seed * 2.0).sin();
        r.dy = 0.004 * (t * 1.5 + seed).sin();
        r
    }

    /// `phase` in radians (one full leg cycle = 2 pi).
    pub fn walk(phase: f32, amp: f32) -> Rig {
        let mut r = Rig::blank();
        let a = phase.sin();
        let c = phase.cos();
        r.j[J_LEGL] = 0.52 * a * amp;
        r.j[J_LEGR] = -0.52 * a * amp;
        r.j[J_KNEEL] = (0.08 + 0.95 * c.max(0.0)) * amp;
        r.j[J_KNEER] = (0.08 + 0.95 * (-c).max(0.0)) * amp;
        r.j[J_ARML] = -0.55 * a * amp;
        r.j[J_ARMR] = 0.55 * a * amp;
        r.j[J_ELBL] = 0.25 + 0.35 * (-a).max(0.0) * amp;
        r.j[J_ELBR] = 0.25 + 0.35 * a.max(0.0) * amp;
        r.j[J_ABDL] = 0.06;
        r.j[J_ABDR] = 0.06;
        r.j[J_TORSO] = 0.06 * amp;
        r.dy = -0.015 - 0.03 * (phase * 2.0).cos().abs() * amp + 0.02;
        r
    }

    /// Squat / kneel. depth 0 = standing, 1 = deep kneel.
    pub fn crouch(&mut self, depth: f32) {
        let a = 1.25 * depth;
        let b = 2.3 * depth;
        self.j[J_LEGL] = a;
        self.j[J_LEGR] = a * 0.8;
        self.j[J_KNEEL] = b;
        self.j[J_KNEER] = b * 0.9;
        let hip = 0.10 + 0.43 * a.cos() + 0.40 * (a - b).cos();
        self.dy = hip - HIP_Y;
        self.j[J_TORSO] += 0.35 * depth;
    }

    /// Seated at a steering wheel.
    pub fn sit(&mut self) {
        self.j[J_LEGL] = 1.42;
        self.j[J_LEGR] = 1.46;
        self.j[J_KNEEL] = 1.32;
        self.j[J_KNEER] = 1.36;
    }

    /// Point a hand at `target` (worker-local coordinates: +x right, +y up, -z forward).
    pub fn reach(&mut self, side: i32, target: Vec3) {
        let lean = self.j[J_TORSO];
        let sh = Vec3::new(side as f32 * 0.2, HIP_Y + self.dy + 0.49 * lean.cos(), -0.49 * lean.sin());
        let rel = target - sh;
        let (c, s) = (lean.cos(), lean.sin());
        let dy = rel.y * c - rel.z * s;
        let dz = rel.y * s + rel.z * c;
        let dx = rel.x - side as f32 * 0.0;
        let d = (dy * dy + dz * dz).sqrt().clamp(0.12, L1 + L2 - 0.012);
        let phi = (-dz).atan2(-dy);
        let cosg = ((L1 * L1 + d * d - L2 * L2) / (2.0 * L1 * d)).clamp(-1.0, 1.0);
        let th_s = phi - cosg.acos();
        let ey = -L1 * th_s.cos();
        let ez = -L1 * th_s.sin();
        let a2 = (-(dz - ez)).atan2(-(dy - ey));
        let (ia, ie, ib) = if side < 0 { (J_ARML, J_ELBL, J_ABDL) } else { (J_ARMR, J_ELBR, J_ABDR) };
        self.j[ia] = th_s;
        self.j[ie] = (a2 - th_s).max(0.0);
        // lateral offset from the shoulder swings the arm sideways (+ = outwards)
        self.j[ib] = (dx * side as f32 / d.max(0.2)).clamp(-0.5, 0.9);
    }
}

fn chain_xf(chain: &[Anim], j: &[f32; N_JOINTS]) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    for a in chain {
        if let Ch::Joint(i) = a.ch {
            let ang = a.k * j[i as usize];
            if ang.abs() < 1e-5 {
                continue;
            }
            let piv = Vec3::from(a.pivot);
            m = m * Mat4::from_translation(piv) * Mat4::from_axis_angle(Vec3::from(a.axis).normalize_or_zero(), ang) * Mat4::from_translation(-piv);
        }
    }
    m
}

/// World position of a hand (glove centre) for a figure drawn with `xf` and pose `rig`.
pub fn hand_pos(xf: Mat4, rig: &Rig, side: i32) -> Vec3 {
    static CH: OnceLock<[Vec<Anim>; 2]> = OnceLock::new();
    let chains = CH.get_or_init(|| {
        let mut out = [Vec::new(), Vec::new()];
        if let Some(md) = models::get("worker") {
            for p in &md.parts {
                match p.chain.last().map(|a| a.ch) {
                    Some(Ch::Joint(i)) if i as usize == J_ELBL && p.chain.len() >= 3 => out[0] = p.chain.clone(),
                    Some(Ch::Joint(i)) if i as usize == J_ELBR && p.chain.len() >= 3 => out[1] = p.chain.clone(),
                    _ => {}
                }
            }
        }
        out
    });
    let ch = &chains[if side < 0 { 0 } else { 1 }];
    let local = Vec3::new(side as f32 * 0.22, 0.86, 0.0);
    xf.transform_point3(chain_xf(ch, &rig.j).transform_point3(local))
}

// ---------------------------------------------------------------------------------------------------------------
//  drawing figures
// ---------------------------------------------------------------------------------------------------------------
#[derive(Clone, Copy)]
pub struct Look {
    pub model: &'static str,
    pub vest: [f32; 3],
    pub helm: [f32; 3],
}

pub const RAMP: Look = Look { model: "worker", vest: [0.96, 0.78, 0.06], helm: [0.96, 0.96, 0.94] };
pub const FUELER: Look = Look { model: "worker", vest: [0.98, 0.40, 0.04], helm: [0.78, 0.10, 0.08] };
pub const LOADER: Look = Look { model: "worker", vest: [0.95, 0.82, 0.08], helm: [0.12, 0.32, 0.72] };
pub const MARSHAL: Look = Look { model: "worker_wand", vest: [0.98, 0.50, 0.05], helm: [0.97, 0.97, 0.96] };
pub const PUSHBACK: Look = Look { model: "worker", vest: [0.62, 0.80, 0.10], helm: [0.96, 0.96, 0.94] };
pub const CATERING: Look = Look { model: "worker", vest: [0.20, 0.45, 0.82], helm: [0.92, 0.92, 0.95] };
pub const CLEANER: Look = Look { model: "civ", vest: [0.08, 0.52, 0.62], helm: [0.9, 0.9, 0.9] };

fn civ_look(seed: u32) -> Look {
    const SHIRTS: [[f32; 3]; 8] = [
        [0.85, 0.85, 0.88],
        [0.20, 0.30, 0.55],
        [0.55, 0.15, 0.15],
        [0.25, 0.45, 0.30],
        [0.75, 0.70, 0.55],
        [0.12, 0.12, 0.15],
        [0.80, 0.45, 0.12],
        [0.45, 0.45, 0.50],
    ];
    const MODELS: [&str; 4] = ["civ", "civ_f", "civ_d", "civ_g"];
    // `helm` tints the trousers of the new `staff_*` people; civilians wear fixed jeans so the value is unused for them
    Look { model: MODELS[(seed as usize / 8) % MODELS.len()], vest: SHIRTS[seed as usize % SHIRTS.len()], helm: [0.9; 3] }
}

fn push_rigged(b: &mut SceneBatches, name: &str, xf: Mat4, j: &[f32; N_JOINTS], look: &Look, bag: Option<[f32; 3]>, night: f32) {
    let Some(md) = models::get(name) else { return };
    for part in &md.parts {
        let m = if part.chain.is_empty() { xf } else { xf * chain_xf(&part.chain, j) };
        let mut base = part.base;
        let mut emissive = part.emissive;
        let mut estr = 0.0;
        match part.slot.as_str() {
            "vest" => base = look.vest,
            "helm" => base = look.helm,
            "suitcase_a" => {
                if let Some(c) = bag {
                    base = c
                }
            }
            "wand_glow" => estr = 1.2 + night * 2.5,
            s if s.starts_with("light_") => estr = 1.6 + night * 2.4,
            _ => {}
        }
        if estr == 0.0 {
            emissive = [0.0; 3];
        }
        b.push_idx(
            part.kind,
            InstanceRaw {
                model: m.to_cols_array_2d(),
                base_color_alpha: [base[0], base[1], base[2], 1.0],
                emissive_rgb_str: [emissive[0], emissive[1], emissive[2], estr],
                material_params: [part.rough, part.metal, 0.0, 0.0],
                tex_params: part.tex_params(0, 0.0),
            },
            false,
        );
    }
}

fn fig_xf(pos: Vec3, hdg: f32, scale: f32, rig: &Rig) -> Mat4 {
    make_transform(pos + Vec3::new(0.0, rig.dy * scale, 0.0), hdg, 0.0, 0.0, Vec3::splat(scale))
}

/// Level of detail for a figure at `pos`: None = too far, Some(true) = animate.
fn lod(pos: Vec3) -> Option<bool> {
    let d = cam_dist(pos);
    if d > R_DRAW {
        return None;
    }
    let ok = BUDGET.with(|b| {
        let v = b.get();
        b.set(v - 1);
        v > 0
    });
    if !ok {
        return None;
    }
    Some(d < R_ANIM)
}

/// Draw one worker.  Far workers freeze into a plain standing pose.
fn figure(b: &mut SceneBatches, look: &Look, pos: Vec3, hdg: f32, rig: &Rig, night: f32) -> Option<Mat4> {
    let anim = lod(pos)?;
    let r = if anim { *rig } else { Rig { j: rig.j, dy: rig.dy } };
    let xf = fig_xf(pos, hdg, 1.0, &r);
    push_rigged(b, look.model, xf, &r.j, look, None, night);
    Some(xf)
}

fn suitcase_at(b: &mut SceneBatches, pos: Vec3, hdg: f32, seed: usize, night: f32) {
    const PAL: [[f32; 3]; 6] = [[0.08, 0.09, 0.11], [0.62, 0.10, 0.09], [0.15, 0.25, 0.48], [0.30, 0.30, 0.33], [0.46, 0.34, 0.20], [0.12, 0.40, 0.30]];
    let xf = make_transform(pos, hdg, 0.0, 0.0, Vec3::splat(0.85));
    push_rigged(b, "suitcase", xf, &[0.0; N_JOINTS], &RAMP, Some(PAL[seed % PAL.len()]), night);
}

// ---------------------------------------------------------------------------------------------------------------
//  tubes (hoses, cables, tow bar)
// ---------------------------------------------------------------------------------------------------------------
fn tube(b: &mut SceneBatches, a: Vec3, c: Vec3, r: f32, col: [f32; 3], rough: f32) {
    let d = c - a;
    let len = d.length();
    if len < 1e-3 {
        return;
    }
    let q = glam::Quat::from_rotation_arc(Vec3::Y, d / len);
    let m = Mat4::from_scale_rotation_translation(Vec3::new(r * 2.0, len, r * 2.0), q, (a + c) * 0.5);
    b.push(MeshKind::Cylinder, inst(m, col, 1.0, [0.0; 3], 0.0, rough, 0.05, 0.0, false), false);
}

/// Hose lying on the apron from the reel `r0` (raised) to the raised end `e`.
fn hose_path(r0: Vec3, e: Vec3, n: usize, wob: f32) -> Vec<Vec3> {
    let flat = Vec3::new(e.x - r0.x, 0.0, e.z - r0.z);
    let dist = flat.length().max(0.01);
    let side = Vec3::new(-flat.z, 0.0, flat.x) / dist;
    let drop = (0.9 / dist).clamp(0.05, 0.4);
    let rise = (1.8 / dist).clamp(0.08, 0.45);
    (0..=n)
        .map(|i| {
            let s = i as f32 / n as f32;
            let y = if s < drop {
                let k = sm(s / drop);
                r0.y + (0.09 - r0.y) * k
            } else if s > 1.0 - rise {
                let k = sm((s - (1.0 - rise)) / rise);
                0.09 + (e.y - 0.09) * k
            } else {
                0.09
            };
            let w = (s * std::f32::consts::PI * 2.5).sin() * wob * (s * (1.0 - s) * 4.0);
            Vec3::new(r0.x + flat.x * s, y, r0.z + flat.z * s) + side * w
        })
        .collect()
}

fn draw_polyline(b: &mut SceneBatches, pts: &[Vec3], r: f32, col: [f32; 3]) {
    for w in pts.windows(2) {
        tube(b, w[0], w[1], r, col, 0.7);
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  stand geometry
// ---------------------------------------------------------------------------------------------------------------
#[derive(Clone, Copy)]
pub struct Stand {
    pub pos: Vec3,
    pub hdg: f32,
    pub l: f32,
    pub span: f32,
    f: Vec3,
    r: Vec3,
}

impl Stand {
    pub fn new(pos: Vec3, hdg: f32, l: f32, span: f32) -> Stand {
        let f = ground::unit_fwd(hdg);
        let r = ground::unit_rgt(hdg);
        Stand { pos: Vec3::new(pos.x, 0.0, pos.z), hdg, l, span, f: Vec3::new(f[0], 0.0, f[1]), r: Vec3::new(r[0], 0.0, r[1]) }
    }
    pub fn at(&self, along: f32, side: f32) -> Vec3 {
        self.pos + self.f * along + self.r * side
    }
    pub fn fuse_r(&self) -> f32 {
        self.l * 0.048
    }
    /// Fuel port under the starboard wing, outboard of the engine.
    pub fn port(&self) -> Vec3 {
        let mut p = self.at(-self.l * 0.02, self.span * 0.27);
        p.y = 2.0;
        p
    }
    /// Bonding point on the starboard main-gear leg.
    pub fn bond_pt(&self) -> Vec3 {
        let mut p = self.at(self.l * 0.045 + 0.3, self.track() - 0.35);
        p.y = 0.95;
        p
    }
    pub fn bond_stand(&self) -> Vec3 {
        self.at(self.l * 0.045 + 1.6, self.track() + 1.1)
    }
    pub fn truck_side(&self) -> f32 {
        ground::fuel_truck_side(self.span)
    }
    pub fn track(&self) -> f32 {
        (self.l * 0.092).clamp(2.0, 6.2)
    }
    pub fn gear(&self, s: f32) -> Vec3 {
        self.at(self.l * 0.045, s * self.track())
    }
    pub fn truck_spot(&self) -> Vec3 {
        self.at(-self.l * 0.02, self.truck_side())
    }
}

struct Path {
    pts: Vec<Vec3>,
    cum: Vec<f32>,
}

impl Path {
    fn new(pts: Vec<Vec3>) -> Path {
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            let d = Vec3::new(w[1].x - w[0].x, 0.0, w[1].z - w[0].z).length();
            cum.push(cum.last().unwrap() + d);
        }
        Path { pts, cum }
    }
    fn len(&self) -> f32 {
        *self.cum.last().unwrap()
    }
    /// position, heading and walked distance at fraction u
    fn at(&self, u: f32) -> (Vec3, f32, f32) {
        let s = u.clamp(0.0, 1.0) * self.len();
        let mut i = 0;
        while i + 2 < self.pts.len() && self.cum[i + 1] < s {
            i += 1;
        }
        let seg = (self.cum[i + 1] - self.cum[i]).max(1e-4);
        let t = ((s - self.cum[i]) / seg).clamp(0.0, 1.0);
        let p = self.pts[i].lerp(self.pts[i + 1], t);
        let d = self.pts[i + 1] - self.pts[i];
        (p, d.x.atan2(-d.z).to_degrees(), s)
    }
}

fn walk_rig(dist: f32, amp: f32) -> Rig {
    Rig::walk(dist / 1.45 * std::f32::consts::TAU, amp)
}

fn face(from: Vec3, to: Vec3) -> f32 {
    heading_to([from.x, from.z], [to.x, to.z])
}

fn to_local(pos: Vec3, hdg: f32, p: Vec3) -> Vec3 {
    make_transform(pos, hdg, 0.0, 0.0, Vec3::ONE).inverse().transform_point3(p)
}

// ---------------------------------------------------------------------------------------------------------------
//  fuelling
// ---------------------------------------------------------------------------------------------------------------
/// Draws the fueler, hose and bonding cable for a fuel truck parked at `truck_xf` next to `st`.
/// Returns true when the cab is empty (driver is outside).
pub fn fuel_ops(b: &mut SceneBatches, st: &Stand, truck_pos: Vec3, truck_hdg: f32, ph: &FuelPhase, t: f32, night: f32) -> bool {
    let tx = make_transform(truck_pos, truck_hdg, 0.0, 0.0, Vec3::ONE);
    let w = |x: f32, z: f32| tx.transform_point3(Vec3::new(x, 0.0, z));
    let door = w(-2.0, -3.4);
    let rear = w(-0.5, 5.7);
    let corner_l = w(-2.2, 5.3);
    let mid_l = w(-2.2, 0.0);
    let reel = tx.transform_point3(Vec3::new(-0.5, 1.4, 4.9));
    let breel = tx.transform_point3(Vec3::new(0.95, 1.2, 4.6));
    let port = st.port();
    let bond = st.bond_pt();
    let gap_side = st.truck_side() - 3.3; // clear of the truck body on the aircraft side
    let wp = st.at(-st.l * 0.02 + 6.0, gap_side);
    let bstand = st.bond_stand();
    let pstand = st.at(-st.l * 0.02 + 0.2, st.span * 0.27 + 0.9);
    let hose_col = [0.035, 0.035, 0.04];
    let cable_col = [0.85, 0.72, 0.1];
    let to_aircraft = |p: Vec3, q: Vec3| face(p, q);

    let stage = ph.stage;
    // hose reel drum: hose wrap shrinks as hose is paid out, a bright marker bar shows it spinning
    let reel_c = tx.transform_point3(Vec3::new(-0.5, 1.7, 4.46));
    let zdir = tx.transform_vector3(Vec3::Z).normalize();
    let hose_len_out = match stage {
        FuelStage::HoseWalk => 2.0 + ph.u * 12.0,
        FuelStage::Connect | FuelStage::Monitor | FuelStage::DisWalk | FuelStage::Disconnect => 14.0,
        FuelStage::HoseBack => 14.0 * (1.0 - ph.u),
        _ => 0.0,
    };
    {
        let wrap = 0.40 - 0.17 * (hose_len_out / 14.0).clamp(0.0, 1.0);
        tube(b, reel_c - zdir * 0.14, reel_c + zdir * 0.14, wrap, hose_col, 0.8);
        let a = hose_len_out * 2.4;
        let (ux, uy) = (a.cos(), a.sin());
        let dirw = tx.transform_vector3(Vec3::new(ux, uy, 0.0));
        tube(b, reel_c + zdir * 0.17 + dirw * 0.08, reel_c + zdir * 0.17 + dirw * 0.40, 0.025, [0.95, 0.85, 0.1], 0.5);
    }
    if matches!(stage, FuelStage::Waiting | FuelStage::Done) {
        return false;
    }
    let look = &FUELER;
    // --- fueler position / pose per stage
    let (pos, hdg, mut rig, carry_hand): (Vec3, f32, Rig, bool) = match stage {
        FuelStage::Dismount | FuelStage::Remount => {
            let p = Path::new(vec![door, mid_l, corner_l, rear]);
            let u = if stage == FuelStage::Dismount { ph.u } else { 1.0 - ph.u };
            let (pp, h, d) = p.at(u);
            (pp, if stage == FuelStage::Remount { (h + 180.0) % 360.0 } else { h }, walk_rig(d, 1.0), false)
        }
        FuelStage::BondWalk | FuelStage::BondBack => {
            let p = Path::new(vec![rear, wp, bstand]);
            let u = if stage == FuelStage::BondWalk { ph.u } else { 1.0 - ph.u };
            let (pp, h, d) = p.at(u);
            (pp, if stage == FuelStage::BondBack { (h + 180.0) % 360.0 } else { h }, walk_rig(d, 1.0), stage == FuelStage::BondWalk)
        }
        FuelStage::BondClip => {
            let mut r = Rig::stand(t, 1.0);
            let hh = to_aircraft(bstand, bond);
            r.j[J_TORSO] = 0.08;
            let tl = to_local(bstand, hh, bond);
            r.reach(1, tl);
            (bstand, hh, r, false)
        }
        FuelStage::HoseWalk => {
            let p = Path::new(vec![rear, wp, pstand]);
            let (pp, h, d) = p.at(ph.u);
            (pp, h, walk_rig(d, 0.9), true)
        }
        FuelStage::Connect | FuelStage::Monitor | FuelStage::DisWalk | FuelStage::Disconnect => {
            let hh = to_aircraft(pstand, port);
            let mut r = Rig::stand(t, 2.0);
            let reachy = match stage {
                FuelStage::Connect => 1.0,
                FuelStage::Monitor => 0.0,
                FuelStage::DisWalk => ph.u,
                _ => 1.0,
            };
            if reachy > 0.0 {
                let tl = to_local(pstand, hh, port);
                let lift = sm(reachy);
                let mut r2 = r;
                r2.j[J_TORSO] = 0.05;
                r2.reach(1, tl.lerp(Vec3::new(0.25, 1.0, -0.4), 1.0 - lift));
                r2.reach(-1, (tl + Vec3::new(-0.12, -0.12, 0.05)).lerp(Vec3::new(-0.25, 1.0, -0.4), 1.0 - lift));
                r = r2;
            } else {
                // watching the gauge: look up at the wing, hand on the deadman control
                r.j[J_HEAD] = 0.3 * (t * 0.6).sin() + 0.2;
                r.reach(1, Vec3::new(0.2, 1.05, -0.32));
                r.j[J_ELBL] = 0.9;
                r.j[J_ARML] = 0.8;
            }
            (pstand, hh, r, false)
        }
        FuelStage::HoseBack => {
            let p = Path::new(vec![rear, wp, pstand]);
            let (pp, h, d) = p.at(1.0 - ph.u);
            (pp, (h + 180.0) % 360.0, walk_rig(d, 0.9), true)
        }
        FuelStage::BondOff => {
            let p = Path::new(vec![rear, wp, bstand]);
            let u = ph.u;
            if u < 0.4 {
                let (pp, h, d) = p.at(sm(u / 0.4));
                (pp, h, walk_rig(d, 1.0), false)
            } else if u < 0.6 {
                let mut r = Rig::stand(t, 1.0);
                let hh = to_aircraft(bstand, bond);
                r.j[J_TORSO] = 0.08;
                let tl = to_local(bstand, hh, bond);
                r.reach(1, tl);
                (bstand, hh, r, false)
            } else {
                let (pp, h, d) = p.at(1.0 - sm((u - 0.6) / 0.4));
                (pp, (h + 180.0) % 360.0, walk_rig(d, 1.0), true)
            }
        }
        _ => return false,
    };
    // hand-carried hose end / cable end: right arm forward, holding the coupling
    if carry_hand {
        rig.reach(1, Vec3::new(0.2, 0.95, -0.42));
    }
    let fxf = figure(b, look, pos, hdg, &mut rig, night);
    let hand = fxf.map(|xf| hand_pos(xf, &rig, 1)).unwrap_or(pos + Vec3::new(0.0, 1.0, 0.0));

    // --- hose
    let hose_end = match stage {
        FuelStage::HoseWalk => Some(hand),
        FuelStage::Connect | FuelStage::Disconnect => Some(hand.lerp(port, ph.link)),
        FuelStage::Monitor | FuelStage::DisWalk => Some(port),
        FuelStage::HoseBack if ph.u < 0.97 => Some(hand),
        _ => None,
    };
    if let Some(e) = hose_end {
        // retract the visible length as the hose is wound back
        let slack = if stage == FuelStage::HoseBack { 1.0 - 0.0 * ph.u } else { 1.0 };
        let mut pts = hose_path(reel, e, 18, 0.35 * slack);
        if let Some(l) = pts.last_mut() {
            *l = e;
        }
        draw_polyline(b, &pts, 0.045, hose_col);
        // coupling at the end
        let dirv = (pts[pts.len() - 1] - pts[pts.len() - 3]).normalize_or_zero();
        tube(b, e - dirv * 0.22, e + dirv * 0.02, 0.06, [0.7, 0.72, 0.75], 0.35);
        tube(b, e - dirv * 0.12, e - dirv * 0.06, 0.07, [0.95, 0.75, 0.1], 0.5);
    }
    // --- bonding cable
    let cable_end = match stage {
        FuelStage::BondWalk => Some(hand),
        FuelStage::BondClip => Some(hand.lerp(bond, ph.bond)),
        FuelStage::BondBack | FuelStage::HoseWalk | FuelStage::Connect | FuelStage::Monitor | FuelStage::DisWalk | FuelStage::Disconnect | FuelStage::HoseBack => Some(bond),
        FuelStage::BondOff => {
            if ph.u < 0.5 {
                Some(bond)
            } else if ph.u < 0.97 {
                Some(hand.lerp(bond, (1.0 - (ph.u - 0.5) * 3.0).clamp(0.0, 1.0)))
            } else {
                None
            }
        }
        _ => None,
    };
    if let Some(e) = cable_end {
        let mut pts = hose_path(breel, e, 14, 0.15);
        if let Some(l) = pts.last_mut() {
            *l = e;
        }
        draw_polyline(b, &pts, 0.014, cable_col);
        if e.distance(bond) < 0.05 {
            tube(b, bond - Vec3::new(0.0, 0.0, 0.0), bond + Vec3::new(0.0, 0.08, 0.0), 0.03, [0.7, 0.7, 0.72], 0.4);
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------
//  baggage
// ---------------------------------------------------------------------------------------------------------------
pub struct Belt {
    pub lo: Vec3,
    pub hi: Vec3,
    pub hdg: f32,
}

const BELT_T: f32 = 5.0;

/// Conveyor line of the `loader_belt` model placed by `belt_xf`, clipped at the aircraft's hold-door plane.
pub fn belt_line(loader_pos: Vec3, loader_hdg: f32, tilt: f32, st: Option<&Stand>) -> (Belt, Mat4) {
    let r = loader_hdg.to_radians();
    let fwd = Vec3::new(r.sin(), 0.0, -r.cos());
    let xf = make_transform(loader_pos + fwd * 1.6 + Vec3::new(0.0, 1.45, 0.0), loader_hdg, tilt, 0.0, Vec3::ONE);
    let a = xf.transform_point3(Vec3::new(0.0, 0.1, -0.45));
    let mut c = xf.transform_point3(Vec3::new(0.0, 0.1, -5.5));
    let (mut lo, mut hi) = (a, c);
    if lo.y > hi.y {
        std::mem::swap(&mut lo, &mut hi);
    }
    if let Some(st) = st {
        // stop at the fuselage surface (distance from the aircraft centre line)
        let rad = st.fuse_r() * 0.95;
        let rel = |p: Vec3| ((p - st.pos).dot(st.r)).abs();
        if rel(hi) < rad {
            let (d0, d1) = (rel(lo), rel(hi));
            let t = ((d0 - rad) / (d0 - d1).max(1e-3)).clamp(0.0, 1.0);
            hi = lo.lerp(hi, t);
        }
    }
    c = hi;
    let _ = c;
    (Belt { lo, hi, hdg: loader_hdg }, xf)
}

/// One handler (cycle position `u`) with its suitcase.  `a` = pick-up spot, `b` = drop spot (world, y=0).
#[allow(clippy::too_many_arguments)]
pub fn bag_handler(b: &mut SceneBatches, pos: Vec3, hdg: f32, u: f32, unloading: bool, belt: &Belt, cart_top: Vec3, t: f32, seed: usize, night: f32) {
    let (stage, sub) = ground::bag_stage(u);
    let walking = matches!(stage, BagStage::Carry | BagStage::Return);
    let carrying = ground::bag_carrying(u);
    let mut rig = if walking {
        // dist walked along the leg drives the stride
        walk_rig(sub * 8.0 + if matches!(stage, BagStage::Return) { 8.0 } else { 0.0 }, 1.0)
    } else {
        Rig::stand(t, seed as f32)
    };
    // source / sink of the bag in world coordinates (cart deck <-> belt foot)
    let belt_foot = belt.lo + Vec3::new(0.0, 0.1, 0.0);
    let (src, dst) = if unloading { (belt_foot, cart_top) } else { (cart_top, belt_foot) };
    let lean_to = |rig: &mut Rig, target_w: Vec3, amount: f32| {
        let tl = to_local(pos, hdg, target_w);
        rig.j[J_TORSO] = 0.45 * amount;
        rig.reach(1, tl + Vec3::new(0.12, 0.0, 0.0));
        rig.reach(-1, tl + Vec3::new(-0.12, 0.0, 0.0));
    };
    let mut bag_pos: Option<Vec3> = None;
    let hold_pos = |rig: &Rig, xf: &Mat4| (hand_pos(*xf, rig, 1) + hand_pos(*xf, rig, -1)) * 0.5;
    match stage {
        BagStage::Pick => {
            let k = sm(sub);
            lean_to(&mut rig, src, 1.0 - k * 0.7);
            let xf0 = fig_xf(pos, hdg, 1.0, &rig);
            // rise from the pile into the arms
            let hp = hold_pos(&rig, &xf0);
            bag_pos = Some(src.lerp(hp - Vec3::new(0.0, 0.1, 0.0), k));
        }
        BagStage::Carry | BagStage::Return => {
            if carrying {
                rig.reach(1, Vec3::new(0.14, 0.92, -0.42));
                rig.reach(-1, Vec3::new(-0.14, 0.92, -0.42));
                rig.j[J_TORSO] = 0.12;
                let xf0 = fig_xf(pos, hdg, 1.0, &rig);
                bag_pos = Some(hold_pos(&rig, &xf0) - Vec3::new(0.0, 0.1, 0.0));
            }
        }
        BagStage::Place => {
            let k = sm(sub);
            lean_to(&mut rig, dst, 0.3 + 0.7 * (1.0 - (k * 2.0 - 1.0).abs()));
            let xf0 = fig_xf(pos, hdg, 1.0, &rig);
            let hp = hold_pos(&rig, &xf0) - Vec3::new(0.0, 0.1, 0.0);
            bag_pos = Some(hp.lerp(dst, sm(sub * 1.5 - 0.5)));
        }
    }
    if let Some(m) = figure(b, &LOADER, pos, hdg, &rig, night) {
        let _ = m;
        if let Some(bp) = bag_pos {
            suitcase_at(b, bp, hdg + 90.0, seed, night);
        }
    }
}

/// Suitcases riding the belt for a handler at cycle position `u`.
pub fn belt_bag(b: &mut SceneBatches, belt: &Belt, u: f32, unloading: bool, seed: usize, night: f32) {
    let tau = BELT_T / ground::BAG_CYCLE_S;
    let p = if unloading {
        let uu = if u < 0.10 { u + 1.0 } else { u };
        if uu < 1.0 - tau {
            return;
        }
        ((1.0 - uu) / tau).max(0.0)
    } else {
        let rem = (u - 0.58).rem_euclid(1.0);
        if rem > tau {
            return;
        }
        rem / tau
    };
    if p > 0.985 {
        return;
    }
    let pos = belt.lo.lerp(belt.hi, p.clamp(0.0, 1.0)) + Vec3::new(0.0, 0.08, 0.0);
    if cam_dist(pos) < R_DRAW {
        suitcase_at(b, pos, belt.hdg + 90.0, seed + 3, night);
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  chocks, marshalling, tug work
// ---------------------------------------------------------------------------------------------------------------
fn chock_model(b: &mut SceneBatches, pos: Vec3, hdg: f32, night: f32) {
    push_rigged(b, "chock", make_transform(pos, hdg, 0.0, 0.0, Vec3::splat(1.2)), &[0.0; N_JOINTS], &RAMP, None, night);
}

/// Wheel chocks + the two ramp agents who place / remove them.
pub fn chock_crew(b: &mut SceneBatches, st: &Stand, t_left: f32, t: f32, night: f32) {
    let (stage, u, on, _placing) = ground::chock_phase(t_left);
    for s in [-1.0f32, 1.0] {
        let g = st.gear(s);
        let outer = g + st.r * (s * 0.55);
        if on {
            chock_model(b, st.at(st.l * 0.045 - 0.85, s * st.track() + s * 0.0) + Vec3::ZERO, st.hdg, night);
            chock_model(b, st.at(st.l * 0.045 + 0.85, s * st.track()), st.hdg + 180.0, night);
        }
        // crew member
        let standby = st.at(st.l * 0.3, s * (st.track() + 4.2));
        let work = st.at(st.l * 0.045 - 1.7, s * (st.track() + 0.2));
        let gear_look = to_gear_dir(st, s);
        let (pos, hdg, mut rig): (Vec3, f32, Rig) = match stage {
            ChockStage::Idle => (standby, st.hdg + 180.0 - s * 40.0, Rig::stand(t, s)),
            ChockStage::Walk => {
                let p = Path::new(vec![standby, st.at(st.l * 0.1, s * (st.track() + 3.2)), work]);
                let (pp, h, d) = p.at(sm(u));
                (pp, h, walk_rig(d, 1.0))
            }
            ChockStage::Work => {
                let mut r = Rig::stand(t, s);
                let k = if u < 0.3 { u / 0.3 } else if u > 0.8 { (1.0 - u) / 0.2 } else { 1.0 };
                r.crouch(sm(k));
                let tl = to_local(work, gear_look, st.at(st.l * 0.045 - 0.85, s * st.track()) + Vec3::new(0.0, 0.1, 0.0));
                r.reach(1, tl);
                r.reach(-1, tl + Vec3::new(-0.2, 0.0, 0.0));
                (work, gear_look, r)
            }
            ChockStage::Away => {
                let p = Path::new(vec![work, st.at(st.l * 0.1, s * (st.track() + 3.2)), standby]);
                let (pp, h, d) = p.at(sm(u));
                (pp, h, walk_rig(d, 1.0))
            }
        };
        let _ = (outer, &mut rig);
        figure(b, &RAMP, pos, hdg, &rig, night);
    }
}

fn to_gear_dir(st: &Stand, s: f32) -> f32 {
    // face across the aircraft toward the wheel
    if s > 0.0 { (st.hdg + 270.0) % 360.0 } else { (st.hdg + 90.0) % 360.0 }
}

/// Marshaller guiding an aircraft `dist` metres from its stop point; `spot` is where the marshaller stands (facing the aircraft).
pub fn marshaller(b: &mut SceneBatches, look: &Look, spot: Vec3, face_hdg: f32, dist: f32, t: f32, night: f32) {
    let mut r = Rig::stand(t, 0.3);
    let osc = (t * 5.5).sin();
    if dist > 14.0 {
        // "come ahead": arms up and forward, wands beckoning
        for (ia, ie, ib, side) in [(J_ARML, J_ELBL, J_ABDL, -1.0f32), (J_ARMR, J_ELBR, J_ABDR, 1.0)] {
            r.j[ia] = 2.1;
            r.j[ib] = 0.45;
            r.j[ie] = 0.7 + 0.8 * (0.5 + 0.5 * (osc * side.signum()).max(-1.0));
        }
        r.j[J_HEAD] = 0.0;
    } else if dist > 3.5 {
        // slow down: arms low and out, patting down
        for (ia, ie, ib) in [(J_ARML, J_ELBL, J_ABDL), (J_ARMR, J_ELBR, J_ABDR)] {
            r.j[ia] = 0.25;
            r.j[ib] = 1.05;
            r.j[ie] = 0.5 + 0.45 * osc;
        }
    } else {
        // stop: wands crossed overhead
        r.j[J_ARML] = 2.9;
        r.j[J_ARMR] = 2.9;
        r.j[J_ABDL] = -0.35;
        r.j[J_ABDR] = -0.35;
        r.j[J_ELBL] = 0.1;
        r.j[J_ELBR] = 0.1;
    }
    figure(b, look, spot, face_hdg, &r, night);
}

/// Tow bar work. `coupling` goes 0 (bar lying off to the side) to 1 (pinned to the nose gear and tug).
pub fn towbar(b: &mut SceneBatches, tug_pos: Vec3, tug_hdg: f32, coupling: f32, night: f32) {
    let toward = (tug_hdg + 180.0) % 360.0; // toward the aircraft
    // tug end of the bar sits at the tug hitch, 1.9 m in front of the tug centre; the bar points at the aircraft
    let r = toward.to_radians();
    let fwd = Vec3::new(r.sin(), 0.0, -r.cos());
    let hitch = tug_pos + fwd * 2.0;
    let swing = (1.0 - sm(coupling)) * 32.0;
    // model: nose end at z=0 (spread), tug end at z=+3.2.  Place the tug end at the hitch, pointing away from the tug.
    let m = make_transform(hitch, toward + 180.0 + swing, 0.0, 0.0, Vec3::ONE) * Mat4::from_translation(Vec3::new(0.0, 0.0, -3.2));
    push_rigged(b, "towbar", m, &[0.0; N_JOINTS], &RAMP, None, night);
}

// ---------------------------------------------------------------------------------------------------------------
//  drivers
// ---------------------------------------------------------------------------------------------------------------
/// (|x|, hip y, hip z, scale) of the driver's seat in each vehicle model.
fn cab_spec(model: &str) -> Option<(f32, f32, f32, f32)> {
    // dev: DFL_SEATS=<file> with lines `model x y z scale` overrides the table below without a rebuild
    static OV: OnceLock<std::collections::HashMap<String, (f32, f32, f32, f32)>> = OnceLock::new();
    let ov = OV.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        if let Some(txt) = std::env::var("DFL_SEATS").ok().and_then(|p| std::fs::read_to_string(p).ok()) {
            for l in txt.lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() == 5 {
                    let n = |i: usize| f[i].parse::<f32>().unwrap_or(0.0);
                    m.insert(f[0].to_string(), (n(1), n(2), n(3), n(4)));
                }
            }
        }
        m
    });
    if let Some(v) = ov.get(model) {
        return Some(*v);
    }
    Some(match model {
        "car_sedan" | "car_taxi" => (0.37, 0.50, 0.12, 0.9),
        "car_suv" => (0.38, 0.62, 0.22, 0.9),
        "car_hatch" => (0.37, 0.46, 0.10, 0.9),
        "van_delivery" => (0.45, 0.98, -1.20, 1.0),
        "truck_box" => (0.5, 1.41, -2.6, 1.0),
        "bus_city" => (0.8, 1.05, -5.0, 1.0),
        "airport_shuttle_coach" => (0.8, 1.55, -5.1, 1.0),
        "tug" => (0.45, 1.08, -1.25, 1.0),
        "stair_truck" => (0.5, 1.41, -2.09, 1.0),
        "pax_bus" => (0.8, 1.1, -4.9, 1.0),
        "bag_tractor" => (0.3, 0.98, 0.3, 1.0),
        "fuel_truck" => (0.5, 1.61, -3.18, 1.0),
        "cargo_loader" => (0.45, 1.31, 1.85, 1.0),
        "toilet_truck" => (0.5, 1.51, -1.9, 1.0),
        "deice_truck" => (0.5, 1.71, -3.05, 1.0),
        "fire_truck" => (0.55, 1.86, -3.25, 1.0),
        "ambulance" => (0.45, 1.01, -1.25, 1.0),
        "shuttle_van" => (0.45, 0.98, -1.6, 1.0),
        "crew_buggy" => (0.3, 0.62, -0.1, 1.0),
        "catering_truck" => (0.5, 1.46, -2.9, 1.0),
        _ => return None,
    })
}

/// Seat a driver (with seat + steering wheel) in vehicle model `model` placed at `pos`/`hdg`.
/// `steer` -1..1 turns the wheel and the arms; `rhd` puts the driver on the right-hand side.
#[allow(clippy::too_many_arguments)]
pub fn driver(b: &mut SceneBatches, model: &str, pos: Vec3, hdg: f32, bob: f32, look: &Look, steer: f32, rhd: bool, t: f32, seed: f32, night: f32) {
    let Some((x, y, z, s)) = cab_spec(model) else { return };
    if cam_dist(pos) > R_GLASS * 1.3 {
        return;
    }
    if matches!(model, "pax_bus" | "bus_city") {
        bus_interior(b, model, pos, hdg, bob, look, rhd, t, seed, night);
        return;
    }
    let ok = BUDGET.with(|bb| {
        let v = bb.get();
        bb.set(v - 1);
        v > 0
    });
    if !ok {
        return;
    }
    let vx = make_transform(pos + Vec3::new(0.0, bob, 0.0), hdg, 0.0, 0.0, Vec3::ONE);
    // the loader's cab faces the rear (+Z): its driver looks backwards
    let rev = model == "cargo_loader";
    let sx = if rhd != rev { x } else { -x };
    let hip = Vec3::new(sx, y, z);
    let vx = if rev { vx * Mat4::from_translation(hip) * Mat4::from_rotation_y(std::f32::consts::PI) * Mat4::from_translation(-hip) } else { vx };
    // seat + wheel
    let mut jw = [0.0; N_JOINTS];
    jw[J_STEER] = steer * 1.2;
    push_rigged(b, "cab_rig", vx * Mat4::from_translation(hip) * Mat4::from_scale(Vec3::splat(s)), &jw, look, None, night);
    // figure: hip pivot at the seat point
    let mut rig = Rig::stand(t, seed);
    rig.sit();
    rig.j[J_TORSO] = 0.04;
    let wheel_c = Vec3::new(0.0, 0.40, -0.52);
    let ang = steer * 0.9;
    let grip = |side: f32| {
        // grip points on the rim, rotated about the wheel axis by the steering angle
        let a = ang + if side > 0.0 { 0.35 } else { std::f32::consts::PI - 0.35 };
        wheel_c + Vec3::new(a.cos() * 0.19, a.sin() * 0.19 * 0.76, a.sin() * 0.19 * 0.64)
    };
    // IK targets in worker-local coordinates: hip at (0,0.93,0) -> add wheel offset
    let off = Vec3::new(0.0, HIP_Y, 0.0);
    rig.reach(1, (grip(1.0) + off) / 1.0);
    rig.reach(-1, (grip(-1.0) + off) / 1.0);
    rig.j[J_HEAD] = 0.28 * (t * 0.5 + seed).sin() + steer * 0.25;
    let xf = vx * Mat4::from_translation(hip - Vec3::new(0.0, HIP_Y * s, 0.0)) * Mat4::from_scale(Vec3::splat(s));
    push_rigged(b, look.model, xf, &rig.j, look, None, night);
}

pub fn veh_model(kind: GroundVehicleKind) -> &'static str {
    match kind {
        GroundVehicleKind::PushbackTug => "tug",
        GroundVehicleKind::StairTruck => "stair_truck",
        GroundVehicleKind::PaxBus => "pax_bus",
        GroundVehicleKind::BaggageTractor => "bag_tractor",
        GroundVehicleKind::FuelTruck => "fuel_truck",
        GroundVehicleKind::CargoLoader => "cargo_loader",
        GroundVehicleKind::ToiletTruck => "toilet_truck",
        GroundVehicleKind::DeIceTruck => "deice_truck",
        GroundVehicleKind::FireTruck => "fire_truck",
        GroundVehicleKind::Ambulance => "ambulance",
        GroundVehicleKind::AirportShuttle => "shuttle_van",
        GroundVehicleKind::CrewBuggy => "crew_buggy",
    }
}

fn driver_look(kind: GroundVehicleKind) -> Look {
    match kind {
        GroundVehicleKind::PushbackTug => PUSHBACK,
        GroundVehicleKind::FuelTruck => FUELER,
        GroundVehicleKind::BaggageTractor | GroundVehicleKind::CargoLoader => LOADER,
        GroundVehicleKind::FireTruck => Look { model: "worker", vest: [0.85, 0.80, 0.55], helm: [0.9, 0.12, 0.1] },
        GroundVehicleKind::Ambulance => Look { model: "worker", vest: [0.2, 0.7, 0.35], helm: [0.95, 0.95, 0.95] },
        GroundVehicleKind::PaxBus | GroundVehicleKind::AirportShuttle => Look { model: "civ", vest: [0.15, 0.25, 0.5], helm: [0.9; 3] },
        _ => RAMP,
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  live sim crew
// ---------------------------------------------------------------------------------------------------------------
/// Everything the live ground sim does with people: seated drivers, fuelling, baggage handling, chocks, marshalling,
/// tug connection, wandering passengers / joggers.  Called once per frame after the vehicles are drawn.
pub fn sim_crew(b: &mut SceneBatches, sim: &Simulation, t: f32, night: f32) {
    let gr = &sim.ground;
    let ap = sim.current_airport();
    let rhd = ap.icao.starts_with("EG") || ap.icao.starts_with("VI") || ap.icao.starts_with("VA") || ap.icao.starts_with("VH");
    let ac_of = |id: u32| sim.aircraft.iter().find(|a| a.id == id);
    let stand_of = |a: &Aircraft| Stand::new(Vec3::new(a.pos[0], 0.0, a.pos[2]), a.heading_deg, a.aircraft_type.length_m(), a.aircraft_type.wingspan_m());

    showcase(b, t, night);
    // --- jetbridge operators
    for jb in &gr.jetbridges {
        let moving = (jb.extension - jb.target_extension).abs() > 0.001;
        if !moving && jb.extension < 0.99 {
            continue;
        }
        let f = ground::unit_fwd(jb.heading_deg);
        let r = ground::unit_rgt(jb.heading_deg);
        let ext_len = 8.0 + jb.extension * 15.0;
        let spot = Vec3::new(jb.base_pos[0] + f[0] * (ext_len + 1.0) + r[0] * 3.2, 0.0, jb.base_pos[1] + f[1] * (ext_len + 1.0) + r[1] * 3.2);
        if cam_dist(spot) < R_DRAW {
            let hd = face(spot, Vec3::new(jb.base_pos[0] + f[0] * ext_len, 0.0, jb.base_pos[1] + f[1] * ext_len));
            bridge_operator(b, spot, hd, moving, t, night);
        }
    }
    // --- vehicles: drivers, fuelling
    for v in &gr.vehicles {
        let pos = Vec3::new(v.pos[0], 0.0, v.pos[2]);
        if cam_dist(pos) > R_DRAW {
            continue;
        }
        let model = veh_model(v.kind);
        let in_use = v.assigned_aircraft_id.is_some() || v.speed_mps > 0.1 || v.job != VehJob::Idle || v.beacon_on;
        let mut seat_empty = false;
        if v.kind == GroundVehicleKind::FuelTruck && v.job == VehJob::Working {
            if let Some(a) = v.assigned_aircraft_id.and_then(ac_of) {
                let ph = ground::fuel_phase(v.dwell_s, a.turnaround_timer_s);
                seat_empty = fuel_ops(b, &stand_of(a), pos, v.heading_deg, &ph, t, night);
            }
        }
        if v.kind == GroundVehicleKind::PushbackTug && matches!(v.job, VehJob::Coupling | VehJob::Pushing | VehJob::Releasing) {
            let c = match v.job {
                VehJob::Coupling => 1.0 - (v.state_timer_s / 4.0).clamp(0.0, 1.0),
                VehJob::Releasing => (v.state_timer_s / 3.5).clamp(0.0, 1.0),
                _ => 1.0,
            };
            towbar(b, pos, v.heading_deg, c, night);
        }
        if in_use && !seat_empty {
            let steer = v.route.first().map(|wp| {
                let want = heading_to([v.pos[0], v.pos[2]], *wp);
                (((want - v.heading_deg + 540.0) % 360.0 - 180.0) / 45.0).clamp(-1.0, 1.0)
            });
            let steer = steer.unwrap_or(0.0) * if v.speed_mps > 0.2 { 1.0 } else { 0.0 } + 0.05 * (t * 0.8 + v.id as f32).sin();
            driver(b, model, pos, v.heading_deg, 0.0, &driver_look(v.kind), steer, rhd, t, v.id as f32 * 1.7, night);
        }
    }

    // --- aircraft at the gate: chocks, marshaller
    for a in &sim.aircraft {
        if a.pos[1] > 3.0 {
            continue;
        }
        let st = stand_of(a);
        match a.phase {
            FlightPhase::AtGateTurnaround => {
                if cam_dist(st.pos) < R_DRAW {
                    chock_crew(b, &st, a.turnaround_timer_s, t, night);
                }
            }
            FlightPhase::TaxiToGate => {
                // marshaller at the stop point guides the aircraft in
                if let Some(g) = ap.gate_nodes().find(|g| g.id == a.assigned_gate_id) {
                    let gp = Vec3::new(g.pos[0], 0.0, g.pos[1]);
                    let d = dist2d([a.pos[0], a.pos[2]], [gp.x, gp.z]);
                    if d < 150.0 && cam_dist(gp) < R_DRAW {
                        let fw = ground::unit_fwd(g.heading_deg);
                        let l = a.aircraft_type.length_m();
                        let spot = gp + Vec3::new(fw[0], 0.0, fw[1]) * (l * 0.5 + 4.0);
                        marshaller(b, &MARSHAL, spot, (g.heading_deg + 180.0) % 360.0, d, t, night);
                    }
                }
            }
            _ => {}
        }
    }

    // --- people
    for p in &gr.people {
        if !p.active {
            continue;
        }
        let pos = Vec3::new(p.pos[0], 0.0, p.pos[2]);
        if cam_dist(pos) > R_DRAW {
            continue;
        }
        match p.role {
            PersonRole::BaggageHandler => {
                let Some(tr) = gr.vehicles.iter().find(|v| v.id == p.owner) else { continue };
                let Some(l) = tr.assigned_aircraft_id.and_then(|id| gr.vehicles.iter().find(|v| v.kind == GroundVehicleKind::CargoLoader && v.assigned_aircraft_id == Some(id))) else { continue };
                let a = tr.assigned_aircraft_id.and_then(ac_of);
                let st = a.map(stand_of);
                let tilt = (l.lift_height_m / 2.9) * 17.0;
                let (belt, _) = belt_line(Vec3::new(l.pos[0], 0.0, l.pos[2]), l.heading_deg, tilt, st.as_ref());
                let u = ground::bag_u(p.walk_phase, p.slot);
                let cart = tr.carts[0];
                let rg = ground::unit_rgt(tr.heading_deg);
                let cart_top = Vec3::new(cart[0] - rg[0] * 0.55, 1.1, cart[1] - rg[1] * 0.55);
                bag_handler(b, pos, p.heading_deg, u, tr.unloading, &belt, cart_top, t, p.id as usize, night);
                belt_bag(b, &belt, u, tr.unloading, p.id as usize, night);
            }
            PersonRole::PushbackCrew => {
                let Some(tug) = gr.vehicles.iter().find(|v| v.id == p.owner) else { continue };
                let mut rig = if tug.speed_mps > 0.15 { walk_rig(p.walk_phase / std::f32::consts::TAU * 1.45, 1.0) } else { Rig::stand(t, p.id as f32) };
                if tug.job == VehJob::Releasing {
                    // salute / wave to the flight deck
                    rig.j[J_ARMR] = 2.5;
                    rig.j[J_ABDR] = 0.3;
                    rig.j[J_ELBR] = 0.3 + 0.5 * (t * 9.0).sin();
                } else if tug.job == VehJob::Coupling {
                    let k = (1.0 - tug.state_timer_s / 4.0).clamp(0.0, 1.0);
                    if (0.35..0.85).contains(&k) {
                        rig.crouch(0.8);
                        rig.reach(1, Vec3::new(0.15, 0.3, -0.5));
                    }
                }
                figure(b, &PUSHBACK, pos, p.heading_deg + 90.0, &rig, night);
            }
            PersonRole::RampMarshal => {
                let rig = Rig::stand(t, p.id as f32);
                figure(b, &RAMP, pos, p.heading_deg, &rig, night);
            }
            PersonRole::KiteFlyer => {}
            _ => {
                // stride follows the actual speed; standing (pausing at the end of a leg) blends to the idle rig
                let k = (p.speed / 0.4).clamp(0.0, 1.0);
                let walk = Rig::walk(p.walk_phase * 2.0, (p.speed / 1.3).clamp(0.25, 1.15));
                let rig = if k >= 0.999 { walk } else { lerp_rig(&Rig::stand(t, p.id as f32), &walk, k) };
                let look = if p.role == PersonRole::Passenger { civ_look(p.id) } else { Look { model: "civ", vest: p.shirt_rgb, helm: [0.9; 3] } };
                figure(b, &look, pos, p.heading_deg, &rig, night);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  decorative gate fleet (real airports): a full synthetic turnaround loop per parked aircraft
// ---------------------------------------------------------------------------------------------------------------
pub fn gate_stand_ops(b: &mut SceneBatches, st: &Stand, h: u32, t: f32, night: f32, rhd: bool) {
    // dev: DFL_CREW_T=<seconds> shifts the decorative loop so a given phase can be screenshotted
    static OFF: OnceLock<f32> = OnceLock::new();
    let t = t + *OFF.get_or_init(|| std::env::var("DFL_CREW_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0));
    static NDBG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if std::env::var("DFL_CREWDBG").is_ok() && NDBG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 60 {
        eprintln!("stand {:.0},{:.0} hdg {:.0} h {} loader {} fuel {} tug {} cater {}", st.pos.x, st.pos.z, st.hdg, h, h % 3 != 0, h % 2 == 1, h % 5 == 0, h % 4 == 2);
    }
    let cyc = 84.0;
    let tau = (t + (h % 97) as f32 * 0.87) % cyc;
    let t_left = (75.0 - tau).max(0.0);
    let dwell = (tau - 4.0).max(0.0);
    let l = st.l;
    let near = cam_dist(st.pos) < R_DRAW;
    let hdg = st.hdg;

    // cones around the aircraft
    for (a, sd) in [(l * 0.5 + 2.5, 3.0), (-l * 0.5 - 2.0, 0.0), (-l * 0.03, st.span * 0.5 + 1.5), (-l * 0.03, -st.span * 0.5 - 1.5)] {
        let c = st.at(a, sd);
        b.push(MeshKind::Cone, inst(make_transform(c + Vec3::new(0.0, 0.35, 0.0), 0.0, 0.0, 0.0, Vec3::new(0.32, 0.7, 0.32)), [1.0, 0.38, 0.06], 1.0, [0.0; 3], 0.0, 0.6, 0.0, 0.0, false), false);
    }
    if near {
        chock_crew(b, st, t_left, t, night);
    }
    // marshaller guides the aircraft in at the start of the loop, then waits at the nose with the headset on
    if near && t_left > 4.0 {
        if tau < 5.0 {
            marshaller(b, &MARSHAL, st.at(l * 0.5 + 6.0, 0.0), (hdg + 180.0) % 360.0, (5.0 - tau) * 3.0, t, night);
        } else {
            let rig = Rig::stand(t, h as f32);
            figure(b, &RAMP, st.at(l * 0.5 + 5.0, 3.5), (hdg + 200.0) % 360.0, &rig, night);
        }
    }
    // pushback tug waiting at the nose, driver in the cab, tow bar lying ready
    if h % 5 == 0 {
        let tp = st.at(l * 0.5 + 4.2, 0.0);
        push_veh_model(b, "tug", tp, hdg + 180.0);
        if near {
            towbar(b, tp, hdg + 180.0, if t_left < 10.0 { 1.0 } else { 0.0 }, night);
            driver(b, "tug", tp, hdg + 180.0, 0.0, &PUSHBACK, 0.05 * (t * 0.7).sin(), rhd, t, h as f32, night);
        }
    }
    // starboard hold: loader + belt + bag cart train + handlers
    if h % 3 != 0 {
        let loader_pos = st.at(-l * 0.16, l * 0.048 + 5.4);
        let lh = (hdg + 270.0) % 360.0;
        push_veh_model(b, "cargo_loader", loader_pos, lh);
        let tilt = 15.0;
        let (belt, belt_xf) = belt_line(loader_pos, lh, tilt, Some(st));
        crate::render::scene::push_model(b, "loader_belt", belt_xf, None, &crate::render::scene::Pose::STATIC, 0.0);
        let tractor = st.at(-l * 0.16 + 9.5, l * 0.048 + 16.5);
        push_veh_model(b, "bag_tractor", tractor, hdg);
        let cap = if l > 55.0 { 36 } else { 22 };
        let unl = ground::unloading(t_left);
        let bags = if t_left > 66.0 {
            0
        } else if unl {
            (cap as f32 * (66.0 - t_left) / (66.0 - ground::BAG_SWITCH_T)) as i32
        } else if t_left > 8.0 {
            (cap as f32 * (t_left - 8.0) / (ground::BAG_SWITCH_T - 8.0)) as i32
        } else {
            0
        };
        let mut left = bags;
        let f = st.f;
        for c in 1..=3 {
            let cp = tractor - f * (c as f32 * 3.9);
            push_veh_model(b, "bag_cart", cp, hdg);
            if near {
                let n = left.clamp(0, 12);
                left -= 12;
                for k in 0..n {
                    let lx = ((k % 2) as f32 - 0.5) * 0.85;
                    let lz = (((k / 2) % 2) as f32 - 0.5) * 1.1;
                    let p = cp + Vec3::new(st.r.x * lx + f.x * lz, 1.0 + (k / 4) as f32 * 0.46, st.r.z * lx + f.z * lz);
                    suitcase_at(b, p, (k * 37) as f32 % 20.0 + hdg, k as usize + c as usize + h as usize, night);
                }
            }
        }
        if near {
            driver(b, "bag_tractor", tractor, hdg, 0.0, &LOADER, 0.0, rhd, t, h as f32 + 2.0, night);
            driver(b, "cargo_loader", loader_pos, lh, 0.0, &LOADER, 0.0, rhd, t, h as f32 + 4.0, night);
            if t_left > 8.0 && t_left < 67.0 {
                let cart_pt = tractor - f * 3.9 - st.r * 1.6;
                let fp = ground::bag_foot_at([loader_pos.x, loader_pos.z], lh);
                let foot = Vec3::new(fp[0], 0.0, fp[1]);
                let cart_top = cart_pt + st.r * 1.0 + Vec3::new(0.0, 1.1, 0.0);
                for k in 0..2u8 {
                    let u = ground::bag_u(tau, k);
                    let (stage, sub) = ground::bag_stage(u);
                    let (a, bb) = if unl { (foot, cart_pt) } else { (cart_pt, foot) };
                    let (from, to, s) = match stage {
                        BagStage::Pick => (a, a, 0.0),
                        BagStage::Carry => (a, bb, sub),
                        BagStage::Place => (bb, bb, 1.0),
                        BagStage::Return => (bb, a, sub),
                    };
                    let se = s * s * (3.0 - 2.0 * s);
                    let pp = from.lerp(to, se);
                    let moving = matches!(stage, BagStage::Carry | BagStage::Return);
                    let hh = if moving { face(from, to) } else { face(pp, if matches!(stage, BagStage::Place) { loader_pos } else { cart_top }) };
                    bag_handler(b, pp, hh, u, unl, &belt, cart_top, t, h as usize + k as usize, night);
                    belt_bag(b, &belt, u, unl, h as usize + k as usize, night);
                }
            }
        }
    }
    // fuel truck + fueler
    if h % 2 == 1 {
        let ft = st.truck_spot();
        let fh = (hdg + 180.0) % 360.0;
        push_veh_model(b, "fuel_truck", ft, fh);
        if near {
            let ph = ground::fuel_phase(dwell, t_left);
            let empty = fuel_ops(b, st, ft, fh, &ph, t, night);
            if !empty {
                driver(b, "fuel_truck", ft, fh, 0.0, &FUELER, 0.0, rhd, t, h as f32 + 6.0, night);
            }
        }
    }
    // catering truck at the forward left door: box lifts to the sill, trolleys go across the bridge
    if h % 4 == 2 {
        let lift = sm((tau - 8.0) / 4.0) * (1.0 - sm((tau - 40.0) / 4.0));
        let u = ((tau * 0.14) % 1.0).clamp(0.0, 1.0);
        catering(b, st, lift, u, t, rhd, night);
    }
    // cleaner emptying bags from the aft door after the cabin is cleared
    if near && (h >> 3) % 2 == 0 && t_left > 8.0 && t_left < 44.0 {
        cleaner(b, st, (tau * 0.07) % 1.0, t, night);
    }
    // bridge operator: guides the bridge in at the start of the turnaround and out again before pushback
    if near && l > 30.0 {
        let diam = (l * 0.095).clamp(1.6, 7.2);
        let door = st.at(l * 0.27, -(diam * 0.5 + 0.35));
        let spot = door - st.r * 4.2 + st.f * 1.5;
        let moving = tau < 6.0 || (t_left < 10.0 && t_left > 1.0);
        bridge_operator(b, spot, face(spot, door), moving, t, night);
    }
}

/// Distance helper used by the road-traffic hook.
pub fn near_cam(p: Vec3, r: f32) -> bool {
    cam_dist(p) < r
}

pub fn road_driver(b: &mut SceneBatches, model: &str, pos: Vec3, hdg: f32, bob: f32, t: f32, seed: u32, rhd: bool, night: f32) {
    driver(b, model, pos, hdg, bob, &civ_look(seed), 0.0, rhd, t, seed as f32 * 0.37, night);
}

// ---------------------------------------------------------------------------------------------------------------
//  bus interiors: the bus bodies are solid, so the windows get painted-on seats, passengers and a driver that sit
//  just outside the (clear) glass; seen through the windows they read as a lit interior.
// ---------------------------------------------------------------------------------------------------------------
fn decal(b: &mut SceneBatches, vx: &Mat4, local: Vec3, size: Vec3, col: [f32; 3], emissive: f32) {
    let m = *vx * Mat4::from_translation(local) * Mat4::from_scale(size);
    b.push(MeshKind::Box, inst(m, col, 1.0, [col[0], col[1], col[2]], emissive, 0.8, 0.0, 0.0, false), false);
}

fn person_decal(b: &mut SceneBatches, vx: &Mat4, x: f32, y: f32, z: f32, sx: f32, seed: u32, standing: bool) {
    let shirt = civ_look(seed).vest;
    let skin = [0.80, 0.62, 0.50];
    let hair = [0.12, 0.09, 0.07];
    let o = sx * 0.004;
    let tall = if standing { 0.95 } else { 0.55 };
    decal(b, vx, Vec3::new(x + o, y, z), Vec3::new(0.012, tall, 0.42), shirt, 0.0);
    decal(b, vx, Vec3::new(x + o * 2.0, y + tall * 0.5 + 0.16, z), Vec3::new(0.012, 0.26, 0.2), skin, 0.0);
    decal(b, vx, Vec3::new(x + o * 3.0, y + tall * 0.5 + 0.27, z), Vec3::new(0.012, 0.09, 0.21), hair, 0.0);
}

pub fn bus_interior(b: &mut SceneBatches, model: &str, pos: Vec3, hdg: f32, bob: f32, look: &Look, rhd: bool, t: f32, seed: f32, night: f32) {
    let vx = make_transform(pos + Vec3::new(0.0, bob, 0.0), hdg, 0.0, 0.0, Vec3::ONE);
    let _ = (t, night);
    let seed_u = seed.to_bits() ^ 0x9e37;
    // (side x, z positions, y centre, height, width) of window bays
    let (xw, y0, y1, wz, left, right): (f32, f32, f32, f32, Vec<f32>, Vec<f32>) = if model == "pax_bus" {
        (1.426, 1.62, 2.68, 1.3, vec![-4.4, -3.0, -1.6, 3.6, 5.0], vec![-4.4, -3.0, -1.6, 3.6, 5.0])
    } else {
        (1.296, 1.45, 2.85, 1.05, vec![-4.6, -3.45, -2.3, -1.15, 0.0, 1.15, 2.4, 3.55, 4.7], vec![-2.5, -1.35, 2.4, 3.55, 4.7])
    };
    let yc = (y0 + y1) * 0.5;
    let h = y1 - y0;
    for (sx, zs) in [(-1.0f32, &left), (1.0, &right)] {
        for (k, &z) in zs.iter().enumerate() {
            let x = sx * xw;
            // lit back wall + ceiling strip + seat back
            decal(b, &vx, Vec3::new(x, yc, z), Vec3::new(0.01, h * 0.96, wz * 0.96), [0.16, 0.17, 0.20], 0.0);
            decal(b, &vx, Vec3::new(x + sx * 0.003, y1 - 0.07, z), Vec3::new(0.01, 0.1, wz * 0.96), [0.85, 0.88, 0.95], 0.6);
            decal(b, &vx, Vec3::new(x + sx * 0.004, y0 + 0.2, z), Vec3::new(0.01, 0.34, wz * 0.9), [0.14, 0.2, 0.36], 0.0);
            let hsh = hash_u(seed_u.wrapping_add(k as u32 * 31 + if sx > 0.0 { 7 } else { 0 }));
            if hsh % 5 != 0 {
                person_decal(b, &vx, x, y0 + 0.5, z + ((hsh >> 4) % 5) as f32 * 0.07 - 0.14, sx, hsh >> 8, false);
            }
            if hsh % 7 == 1 && wz > 1.2 {
                person_decal(b, &vx, x, y0 + 0.55, z + 0.5, sx, hsh >> 12, false);
            }
        }
    }
    // driver at the windscreen, hands on the wheel
    let (zf, xd, yd) = if model == "pax_bus" { (-5.745, 0.8, 1.95) } else { (-6.02, 0.8, 1.85) };
    let dx = if rhd { xd } else { -xd };
    person_decal_front(b, &vx, dx, yd, zf, look.vest);
}

fn person_decal_front(b: &mut SceneBatches, vx: &Mat4, x: f32, y: f32, z: f32, shirt: [f32; 3]) {
    decal(b, vx, Vec3::new(x, y, z), Vec3::new(0.52, 0.62, 0.012), shirt, 0.0);
    decal(b, vx, Vec3::new(x, y + 0.45, z - 0.003), Vec3::new(0.22, 0.27, 0.012), [0.80, 0.62, 0.50], 0.0);
    decal(b, vx, Vec3::new(x, y + 0.6, z - 0.004), Vec3::new(0.23, 0.1, 0.012), [0.12, 0.09, 0.07], 0.0);
    decal(b, vx, Vec3::new(x, y - 0.1, z - 0.006), Vec3::new(0.44, 0.05, 0.02), [0.05, 0.05, 0.06], 0.0);
}

fn hash_u(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

// ---------------------------------------------------------------------------------------------------------------
//  jetbridge operator, catering, cleaning
// ---------------------------------------------------------------------------------------------------------------
/// Bridge operator beside the door: guides the bridge in / out with beckoning arms, otherwise stands by with a radio.
pub fn bridge_operator(b: &mut SceneBatches, spot: Vec3, face_hdg: f32, moving: bool, t: f32, night: f32) {
    if moving {
        marshaller(b, &RAMP, spot, face_hdg, 20.0, t, night);
    } else {
        let mut rig = Rig::stand(t, 3.3);
        rig.reach(1, Vec3::new(0.12, 1.3, -0.2)); // radio at the shoulder
        figure(b, &RAMP, spot, face_hdg, &rig, night);
    }
}

/// Catering truck with raised box at the forward-left door, a caterer guiding galley trolleys across the bridge.
/// `lift` 0..1 box height, `u` 0..1 trolley cycle.
pub fn catering(b: &mut SceneBatches, st: &Stand, lift: f32, u: f32, t: f32, rhd: bool, night: f32) {
    let l = st.l;
    let cp = st.at(l * 0.2, -(st.fuse_r() + 5.3));
    let ch = (st.hdg + 270.0) % 360.0; // rear (+z, the bridge end) faces the aircraft
    push_veh_model(b, "catering_truck", cp, ch);
    let rise = lift * 1.15;
    let tx = make_transform(cp, ch, 0.0, 0.0, Vec3::ONE);
    crate::render::scene::push_model(b, "catering_box", tx * Mat4::from_translation(Vec3::new(0.0, rise, 0.0)), None, &crate::render::scene::Pose::STATIC, night);
    if rise > 0.05 {
        for sx in [-0.95f32, 0.95] {
            tube(b, tx.transform_point3(Vec3::new(sx, 1.1, 1.3)), tx.transform_point3(Vec3::new(sx, 1.95 + rise, 1.3)), 0.06, [0.6, 0.62, 0.66], 0.4);
        }
    }
    if cam_dist(cp) > R_DRAW {
        return;
    }
    driver(b, "catering_truck", cp, ch, 0.0, &CATERING, 0.0, rhd, t, st.l, night);
    if lift > 0.95 {
        // trolley rolls from the box over the bridge into the aircraft door; caterer steadies it
        let z = 4.05 + u * 1.0;
        let floor = 2.28 + rise;
        if u < 0.92 {
            let tw = tx.transform_point3(Vec3::new(0.0, floor, z));
            push_rigged(b, "trolley", make_transform(tw, ch + 90.0, 0.0, 0.0, Vec3::ONE), &[0.0; N_JOINTS], &CATERING, None, night);
        }
        let wpos = tx.transform_point3(Vec3::new(0.75, floor, 4.35));
        let mut rig = Rig::stand(t, 5.0);
        let tz = tx.transform_point3(Vec3::new(0.0, floor + 0.95, z));
        let hdg = face(wpos, tz);
        let tl = to_local(wpos, hdg, tz);
        rig.reach(1, tl + Vec3::new(0.1, 0.0, 0.0));
        rig.reach(-1, tl + Vec3::new(-0.1, 0.0, 0.0));
        figure(b, &CATERING, wpos, hdg, &rig, night);
    }
}

/// Cleaner carrying a rubbish bag from the aft door to a bin cart and back (cycle position `u` 0..1).
pub fn cleaner(b: &mut SceneBatches, st: &Stand, u: f32, t: f32, night: f32) {
    let door = st.at(-st.l * 0.33, -(st.fuse_r() + 0.9));
    let bin = st.at(-st.l * 0.33 - 6.5, -(st.fuse_r() + 3.2));
    push_veh_model(b, "bag_cart", bin + (door - bin).normalize_or_zero() * 0.0 + Vec3::new(0.0, 0.0, 0.0) * 0.0 + st.f * -2.0, st.hdg + 90.0);
    let (pos, hdg, rig, carrying): (Vec3, f32, Rig, bool) = if u < 0.5 {
        let (p, h, d) = Path::new(vec![door, bin]).at(sm(u / 0.5));
        let mut r = walk_rig(d, 0.9);
        r.reach(1, Vec3::new(0.18, 0.55, -0.25));
        (p, h, r, true)
    } else if u < 0.58 {
        let mut r = Rig::stand(t, 1.5);
        r.j[J_TORSO] = 0.3;
        (bin, face(bin, bin - st.f * 2.0), r, false)
    } else {
        let (p, h, d) = Path::new(vec![bin, door]).at(sm((u - 0.58) / 0.42));
        (p, h, walk_rig(d, 0.9), false)
    };
    if let Some(xf) = figure(b, &CLEANER, pos, hdg, &rig, night) {
        if carrying {
            let hp = hand_pos(xf, &rig, 1) - Vec3::new(0.0, 0.18, 0.0);
            b.push(MeshKind::ChamferBox, inst(make_transform(hp, hdg, 0.0, 0.0, Vec3::new(0.34, 0.42, 0.3)), [0.04, 0.04, 0.05], 1.0, [0.0; 3], 0.0, 0.5, 0.0, 0.0, false), false);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  dev showcase: DFL_CREW_SHOW=<x>,<z> lines up every vehicle with its driver at that spot (cars in a second row)
// ---------------------------------------------------------------------------------------------------------------
pub fn showcase(b: &mut SceneBatches, t: f32, night: f32) {
    let Some(v) = std::env::var("DFL_CREW_SHOW").ok().map(|s| s.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<_>>()) else { return };
    if v.len() < 2 {
        return;
    }
    let heavy = ["tug", "stair_truck", "pax_bus", "bag_tractor", "fuel_truck", "cargo_loader", "toilet_truck", "deice_truck", "fire_truck", "ambulance", "shuttle_van", "crew_buggy", "catering_truck"];
    let cars = ["car_sedan", "car_suv", "car_hatch", "car_taxi", "van_delivery", "truck_box", "bus_city"];
    for (row, list, gap) in [(0.0f32, &heavy[..], 9.0f32), (16.0, &cars[..], 8.0)] {
        for (i, m) in list.iter().enumerate() {
            let pos = Vec3::new(v[0] + i as f32 * gap, 0.0, v[1] + row);
            let car = row > 0.0;
            if car {
                let paint = [0.7, 0.1, 0.1];
                let lv = crate::render::scene::Livery { primary: paint, secondary: paint, tail: paint, pattern: 0 };
                set_glass_clear(true);
                crate::render::scene::push_model(b, m, make_transform(pos, 0.0, 0.0, 0.0, Vec3::ONE), Some(&lv), &crate::render::scene::Pose::STATIC, night);
                set_glass_clear(false);
                driver(b, m, pos, 0.0, 0.0, &civ_look(i as u32 + 2), 0.0, false, t, i as f32, night);
            } else {
                push_veh_model(b, m, pos, 0.0);
                if *m == "catering_truck" {
                    crate::render::scene::push_model(b, "catering_box", make_transform(pos, 0.0, 0.0, 0.0, Vec3::ONE), None, &crate::render::scene::Pose::STATIC, night);
                }
                let look = match *m {
                    "pax_bus" | "shuttle_van" => civ_look(3),
                    _ => RAMP,
                };
                driver(b, m, pos, 0.0, 0.0, &look, 0.0, false, t, i as f32, night);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
//  terminal passengers: the same articulated `civ` rig, dressed per person (shirt / trousers / skin / hair / shoes), seated
//  or standing or walking.  Near passengers use the full rig; further away they collapse into four boxes.
// ---------------------------------------------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaxPose {
    Stand,
    Phone,
    Sit,
    Walk,
}

const PAX_SHIRT: [[f32; 3]; 14] = [
    [0.86, 0.86, 0.88],
    [0.14, 0.22, 0.46],
    [0.62, 0.14, 0.13],
    [0.18, 0.40, 0.28],
    [0.78, 0.70, 0.52],
    [0.10, 0.10, 0.13],
    [0.82, 0.44, 0.10],
    [0.45, 0.46, 0.52],
    [0.30, 0.52, 0.74],
    [0.70, 0.62, 0.78],
    [0.92, 0.80, 0.22],
    [0.34, 0.22, 0.16],
    [0.55, 0.12, 0.34],
    [0.95, 0.92, 0.88],
];
const PAX_TROUSERS: [[f32; 3]; 7] = [
    [0.10, 0.11, 0.16],
    [0.20, 0.26, 0.40],
    [0.30, 0.27, 0.22],
    [0.12, 0.12, 0.12],
    [0.52, 0.46, 0.36],
    [0.38, 0.40, 0.44],
    [0.16, 0.20, 0.30],
];
const PAX_SKIN: [[f32; 3]; 6] = [[0.86, 0.66, 0.54], [0.72, 0.52, 0.40], [0.52, 0.36, 0.27], [0.36, 0.24, 0.18], [0.92, 0.74, 0.62], [0.78, 0.58, 0.44]];
const PAX_HAIR: [[f32; 3]; 6] = [[0.07, 0.06, 0.05], [0.24, 0.15, 0.08], [0.50, 0.38, 0.20], [0.62, 0.60, 0.58], [0.12, 0.08, 0.05], [0.34, 0.12, 0.06]];

thread_local! {
    static PAX_FULL: Cell<i32> = const { Cell::new(0) };
    static PAX_LOW: Cell<i32> = const { Cell::new(0) };
    static PAX_SCALE: Cell<f32> = const { Cell::new(0.0) };
}

/// Override the height scale of the next terminal passengers (children); 0 restores the per-person random scale.
pub fn set_pax_scale(s: f32) {
    PAX_SCALE.with(|c| c.set(s));
}

/// Reset the per-frame passenger budgets (full-rig figures / low-poly figures).
pub fn pax_begin_frame(full: i32, low: i32) {
    PAX_FULL.with(|c| c.set(full));
    PAX_LOW.with(|c| c.set(low));
}

fn pax_rig(pose: PaxPose, t: f32, seed: f32, phase: f32) -> Rig {
    match pose {
        PaxPose::Stand => Rig::stand(t, seed),
        PaxPose::Phone => {
            let mut r = Rig::stand(t, seed);
            r.reach(1, Vec3::new(0.10, 1.34, -0.30));
            r.j[J_HEAD] = 0.0;
            r
        }
        PaxPose::Walk => Rig::walk(phase, 0.9),
        PaxPose::Sit => {
            let mut r = Rig::blank();
            r.sit();
            r.dy = -0.46;
            r.j[J_TORSO] = 0.04;
            r.j[J_HEAD] = 0.30 * (t * 0.31 + seed).sin() * (t * 0.13 + seed * 1.7).sin();
            if (seed as u32) % 3 == 0 {
                r.reach(1, Vec3::new(0.10, 1.05, -0.30));
                r.reach(-1, Vec3::new(-0.12, 0.66, -0.30));
            } else {
                r.reach(-1, Vec3::new(-0.13, 0.66, -0.32));
                r.reach(1, Vec3::new(0.13, 0.66, -0.32));
            }
            r
        }
    }
}

/// One terminal passenger at `pos` (floor level) facing `hdg` (degrees, 0 = north / -z).  Returns false when over budget.
pub fn pax(b: &mut SceneBatches, pos: Vec3, hdg: f32, pose: PaxPose, seed: u32, t: f32, phase: f32, night: f32) -> bool {
    let d = cam_dist(pos);
    let h = hash_u(seed.wrapping_mul(2654435761).wrapping_add(11));
    let sc = PAX_SCALE.with(|c| c.get()).max(0.0);
    let sc = if sc > 0.01 { sc } else { 0.90 + (h & 0xff) as f32 / 255.0 * 0.17 };
    let shirt = PAX_SHIRT[(h >> 8) as usize % PAX_SHIRT.len()];
    let trou = PAX_TROUSERS[(h >> 12) as usize % PAX_TROUSERS.len()];
    let skin = PAX_SKIN[(h >> 16) as usize % PAX_SKIN.len()];
    let hair = PAX_HAIR[(h >> 20) as usize % PAX_HAIR.len()];
    let sneaker = if (h >> 24) & 3 == 0 { [0.88, 0.88, 0.90] } else { [0.08, 0.08, 0.09] };
    let full = d < 55.0 && PAX_FULL.with(|c| {
        let v = c.get();
        c.set(v - 1);
        v > 0
    });
    if full {
        let rig = pax_rig(pose, t, (h & 0xffff) as f32 * 0.01, phase);
        let xf = fig_xf(pos, hdg, sc, &rig);
        if let Some(md) = models::get("civ") {
            for part in &md.parts {
                let m = if part.chain.is_empty() { xf } else { xf * chain_xf(&part.chain, &rig.j) };
                // `tools/people.py` slots: vest = shirt, helm = trousers; skin_N / hair_<colour>[_u] / shoe_leather are re-tinted per
                // person; everything else (eyes, lips, belt, lanyard, glasses, headset, jeans ...) keeps its authored colour
                let base = match part.slot.as_str() {
                    "vest" => shirt,
                    "helm" | "trousers" => trou,
                    "skin" | "glove" => skin,
                    "hair" => hair,
                    "boots" | "shoe_leather" => sneaker,
                    s if s.starts_with("skin_") => skin,
                    s if s.starts_with("hair_") && s.ends_with("_u") => [hair[0] * 0.45, hair[1] * 0.45, hair[2] * 0.45],
                    s if s.starts_with("hair_") => hair,
                    _ => part.base,
                };
                b.push_idx(
                    part.kind,
                    InstanceRaw {
                        model: m.to_cols_array_2d(),
                        base_color_alpha: [base[0], base[1], base[2], 1.0],
                        emissive_rgb_str: [0.0, 0.0, 0.0, 0.0],
                        material_params: [part.rough, part.metal, 0.0, 0.0],
                        tex_params: part.tex_params(0, 0.0),
                    },
                    false,
                );
            }
        }
        let _ = night;
        return true;
    }
    if d > 420.0 {
        return false;
    }
    let ok = PAX_LOW.with(|c| {
        let v = c.get();
        c.set(v - 1);
        v > 0
    });
    if !ok {
        return false;
    }
    // low-poly: trousers / shirt / head boxes (seated: thighs forward)
    let sit = pose == PaxPose::Sit;
    let f = Vec3::new(hdg.to_radians().sin(), 0.0, -hdg.to_radians().cos());
    let leg_h = if sit { 0.46 } else { 0.90 } * sc;
    let torso_y = if sit { 0.46 } else { 0.90 } * sc;
    let mut put = |kind: MeshKind, c: Vec3, size: Vec3, rgb: [f32; 3]| {
        b.push(kind, inst(make_transform(c, hdg, 0.0, 0.0, size), rgb, 1.0, [0.0; 3], 0.0, 0.8, 0.0, 0.0, false), false);
    };
    if sit {
        put(MeshKind::Box, pos + Vec3::new(0.0, 0.52 * sc, 0.0) + f * 0.20 * sc, Vec3::new(0.34, 0.16, 0.50) * sc, trou);
        put(MeshKind::Box, pos + Vec3::new(0.0, 0.24 * sc, 0.0) + f * 0.40 * sc, Vec3::new(0.30, 0.46, 0.15) * sc, trou);
    } else {
        put(MeshKind::Box, pos + Vec3::new(0.0, leg_h * 0.5, 0.0), Vec3::new(0.34, leg_h, 0.20) * sc, trou);
    }
    put(MeshKind::Box, pos + Vec3::new(0.0, torso_y + 0.30 * sc, 0.0), Vec3::new(0.44, 0.62, 0.24) * sc, shirt);
    put(MeshKind::Cylinder, pos + Vec3::new(0.0, torso_y + 0.72 * sc, 0.0), Vec3::new(0.20, 0.24, 0.20) * sc, skin);
    put(MeshKind::Cylinder, pos + Vec3::new(0.0, torso_y + 0.79 * sc, 0.0), Vec3::new(0.215, 0.14, 0.215) * sc, hair);
    true
}

// ---------------------------------------------------------------------------------------------------------------
//  tower watch team (articulated `staff_*` models, behaviour in `sim/colwork.rs`)
// ---------------------------------------------------------------------------------------------------------------
fn lerp_rig(a: &Rig, b: &Rig, k: f32) -> Rig {
    let mut r = Rig::blank();
    for i in 0..N_JOINTS {
        r.j[i] = a.j[i] + (b.j[i] - a.j[i]) * k;
    }
    r.dy = a.dy + (b.dy - a.dy) * k;
    r
}

/// Pose of a colleague from its work state.  `t` is real time in seconds, `seed` de-synchronises the idle sway.
pub fn colleague_rig(c: &crate::sim::tower::Colleague, t: f32) -> Rig {
    use crate::sim::colwork::ColPose as P;
    let seed = c.name.len() as f32 * 1.7;
    let w = c.pose_t;
    // standing base for the current action
    let mut stand = match c.pose {
        P::Walk => {
            // stride amplitude follows the actual speed: a shuffle when turning on the spot / starting, a full
            // stride at pace; blended with the standing rig so stopping never snaps
            let amp = (c.speed / 1.2).clamp(0.22, 1.08);
            let walk = Rig::walk(c.walk_phase, amp);
            let k = (c.speed / 0.35).clamp(0.0, 1.0);
            let base = Rig::stand(t, seed);
            if k >= 0.999 {
                walk
            } else {
                // turning on the spot still lifts the feet a little
                lerp_rig(&base, &walk, 0.45 + 0.55 * k)
            }
        }
        _ => Rig::stand(t, seed),
    };
    stand.j[J_HEAD] += c.glance;
    match c.pose {
        P::Walk | P::Stand => {}
        P::Read => {
            stand.j[J_TORSO] = 0.10;
            stand.reach(-1, Vec3::new(-0.16, 1.12, -0.34));
            stand.reach(1, Vec3::new(0.10, 1.05 + 0.03 * (w * 0.8).sin().max(0.0), -0.36));
            stand.j[J_HEAD] = 0.25 * (w * 0.5 + seed).sin();
        }
        P::Gesture => {
            stand.j[J_HEAD] = 0.15 * (w * 0.7 + seed).sin();
            stand.reach(1, Vec3::new(0.26 + 0.08 * (w * 1.9).sin(), 1.22 + 0.06 * (w * 1.3).cos(), -0.38));
            stand.reach(-1, Vec3::new(-0.16, 1.02, -0.28));
        }
        P::Sip => {
            // 0-4.5 s: hold the cup under the spout; then sip, lower, sip again
            let cyc = (w % 9.0) / 9.0;
            let sip = sm((cyc - 0.5) / 0.1) * (1.0 - sm((cyc - 0.72) / 0.1)) + sm((cyc - 0.82) / 0.05) * (1.0 - sm((cyc - 0.94) / 0.05));
            let cup = Vec3::new(0.14, 1.12, -0.40).lerp(Vec3::new(0.03, 1.50, -0.20), sip);
            stand.reach(1, cup);
            stand.reach(-1, Vec3::new(-0.20, 1.02, -0.30));
            stand.j[J_HEAD] = -0.2 * (1.0 - sip);
        }
        P::Rack => {
            stand.j[J_TORSO] = 0.12;
            let pk = 0.5 + 0.5 * (w * 0.9).sin();
            stand.reach(1, Vec3::new(0.10 + 0.08 * pk, 1.36 - 0.18 * pk, -0.54));
            stand.reach(-1, Vec3::new(-0.20, 1.02, -0.30));
            stand.j[J_HEAD] = 0.35 * (w * 0.4 + seed).sin();
        }
        P::Binoc => {
            let up = sm(w / 1.2);
            let h = Vec3::new(0.0, 1.62, -0.19);
            let rest_l = Vec3::new(-0.22, 1.02, -0.2);
            let rest_r = Vec3::new(0.22, 1.02, -0.2);
            stand.reach(-1, rest_l.lerp(h + Vec3::new(-0.045, 0.0, 0.0), up));
            stand.reach(1, rest_r.lerp(h + Vec3::new(0.045, 0.0, 0.0), up));
            stand.j[J_HEAD] = 0.5 * (w * 0.25).sin() * up;
        }
        P::Rail => {
            stand.j[J_TORSO] = 0.22;
            stand.reach(-1, Vec3::new(-0.24, 1.07, -0.56));
            stand.reach(1, Vec3::new(0.24, 1.07, -0.56));
            stand.j[J_HEAD] = 0.6 * (w * 0.18 + seed).sin();
        }
        P::Clip => {
            stand.j[J_TORSO] = 0.12;
            stand.reach(1, Vec3::new(0.12, 1.0 - 0.05 * (w * 1.2).sin().max(0.0), -0.46));
            stand.reach(-1, Vec3::new(-0.14, 1.22, -0.32));
            stand.j[J_HEAD] = 0.1 * (w * 0.6).sin();
        }
        P::Type => {}
    }
    if c.sit_k < 0.001 {
        return stand;
    }
    // seated: thighs horizontal, pelvis on the seat, hands on keyboard / desk
    let mut seated = Rig::blank();
    seated.sit();
    seated.j[J_TORSO] = 0.14;
    seated.dy = -0.371;
    let wob = (w * 11.0 + seed).sin() * 0.012;
    let typing = c.pose == P::Type;
    let (kl, kr) = if typing {
        (Vec3::new(-0.13 + wob, 0.80, -0.46), Vec3::new(0.13 - wob, 0.80 + 0.01 * (w * 13.0).sin().max(0.0), -0.46))
    } else {
        (Vec3::new(-0.15, 0.80, -0.50), Vec3::new(0.14, 0.82, -0.48))
    };
    seated.reach(-1, kl);
    seated.reach(1, kr);
    seated.j[J_HEAD] = 0.30 * (w * 0.35 + seed).sin() * (w * 0.11 + seed).cos();
    lerp_rig(&stand, &seated, sm(c.sit_k))
}

/// Draw one tower colleague at cab origin `origin` (world position of the cab floor centre).
pub fn colleague(b: &mut SceneBatches, c: &crate::sim::tower::Colleague, origin: Vec3, t: f32, night: f32) {
    let rig = colleague_rig(c, t);
    let look = Look { model: c.model, vest: c.shirt_rgb, helm: c.pants_rgb };
    let xf = fig_xf(origin + Vec3::from(c.local_pos), c.yaw_deg, 1.0, &rig);
    push_rigged(b, c.model, xf, &rig.j, &look, None, night);
}
