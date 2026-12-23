//! Real terminal interiors for KSFO.
//!
//! The surveyed terminal footprints are extruded into opaque shells, so geometry placed *inside* them can never be seen.  Instead
//! every terminal gets a glazed pavilion bolted onto its boundary, the way real terminals have glazed gate lounges and
//! check-in halls bump out of the concourse core:
//!
//!  * airside: a raised, glass-fronted gate hold-room (ramp-level podium below, floor 3.4 m up where the boarding bridges
//!    dock): terrazzo / carpet floor, wood-slat or white ceiling with linear lights and can lights, rows of gate seating,
//!    gate podiums with monitors, flight information boards, shops and restaurants with illuminated signs, plants, bins,
//!    luggage, seated / standing / walking passengers;
//!  * landside: a departures / check-in hall under the curbside canopy: check-in counters with monitors and airline banners,
//!    queue rails with queueing passengers and luggage, kiosks, luggage carts, departure boards with emissive lettering,
//!    pillars, plants; the International Terminal gets the white arched-rib vault.
//!
//! Bays are 6 m wide, computed once from the footprints (smoothed boundary, outward normal, collision tests against every
//! other building / road / runway), then replayed every frame with a distance LOD and an instance budget.  Boarding bridges
//! dock onto the outer glass via [`dock_point`].
use super::{SceneBatches, TEX_ACOUSTIC, TEX_CONCRETE, TEX_PLASTER, TEX_TERRAZZO, TEX_WOOD};
use crate::data::airports::AirportDef;
use crate::data::real::geo::{self, L_ROAD_MAJOR, L_ROAD_MINOR, L_RUNWAY, L_TAXIWAY, P_APRON, P_TERMINAL};
use crate::render::crew::{self, PaxPose};
use crate::render::mesh::{inst, inst_tex, make_transform, MeshKind};
use glam::{Mat4, Vec2, Vec3};
use std::sync::OnceLock;

const BAY: f32 = 6.0;
/// airside hold-room: outer glass plane, floor height, ceiling height
pub(crate) const AIR_D: f32 = 6.6;
pub(crate) const AIR_FY: f32 = 3.4;
pub(crate) const AIR_H: f32 = 8.0;
/// landside hall: outer glass plane
pub(crate) const LAND_D: f32 = 7.0;
pub(crate) const LAND_FY: f32 = 0.32;
/// distance limits (m) of the three levels of detail and the draw radius
const R_FULL: f32 = 85.0;
const R_MID: f32 = 250.0;
const R_DRAW: f32 = 760.0;

pub(crate) fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
pub(crate) fn h01(x: u32) -> f32 {
    (hash(x) & 0xffff) as f32 / 65535.0
}

#[derive(Clone, Copy)]
struct Style {
    floor: [f32; 3],
    floor_r: f32,
    wall: [f32; 3],
    ceil: [f32; 3],
    wood: bool,
    seat: [f32; 3],
    accent: [f32; 3],
    vault: bool,
}

const STYLES: [Style; 5] = [
    // 0 International Terminal / boarding areas A and G: white, polished terrazzo, vaulted ribs
    Style { floor: [0.80, 0.79, 0.76], floor_r: 0.10, wall: [0.90, 0.90, 0.88], ceil: [0.94, 0.94, 0.93], wood: false, seat: [0.20, 0.22, 0.26], accent: [0.10, 0.28, 0.55], vault: true },
    // 1 Harvey Milk Terminal 1 and Boarding Area C: warm wood slat ceilings, pale stone
    Style { floor: [0.70, 0.67, 0.60], floor_r: 0.16, wall: [0.86, 0.84, 0.80], ceil: [0.62, 0.43, 0.26], wood: true, seat: [0.16, 0.30, 0.42], accent: [0.85, 0.42, 0.10], vault: false },
    // 2 Terminal 2: grey carpet, light wood, orange / teal accents
    Style { floor: [0.34, 0.36, 0.40], floor_r: 0.55, wall: [0.88, 0.88, 0.86], ceil: [0.70, 0.52, 0.34], wood: true, seat: [0.80, 0.34, 0.10], accent: [0.05, 0.50, 0.55], vault: false },
    // 3 Terminal 3: older, blue carpet, white soffit
    Style { floor: [0.20, 0.27, 0.40], floor_r: 0.60, wall: [0.84, 0.85, 0.86], ceil: [0.90, 0.90, 0.88], wood: false, seat: [0.12, 0.20, 0.38], accent: [0.80, 0.12, 0.12], vault: false },
    // 4 everything else
    Style { floor: [0.60, 0.60, 0.58], floor_r: 0.30, wall: [0.86, 0.86, 0.84], ceil: [0.88, 0.88, 0.86], wood: false, seat: [0.25, 0.27, 0.30], accent: [0.15, 0.40, 0.62], vault: false },
];

#[derive(Clone, Copy)]
pub(crate) struct Bay {
    /// point on the footprint boundary, outward unit normal (xz), bay width
    pub p: Vec2,
    pub o: Vec2,
    pub len: f32,
    pub air: bool,
    pub style: u8,
    pub seed: u32,
    /// glazed pavilion exists (false: only the concourse skin wall, e.g. at corners and where neighbours block)
    pub pav: bool,
    /// run of consecutive pavilion bays (one walkable strip room per run)
    pub run: u32,
    pub term: u16,
    /// door bits: 1 = door from the pavilion into the concourse, 2 = curb entrance, 4 = boarding bridge door
    pub door: u8,
}

pub(crate) const D_INNER: u8 = 1;
pub(crate) const D_CURB: u8 = 2;
pub(crate) const D_JETB: u8 = 4;
/// concourse floor height, ceiling height above it, skin-wall offset from the footprint
pub(crate) const CON_FY: f32 = 3.4;
pub(crate) const CON_H: f32 = 5.4;
pub(crate) const SKIN_Z: f32 = 1.72;
const CELL: f32 = 4.0;

pub(crate) const K_COL: u8 = 0;
pub(crate) const K_SEATS: u8 = 1;
pub(crate) const K_SHOP: u8 = 2;
pub(crate) const K_PLANT: u8 = 3;
pub(crate) const K_FIDS: u8 = 4;
pub(crate) const K_ADVERT: u8 = 5;
pub(crate) const K_BINS: u8 = 6;
pub(crate) const K_REST: u8 = 7;
pub(crate) const K_INFO: u8 = 8;
pub(crate) const K_CAROUSEL: u8 = 9;
pub(crate) const K_SECURITY: u8 = 10;
pub(crate) const K_FOOD: u8 = 11;
pub(crate) const K_WALK: u8 = 12;
pub(crate) const K_TALK: u8 = 13;
pub(crate) const K_CLEAN: u8 = 14;
pub(crate) const K_GUARD: u8 = 15;
pub(crate) const K_KIDS: u8 = 16;
pub(crate) const K_LOST: u8 = 17;

#[derive(Clone, Copy)]
pub(crate) struct Prop {
    pub kind: u8,
    pub p: Vec2,
    /// front direction (unit); the prop's "right" is (f.y, -f.x)
    pub f: Vec2,
    pub seed: u32,
    /// collider half extents along (right, front); zero = walk-through
    pub half: Vec2,
}

pub(crate) struct Ramp {
    /// low end at the door (floor of the pavilion), high end inside the concourse
    pub a: Vec2,
    pub b: Vec2,
    pub w: f32,
    pub term: u16,
}

pub(crate) struct TermC {
    pub poly: Vec<Vec2>,
    pub style: u8,
    pub cells: Vec<Vec2>,
    /// smaller cells (2 m / 1 m) that fill the ragged edge of the 4 m grid
    pub sub: Vec<(Vec2, f32)>,
    pub props: Vec<Prop>,
}

pub(crate) struct World {
    pub bays: Vec<Bay>,
    pub terms: Vec<TermC>,
    pub ramps: Vec<Ramp>,
    /// tower elevator lobby: car centre, front (exit) direction, terminal
    pub elev: Option<(Vec2, Vec2, u16)>,
    /// boarding-bridge door per gate: (gate id, bay index)
    pub jb: Vec<(&'static str, usize)>,
}

static WORLD: OnceLock<World> = OnceLock::new();

struct PolyB {
    pts: Vec<Vec2>,
    mn: Vec2,
    mx: Vec2,
}

fn mk_poly(pts: &[[f32; 2]]) -> PolyB {
    let v: Vec<Vec2> = pts.iter().map(|q| Vec2::new(q[0], q[1])).collect();
    let mut mn = Vec2::splat(f32::MAX);
    let mut mx = Vec2::splat(f32::MIN);
    for q in &v {
        mn = mn.min(*q);
        mx = mx.max(*q);
    }
    PolyB { pts: v, mn, mx }
}

pub(crate) fn pip_pts(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-9) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl PolyB {
    fn contains(&self, p: Vec2) -> bool {
        p.x >= self.mn.x && p.x <= self.mx.x && p.y >= self.mn.y && p.y <= self.mx.y && pip_pts(&self.pts, p)
    }
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn poly_area(p: &[Vec2]) -> f32 {
    let n = p.len();
    (0..n).map(|i| p[i].x * p[(i + 1) % n].y - p[(i + 1) % n].x * p[i].y).sum::<f32>() * 0.5
}

struct Ring {
    pts: Vec<Vec2>,
    cum: Vec<f32>,
}

impl Ring {
    fn new(poly: &[Vec2]) -> Ring {
        let mut pts = poly.to_vec();
        pts.push(poly[0]);
        let mut cum = vec![0.0f32];
        for w in pts.windows(2) {
            cum.push(cum.last().unwrap() + (w[1] - w[0]).length());
        }
        Ring { pts, cum }
    }
    fn total(&self) -> f32 {
        *self.cum.last().unwrap()
    }
    fn at(&self, s: f32) -> Vec2 {
        let s = s.rem_euclid(self.total());
        let i = match self.cum.binary_search_by(|c| c.partial_cmp(&s).unwrap()) {
            Ok(i) => i.min(self.pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.pts.len() - 2),
        };
        let l = (self.cum[i + 1] - self.cum[i]).max(1e-4);
        self.pts[i] + (self.pts[i + 1] - self.pts[i]) * ((s - self.cum[i]) / l).clamp(0.0, 1.0)
    }
    fn smooth(&self, s: f32) -> Vec2 {
        [-6.0f32, -3.0, 0.0, 3.0, 6.0].iter().map(|d| self.at(s + d)).sum::<Vec2>() / 5.0
    }
}

fn style_of(name: &str) -> Option<u8> {
    Some(match name {
        "International Terminal Main Hall" | "International Boarding Area G" | "International Boarding Area A" => 0,
        "Harvey Milk Terminal 1" | "Boarding Area C" => 1,
        "Terminal 2" => 2,
        "Terminal 3" => 3,
        _ => return None,
    })
}

fn build(ap: &AirportDef) -> World {
    let mut out: Vec<Bay> = Vec::new();
    let Some(g) = geo::load_geo(ap.icao) else { return World { bays: out, terms: vec![], ramps: vec![], elev: None, jb: vec![] } };
    let blockers: Vec<PolyB> = g.polys.iter().filter(|p| p.kind != P_APRON && p.pts.len() >= 3).map(|p| mk_poly(&p.pts)).collect();
    let aprons: Vec<PolyB> = g.polys.iter().filter(|p| p.kind == P_APRON && p.pts.len() >= 3).map(|p| mk_poly(&p.pts)).collect();
    let lines: Vec<(Vec<Vec2>, f32)> = g
        .lines
        .iter()
        .filter(|l| l.level == 0 && matches!(l.kind, L_ROAD_MAJOR | L_ROAD_MINOR | L_RUNWAY | L_TAXIWAY))
        .map(|l| (l.pts.iter().map(|q| Vec2::new(q[0], q[1])).collect(), l.width * 0.5 + 1.2))
        .collect();
    let terms: Vec<(usize, Vec<Vec2>)> = g
        .polys
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == P_TERMINAL && p.pts.len() >= 3)
        .map(|(i, p)| (i, p.pts.iter().map(|q| Vec2::new(q[0], q[1])).collect::<Vec<_>>()))
        .filter(|(_, v)| poly_area(v).abs() > 1200.0)
        .collect();
    // style per terminal polygon from the hand-authored table
    let mut styles = vec![4u8; terms.len()];
    for t in ap.terminals {
        let Some(st) = style_of(t.name) else { continue };
        let c = Vec2::new(t.center[0], t.center[1]);
        let idx = terms.iter().position(|(_, p)| pip_pts(p, c)).or_else(|| {
            terms
                .iter()
                .enumerate()
                .map(|(i, (_, p))| (i, (p.iter().copied().sum::<Vec2>() / p.len() as f32 - c).length()))
                .filter(|(_, d)| *d < 220.0)
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|(i, _)| i)
        });
        if let Some(i) = idx {
            styles[i] = st;
        }
    }
    let mut dbg = [0usize; 5];
    for (ti, (pi, poly)) in terms.iter().enumerate() {
        let ring = Ring::new(poly);
        let total = ring.total();
        let n = (total / BAY).floor().max(1.0) as i32;
        let step = total / n as f32;
        let own = mk_poly(&g.polys[*pi].pts);
        for k in 0..n {
            let s = (k as f32 + 0.5) * step;
            let mut pos = ring.smooth(s);
            let mut pav = true;
            if pos.distance(ring.at(s)) > 1.8 {
                dbg[0] += 1;
                pav = false; // tight corner: concourse skin wall only
                pos = ring.at(s);
            }
            let tan = (ring.at(s + 5.0) - ring.at(s - 5.0)).normalize_or_zero();
            if tan == Vec2::ZERO {
                continue;
            }
            let mut o = Vec2::new(tan.y, -tan.x);
            let (a, b) = (own.contains(pos + o * 1.5), own.contains(pos - o * 1.5));
            if a == b {
                dbg[1] += 1;
                continue;
            }
            if a {
                o = -o;
            }
            let t = Vec2::new(o.y, -o.x);
            let air = aprons.iter().any(|ap| ap.contains(pos + o * 22.0));
            let depth = if air { AIR_D } else { LAND_D };
            let mut blocked = false;
            'samples: for lx in [-2.6f32, 0.0, 2.6] {
                for lz in [1.7f32, depth * 0.5, depth + 0.4] {
                    let q = pos + t * lx + o * lz;
                    if blockers.iter().any(|b| b.contains(q)) {
                        blocked = true;
                        break 'samples;
                    }
                    for (pl, hw) in &lines {
                        if pl.windows(2).any(|w| seg_dist(q, w[0], w[1]) < *hw) {
                            blocked = true;
                            break 'samples;
                        }
                    }
                }
            }
            if blocked {
                dbg[2] += 1;
                pav = false;
            }
            if pav {
                dbg[if air { 3 } else { 4 }] += 1;
            }
            out.push(Bay { p: pos, o, len: step, air, style: styles[ti], seed: hash((*pi as u32).wrapping_mul(7919).wrapping_add(k as u32 * 131)), pav, run: 0, term: ti as u16, door: 0 });
        }
    }
    if std::env::var("DFL_DBG").is_ok() {
        eprintln!("interior: bays air {} land {} (skipped: corner {} side {} blocked {})", dbg[3], dbg[4], dbg[0], dbg[1], dbg[2]);
    }
    finish_world(ap, out, terms.len())
}

fn edge_dist(poly: &[Vec2], p: Vec2) -> f32 {
    let n = poly.len();
    (0..n).map(|i| seg_dist(p, poly[i], poly[(i + 1) % n])).fold(f32::MAX, f32::min)
}

fn in_rect(p: Vec2, a: Vec2, b: Vec2, hw: f32, pad: f32) -> bool {
    let d = b - a;
    let l = d.length().max(1e-4);
    let u = d / l;
    let v = Vec2::new(-u.y, u.x);
    let r = p - a;
    let (x, z) = (r.dot(u), r.dot(v));
    x > -pad && x < l + pad && z.abs() < hw + pad
}

/// does the axis-aligned square (centre `c`, half size `h`) overlap the stair rectangle (widened by `pad`)?
fn stair_hit(r: &Ramp, c: Vec2, h: f32, pad: f32) -> bool {
    let d = r.b - r.a;
    let l = d.length().max(1e-3);
    let u = d / l;
    let v = Vec2::new(-u.y, u.x);
    let hw = r.w * 0.5 + pad;
    let (mut mn, mut mx) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        for (p0, w) in [(r.a, hw), (r.b, hw)] {
            for sg in [-1.0f32, 1.0] {
                let q = p0 + v * w * sg;
                mn = mn.min(q);
                mx = mx.max(q);
            }
        }
        let _ = (sx, sz);
    }
    if mx.x < c.x - h || mn.x > c.x + h || mx.y < c.y - h || mn.y > c.y + h {
        return false;
    }
    let (mut umin, mut umax, mut vmin, mut vmax) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (sx, sz) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
        let q = c + Vec2::new(sx, sz) - r.a;
        let (pu, pv) = (q.dot(u), q.dot(v));
        umin = umin.min(pu);
        umax = umax.max(pu);
        vmin = vmin.min(pv);
        vmax = vmax.max(pv);
    }
    !(umax < 0.0 || umin > l || vmax < -hw || vmin > hw)
}

/// floor boxes for one cell: the whole cell, or 1 m pieces when a stair cuts through it
fn floor_pieces(ramps: &[Ramp], ti: usize, c: Vec2, sz: f32, out: &mut Vec<(Vec2, f32)>) {
    let rs: Vec<&Ramp> = ramps.iter().filter(|r| r.term as usize == ti && r.a.distance(c) < 20.0).collect();
    if rs.is_empty() || !rs.iter().any(|r| stair_hit(r, c, sz * 0.5, 0.3)) {
        out.push((c, sz));
        return;
    }
    let n = sz.round().max(1.0) as i32;
    for iz in 0..n {
        for ix in 0..n {
            let q = c + Vec2::new(-sz * 0.5 + (ix as f32 + 0.5), -sz * 0.5 + (iz as f32 + 0.5));
            if !rs.iter().any(|r| stair_hit(r, q, 0.5, 0.3)) {
                out.push((q, 1.0));
            }
        }
    }
}

/// Fill the outline with 4 m cells; cells that touch the boundary are split into 2 m and 1 m cells.
fn fill_cell(poly: &[Vec2], c: Vec2, sz: f32, cells: &mut Vec<Vec2>, sub: &mut Vec<(Vec2, f32)>) {
    let h = sz * 0.5;
    let ok = [(-h, -h), (h, -h), (h, h), (-h, h)].iter().all(|(dx, dz)| {
        let q = c + Vec2::new(*dx, *dz);
        pip_pts(poly, q) && edge_dist(poly, q) >= 0.5
    });
    if ok {
        if sz >= CELL {
            cells.push(c);
        } else {
            sub.push((c, sz));
        }
        return;
    }
    if sz <= 1.0 {
        return;
    }
    let q = sz * 0.25;
    for (dx, dz) in [(-q, -q), (q, -q), (q, q), (-q, q)] {
        let cc = c + Vec2::new(dx, dz);
        if pip_pts(poly, cc) {
            fill_cell(poly, cc, sz * 0.5, cells, sub);
        }
    }
}

fn finish_world(ap: &AirportDef, mut bays: Vec<Bay>, nterms: usize) -> World {
    // runs of consecutive pavilion bays
    let mut run = 0u32;
    let mut prev: Option<(u16, bool)> = None;
    for b in bays.iter_mut() {
        if !b.pav {
            prev = None;
            continue;
        }
        if prev != Some((b.term, b.air)) {
            run += 1;
        }
        prev = Some((b.term, b.air));
        b.run = run;
    }
    // concourse outlines
    let mut terms: Vec<TermC> = (0..nterms).map(|_| TermC { poly: vec![], style: 4, cells: vec![], sub: vec![], props: vec![] }).collect();
    for b in &bays {
        let t = &mut terms[b.term as usize];
        t.poly.push(b.p + b.o * SKIN_Z * 0.9);
        t.style = b.style;
    }
    // doors: pavilion -> concourse, curb entrances, boarding-bridge doors
    for b in bays.iter_mut() {
        if !b.pav {
            continue;
        }
        let shopfront = if b.air { matches!(b.seed % 11, 3 | 6 | 8 | 10) } else { b.seed % 8 == 5 };
        if hash(b.seed + 11) % 3 == 0 && !shopfront {
            b.door |= D_INNER;
        }
        if !b.air && hash(b.seed + 17) % 4 == 0 {
            b.door |= D_CURB;
        }
    }
    // a curb entrance must open onto free ground, not into a neighbouring pavilion at a bend
    let snapshot: Vec<Bay> = bays.clone();
    let in_pavilion = |q: Vec2, skip: usize| -> bool {
        snapshot.iter().enumerate().any(|(j, o)| {
            if j == skip || !o.pav {
                return false;
            }
            let rel = q - o.p;
            let (x, z) = (rel.dot(Vec2::new(o.o.y, -o.o.x)), rel.dot(o.o));
            let front = if o.air { AIR_D } else { LAND_D };
            x.abs() <= o.len * 0.5 + 0.3 && z >= SKIN_Z && z <= front + 0.3
        })
    };
    for (i, b) in bays.iter_mut().enumerate() {
        if b.door & D_CURB != 0 && (in_pavilion(b.p + b.o * (LAND_D + 0.9), i) || in_pavilion(b.p + b.o * (LAND_D + 2.0), i)) {
            b.door &= !D_CURB;
        }
    }
    let mut jb: Vec<(&'static str, usize)> = Vec::new();
    for g in ap.gate_nodes() {
        let gp = Vec2::new(g.pos[0], g.pos[1]);
        let mut best: Option<(f32, usize)> = None;
        for (i, b) in bays.iter().enumerate() {
            if b.air && b.pav && b.door & D_JETB == 0 {
                let d = b.p.distance(gp);
                if d < 12.0 && best.map_or(true, |(bd, _)| d < bd) {
                    best = Some((d, i));
                }
            }
        }
        if let Some((_, i)) = best {
            bays[i].door |= D_JETB;
            jb.push((g.id, i));
        }
    }
    // stairs inside the concourse behind landside doors (pavilion floor 0.32 m, concourse 3.4 m)
    let mut ramps: Vec<Ramp> = Vec::new();
    for b in bays.iter_mut() {
        if b.door & D_INNER == 0 || b.air {
            continue;
        }
        let a = b.p + b.o * (SKIN_Z - 0.05);
        let e = a - b.o * 11.0;
        let poly = &terms[b.term as usize].poly;
        if poly.len() < 3 || !pip_pts(poly, e) || !pip_pts(poly, e - b.o * 1.0) || ramps.iter().any(|r| r.a.distance(a) < 7.0) {
            b.door &= !D_INNER;
            continue;
        }
        ramps.push(Ramp { a, b: e, w: 2.6, term: b.term });
    }
    // floor cells and props per terminal
    for (ti, t) in terms.iter_mut().enumerate() {
        if t.poly.len() < 3 {
            continue;
        }
        let (mut mn, mut mx) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for q in &t.poly {
            mn = mn.min(*q);
            mx = mx.max(*q);
        }
        let poly = t.poly.clone();
        let nx = ((mx.x - mn.x) / CELL).ceil() as i32;
        let nz = ((mx.y - mn.y) / CELL).ceil() as i32;
        for iz in 0..nz {
            for ix in 0..nx {
                let c = mn + Vec2::new((ix as f32 + 0.5) * CELL, (iz as f32 + 0.5) * CELL);
                if !pip_pts(&poly, c) {
                    continue;
                }
                fill_cell(&poly, c, CELL, &mut t.cells, &mut t.sub);
            }
        }
        // props on a jittered 12 m grid
        let step = 12.0f32;
        let gx = ((mx.x - mn.x) / step).ceil() as i32;
        let gz = ((mx.y - mn.y) / step).ceil() as i32;
        let mut restrooms = 0;
        for iz in 0..gz {
            for ix in 0..gx {
                let id = hash((ti as u32) * 1000003 + (ix as u32) * 7919 + (iz as u32) * 104729);
                let c = mn + Vec2::new((ix as f32 + 0.5) * step + (h01(id) - 0.5) * 4.0, (iz as f32 + 0.5) * step + (h01(id + 1) - 0.5) * 4.0);
                if !pip_pts(&poly, c) {
                    continue;
                }
                let d = edge_dist(&poly, c);
                if d < 3.2 || t.props.len() > 900 {
                    continue;
                }
                if ramps.iter().any(|r| r.term as usize == ti && in_rect(c, r.a, r.b, r.w * 0.5 + 2.0, 3.0)) {
                    continue;
                }
                // nearest boundary sample gives the wall direction and whether it is landside
                let mut best = (f32::MAX, 0usize);
                for (i, b) in bays.iter().enumerate() {
                    if b.term as usize == ti {
                        let dd = b.p.distance(c);
                        if dd < best.0 {
                            best = (dd, i);
                        }
                    }
                }
                let nb = bays[best.1];
                let inward = -nb.o;
                let r = h01(id + 2);
                let near = d < 11.0;
                let (kind, p, f, half) = if near {
                    let wallp = nb.p + nb.o * SKIN_Z;
                    let tangent = Vec2::new(inward.y, -inward.x);
                    let (kind, off, half) = if !nb.air {
                        if r < 0.16 {
                            (K_CAROUSEL, 8.0, Vec2::new(4.6, 2.3))
                        } else if r < 0.30 {
                            (K_SECURITY, 6.0, Vec2::new(4.2, 2.6))
                        } else if r < 0.42 {
                            (K_SHOP, 4.4, Vec2::new(2.7, 1.7))
                        } else if r < 0.5 && restrooms < 3 {
                            (K_REST, 4.4, Vec2::new(4.0, 2.1))
                        } else if r < 0.62 {
                            (K_SEATS, 4.5, Vec2::new(3.5, 0.8))
                        } else if r < 0.72 {
                            (K_PLANT, 3.6, Vec2::new(0.75, 0.75))
                        } else if r < 0.82 {
                            (K_FIDS, 3.8, Vec2::new(0.6, 0.3))
                        } else if r < 0.9 {
                            (K_INFO, 5.0, Vec2::new(1.6, 0.7))
                        } else {
                            (K_ADVERT, 3.4, Vec2::new(0.8, 0.2))
                        }
                    } else if r < 0.34 {
                        (K_SHOP, 4.4, Vec2::new(2.7, 1.7))
                    } else if r < 0.42 && restrooms < 3 {
                        (K_REST, 4.4, Vec2::new(4.0, 2.1))
                    } else if r < 0.60 {
                        (K_SEATS, 4.5, Vec2::new(3.5, 0.8))
                    } else if r < 0.70 {
                        (K_PLANT, 3.6, Vec2::new(0.75, 0.75))
                    } else if r < 0.80 {
                        (K_FIDS, 3.8, Vec2::new(0.6, 0.3))
                    } else if r < 0.90 {
                        (K_ADVERT, 3.4, Vec2::new(0.8, 0.2))
                    } else {
                        (K_BINS, 3.4, Vec2::new(0.9, 0.35))
                    };
                    if kind == K_REST {
                        restrooms += 1;
                    }
                    let _ = tangent;
                    (kind, wallp + inward * off + tangent * (h01(id + 3) - 0.5) * 2.0, inward, half)
                } else {
                    let f = Vec2::new((h01(id + 4) * std::f32::consts::TAU).cos(), (h01(id + 4) * std::f32::consts::TAU).sin());
                    let f = if h01(id + 5) < 0.5 { inward } else if f.length() > 0.0 { Vec2::new(inward.y, -inward.x) } else { inward };
                    if r < 0.22 {
                        (K_COL, c, f, Vec2::new(0.38, 0.38))
                    } else if r < 0.42 {
                        (K_SEATS, c, f, Vec2::new(3.5, 0.8))
                    } else if r < 0.52 {
                        (K_FOOD, c, f, Vec2::new(3.2, 2.2))
                    } else if r < 0.62 {
                        (K_PLANT, c, f, Vec2::new(0.75, 0.75))
                    } else if r < 0.70 {
                        (K_FIDS, c, f, Vec2::new(0.6, 0.3))
                    } else if r < 0.78 {
                        (K_ADVERT, c, f, Vec2::new(0.8, 0.2))
                    } else if r < 0.855 {
                        (K_WALK, c, f, Vec2::ZERO)
                    } else if r < 0.895 {
                        (K_TALK, c, f, Vec2::ZERO)
                    } else if r < 0.93 {
                        (K_CLEAN, c, f, Vec2::ZERO)
                    } else if r < 0.96 {
                        (K_GUARD, c, f, Vec2::ZERO)
                    } else if r < 0.98 {
                        (K_KIDS, c, f, Vec2::ZERO)
                    } else {
                        (K_LOST, c, f, Vec2::ZERO)
                    }
                };
                if !pip_pts(&poly, p) || edge_dist(&poly, p) < 2.6 {
                    continue;
                }
                if ramps.iter().any(|rp| rp.term as usize == ti && in_rect(p, rp.a, rp.b, rp.w * 0.5 + 1.5, 2.5)) {
                    continue;
                }
                let big = half.x > 1.0;
                if t.props.iter().any(|o| o.p.distance(p) < if big || o.half.x > 1.0 { 6.5 } else { 3.0 }) {
                    continue;
                }
                t.props.push(Prop { kind, p, f, seed: id, half });
            }
        }
    }
    // tower elevator lobby: the concourse spot nearest to the tower, kept clear of furniture
    let mut elev = None;
    if let Some(tw) = ap.towers.first() {
        let tp = Vec2::new(tw.pos[0], tw.pos[2]);
        let mut best: Option<(f32, usize, Vec2)> = None;
        for (ti, t) in terms.iter().enumerate() {
            for c in &t.cells {
                let d = c.distance(tp);
                if edge_dist(&t.poly, *c) > 8.0 && best.map_or(true, |(bd, _, _)| d < bd) && !ramps.iter().any(|r| r.term as usize == ti && in_rect(*c, r.a, r.b, 3.0, 6.0)) {
                    best = Some((d, ti, *c));
                }
            }
        }
        if let Some((_, ti, c)) = best {
            let f = (tp - c).normalize_or_zero();
            let f = if f == Vec2::ZERO { Vec2::X } else { f };
            terms[ti].props.retain(|p| p.p.distance(c) > 7.0);
            elev = Some((c, f, ti as u16));
        }
    }
    if std::env::var("DFL_DBG").is_ok() {
        for (i, t) in terms.iter().enumerate() {
            let c = t.poly.iter().fold(Vec2::ZERO, |a, q| a + *q) / t.poly.len().max(1) as f32;
            let inside = t.cells.iter().min_by(|a, b| a.distance(c).partial_cmp(&b.distance(c)).unwrap()).copied().unwrap_or(c);
            eprintln!("interior: term {} style {} cells {} props {} near-centre cell ({:.1},{:.1})", i, t.style, t.cells.len(), t.props.len(), inside.x, inside.y);
        }
        eprintln!("interior: elev {:?} ramps {}", elev, ramps.len());
    }
    World { bays, terms, ramps, elev, jb }
}

pub(crate) fn world_for(ap: &AirportDef) -> Option<&'static World> {
    if ap.icao != "KSFO" {
        return None;
    }
    Some(WORLD.get_or_init(|| build(ap)))
}

fn bays_for(ap: &AirportDef) -> Option<&'static [Bay]> {
    world_for(ap).map(|w| w.bays.as_slice())
}

/// Point on the outer glass of the airside hold-room nearest to the footprint wall point `w` (boarding bridges dock there).
pub fn dock_point(ap: &AirportDef, w: [f32; 2]) -> Option<[f32; 2]> {
    let bays = bays_for(ap)?;
    let wp = Vec2::new(w[0], w[1]);
    let mut best: Option<(f32, &Bay)> = None;
    for b in bays.iter().filter(|b| b.air && b.pav) {
        let d = b.p.distance(wp);
        if d < 5.5 && best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, b));
        }
    }
    best.map(|(_, b)| {
        let q = b.p + b.o * (AIR_D + 0.1);
        [q.x, q.y]
    })
}

// ---------------------------------------------------------------------------------------------------------------------
//  emission helpers
// ---------------------------------------------------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Frame {
    p: Vec3,
    t: Vec3,
    o: Vec3,
}

impl Frame {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.p + self.t * x + Vec3::Y * y + self.o * z
    }
    fn mat(&self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32) -> Mat4 {
        Mat4::from_cols((self.t * sx).extend(0.0), (Vec3::Y * sy).extend(0.0), (self.o * sz).extend(0.0), self.at(x, y, z).extend(1.0))
    }
    /// box tilted in the (outward, up) plane: long axis along (dz, dy), length `len`
    fn mat_tilt(&self, x: f32, y: f32, z: f32, sx: f32, thick: f32, len: f32, dz: f32, dy: f32) -> Mat4 {
        let zc = self.o * dz + Vec3::Y * dy;
        let yc = Vec3::Y * dz - self.o * dy;
        Mat4::from_cols((self.t * sx).extend(0.0), (yc * thick).extend(0.0), (zc * len).extend(0.0), self.at(x, y, z).extend(1.0))
    }
    fn hdg(&self, dir: Vec3) -> f32 {
        dir.x.atan2(-dir.z).to_degrees()
    }
}

#[allow(dead_code)]
struct E<'a> {
    b: &'a mut SceneBatches,
    f: Frame,
    left: &'a mut i32,
    len: f32,
    night: f32,
    /// interior lighting level: indoor lights are always on, brighter against a dark sky
    lit: f32,
    t: f32,
    seed: u32,
    door: u8,
    style: u8,
}

impl<'a> E<'a> {
    #[allow(clippy::too_many_arguments)]
    fn raw(&mut self, kind: MeshKind, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], rough: f32, metal: f32, em: [f32; 3], estr: f32) {
        if *self.left <= 0 {
            return;
        }
        *self.left -= 1;
        self.b.push(kind, inst(self.f.mat(x, y, z, sx, sy, sz), rgb, 1.0, em, estr, rough, metal, 0.0, false), false);
    }
    fn bx(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], rough: f32) {
        self.raw(MeshKind::Box, x, y, z, sx, sy, sz, rgb, rough, 0.0, [0.0; 3], 0.0);
    }
    fn bxm(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], rough: f32, metal: f32) {
        self.raw(MeshKind::Box, x, y, z, sx, sy, sz, rgb, rough, metal, [0.0; 3], 0.0);
    }
    /// self-lit box (light fixture, screen, sign); `k` is the strength at full indoor lighting
    fn em(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], k: f32) {
        let s = k * (0.35 + 0.65 * self.lit);
        self.raw(MeshKind::Box, x, y, z, sx, sy, sz, rgb, 0.4, 0.0, rgb, s);
    }
    /// lit surface: diffuse colour with a faint self-glow standing in for the room's bounce light
    fn lit_bx(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], rough: f32, glow: f32) {
        let s = glow * (0.5 + 0.5 * self.lit);
        self.raw(MeshKind::Box, x, y, z, sx, sy, sz, rgb, rough, 0.0, rgb, s);
    }
    fn tex(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, rgb: [f32; 3], rough: f32, layer: u32, uv: [f32; 2], glow: f32) {
        if *self.left <= 0 {
            return;
        }
        *self.left -= 1;
        let s = glow * (0.5 + 0.5 * self.lit);
        self.b.push(MeshKind::Box, inst_tex(self.f.mat(x, y, z, sx, sy, sz), rgb, 1.0, rgb, s, rough, 0.0, 0.0, false, layer, uv, 0.85), false);
    }
    fn cyl(&mut self, x: f32, y: f32, z: f32, d: f32, h: f32, rgb: [f32; 3], rough: f32, metal: f32) {
        self.raw(MeshKind::Cylinder, x, y, z, d, h, d, rgb, rough, metal, [0.0; 3], 0.0);
    }
    fn cyl_em(&mut self, x: f32, y: f32, z: f32, d: f32, h: f32, rgb: [f32; 3], k: f32) {
        let s = k * (0.35 + 0.65 * self.lit);
        self.raw(MeshKind::Cylinder, x, y, z, d, h, d, rgb, 0.4, 0.0, rgb, s);
    }
    fn dome(&mut self, x: f32, y: f32, z: f32, d: f32, h: f32, rgb: [f32; 3]) {
        self.raw(MeshKind::Dome, x, y, z, d, h, d, rgb, 0.85, 0.0, [0.0; 3], 0.0);
    }
    fn glass(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32, tint: [f32; 3], alpha: f32) {
        if *self.left <= 0 {
            return;
        }
        *self.left -= 1;
        self.b.push(MeshKind::Box, inst(self.f.mat(x, y, z, sx, sy, 0.03), tint, alpha, [0.0; 3], 0.0, 0.03, 0.12, 0.0, false), true);
    }
    fn tilt(&mut self, x: f32, y: f32, z: f32, sx: f32, thick: f32, len: f32, dz: f32, dy: f32, rgb: [f32; 3], rough: f32) {
        if *self.left <= 0 {
            return;
        }
        *self.left -= 1;
        self.b.push(MeshKind::Box, inst(self.f.mat_tilt(x, y, z, sx, thick, len, dz, dy), rgb, 1.0, [0.0; 3], 0.0, rough, 0.0, 0.0, false), false);
    }
    /// pixel-font lettering, centred at (x, y, z), readable from the room side (viewer looking along -o)
    fn text(&mut self, s: &str, x: f32, y: f32, z: f32, height: f32, rgb: [f32; 3], k: f32) {
        let px = height / 7.0;
        let n = s.chars().count() as f32;
        let mut cx = x - (n * 6.0 - 1.0) * px * 0.5;
        for ch in s.chars() {
            let rows = super::airlights::glyph(ch);
            for (ry, bits) in rows.iter().enumerate() {
                let mut c = 0;
                while c < 5 {
                    if bits & (1 << (4 - c)) != 0 {
                        let mut e = c;
                        while e + 1 < 5 && bits & (1 << (4 - (e + 1))) != 0 {
                            e += 1;
                        }
                        let w = (e - c + 1) as f32 * px;
                        let lx = cx + c as f32 * px + w * 0.5;
                        let ly = y + height * 0.5 - (ry as f32 + 0.5) * px;
                        self.em(lx, ly, z, w, px * 1.02, 0.03, rgb, k);
                        c = e + 1;
                    } else {
                        c += 1;
                    }
                }
            }
            cx += 6.0 * px;
        }
    }
    /// A continuous pedestrian stream along the bay axis at local depth `lane_z`. Positions come from a coordinate
    /// shared by every bay of a straight concourse run, so walkers carry on into the next bay instead of looping; each
    /// person keeps a fixed slot in the stream (spacing jitter, some gaps), sways a little and gets a stride phase from
    /// the distance walked.
    fn stream(&mut self, lane_z: f32, fy: f32, lane: u32, dirn: f32, speed: f32, gap: f32) {
        let axis_key = ((self.f.t.x.atan2(self.f.t.z) * 50.0).round() as i32) as u32;
        let lane_seed = hash(axis_key.wrapping_mul(97).wrapping_add(lane * 7919));
        let g0 = self.f.p.dot(self.f.t);
        let half = self.len * 0.5;
        let shift = dirn * speed * self.t;
        let (lo, hi) = (g0 - half, g0 + half);
        let n0 = ((lo - shift) / gap).floor() as i64 - 1;
        let n1 = ((hi - shift) / gap).ceil() as i64 + 1;
        let face = if dirn > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
        for n in n0..=n1 {
            let hn = hash(lane_seed ^ (n as u32).wrapping_mul(2654435761));
            if hn % 4 == 0 {
                continue; // a gap in the flow
            }
            let s = n as f32 * gap + shift + (h01(hn) - 0.5) * gap * 0.45;
            if s < lo || s >= hi {
                continue;
            }
            let x = s - g0;
            let z = lane_z + (h01(hn + 1) - 0.5) * 0.9 + 0.06 * (self.t * 0.9 + n as f32).sin();
            let phase = (s - n as f32 * gap) * dirn * std::f32::consts::TAU / 1.18 + h01(hn + 2) * 6.0;
            self.pax(x, fy, z, face, PaxPose::Walk, hn, phase);
            if hn & 1 == 0 {
                self.case(x - dirn * 0.45, z + 0.2, fy, hn + 5);
            }
        }
    }
    fn pax(&mut self, x: f32, y: f32, z: f32, face: f32, pose: PaxPose, sd: u32, phase: f32) {
        let pos = self.f.at(x, y, z);
        let dir = (self.f.o * face.cos() + self.f.t * face.sin()).normalize_or_zero();
        let hdg = self.f.hdg(dir);
        let ok = crew::pax(self.b, pos, hdg, pose, sd, self.t, phase, self.night * 0.2);
        if ok {
            *self.left -= if pose == PaxPose::Sit { 6 } else { 8 };
        }
    }
    /// the pavilion's back wall (= concourse skin) between y0 and y1; a 1.8 m door opening when `door`
    fn back_wall(&mut self, y0: f32, y1: f32, col: [f32; 3], glow: f32) {
        let len = self.len * 1.012;
        let (h, ym) = (y1 - y0, (y0 + y1) * 0.5);
        if self.door & D_INNER == 0 {
            self.tex(0.0, ym, SKIN_Z, len, h, 0.2, col, 0.7, TEX_PLASTER, [len / 1.5, h / 1.5], glow * 0.7);
            return;
        }
        let g = 1.8;
        let side = (len - g) * 0.5;
        for sg in [-1.0f32, 1.0] {
            self.lit_bx(sg * (g * 0.5 + side * 0.5), ym, SKIN_Z, side, h, 0.2, col, 0.7, glow);
        }
        self.lit_bx(0.0, (y0 + 2.5 + y1) * 0.5, SKIN_Z, g + 0.1, y1 - y0 - 2.5, 0.2, col, 0.7, glow);
        for sg in [-1.0f32, 1.0] {
            self.bxm(sg * (g * 0.5 + 0.04), y0 + 1.25, SKIN_Z, 0.08, 2.5, 0.3, [0.12, 0.13, 0.15], 0.4, 0.5);
        }
        // the shell face behind the doorway is dressed as a lit lobby
        self.em(0.0, y0 + 1.25, 1.45, g + 0.3, 2.5, 0.05, dim(WARM, 0.85), 0.9);
        self.em(0.0, y0 + 2.62, SKIN_Z - 0.1, 0.5, 0.12, 0.06, [0.1, 0.9, 0.3], 1.4);
    }
    /// full-width strip on the back wall, split around the doorway
    fn wall_strip(&mut self, y: f32, z: f32, h: f32, d: f32, col: [f32; 3], glow: f32) {
        let len = self.len * 1.012;
        if self.door & D_INNER == 0 {
            self.lit_bx(0.0, y, z, len, h, d, col, 0.6, glow);
            return;
        }
        let side = (len - 2.0) * 0.5;
        for sg in [-1.0f32, 1.0] {
            self.lit_bx(sg * (1.0 + side * 0.5), y, z, side, h, d, col, 0.6, glow);
        }
    }
    /// front glazing with an optional doorway `gap` (curb entrance / boarding bridge)
    fn front_glass(&mut self, z: f32, y: f32, h: f32, tint: [f32; 3], alpha: f32, gap: f32) {
        let len = self.len * 1.012;
        if gap <= 0.0 {
            self.glass(0.0, y, z, len, h, tint, alpha);
            return;
        }
        let side = (len - gap) * 0.5;
        for sg in [-1.0f32, 1.0] {
            self.glass(sg * (gap * 0.5 + side * 0.5), y, z, side, h, tint, alpha);
            self.bxm(sg * (gap * 0.5), y, z, 0.08, h, 0.2, [0.86, 0.87, 0.88], 0.4, 0.5);
        }
        let y0 = y - h * 0.5;
        self.glass(0.0, y0 + 2.5 + (h - 2.5) * 0.5, z, gap, h - 2.5, tint, alpha);
        self.bxm(0.0, y0 + 2.5, z, gap, 0.1, 0.2, [0.86, 0.87, 0.88], 0.4, 0.5);
        self.em(0.0, y0 + 2.75, z + 0.12, 0.6, 0.14, 0.04, [0.1, 0.9, 0.3], 1.2);
    }
    fn case(&mut self, x: f32, z: f32, y: f32, sd: u32) {
        const PAL: [[f32; 3]; 8] = [[0.08, 0.09, 0.11], [0.62, 0.10, 0.09], [0.15, 0.25, 0.48], [0.30, 0.30, 0.33], [0.46, 0.34, 0.20], [0.12, 0.40, 0.30], [0.80, 0.55, 0.10], [0.55, 0.55, 0.6]];
        let c = PAL[(hash(sd) % 8) as usize];
        let s = 0.8 + h01(sd + 3) * 0.4;
        self.raw(MeshKind::ChamferBox, x, y + 0.28 * s, z, 0.42 * s, 0.56 * s, 0.24 * s, c, 0.5, 0.05, [0.0; 3], 0.0);
        self.bxm(x, y + 0.64 * s, z, 0.03, 0.14, 0.03, [0.6, 0.6, 0.62], 0.3, 0.8);
    }
}

fn dim(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

const WARM: [f32; 3] = [1.0, 0.90, 0.72];
const COOL: [f32; 3] = [0.82, 0.92, 1.0];
const AMBER: [f32; 3] = [1.0, 0.70, 0.18];
const SIGNS: [[f32; 3]; 8] = [[0.95, 0.20, 0.15], [0.15, 0.55, 0.95], [0.20, 0.80, 0.40], [0.98, 0.78, 0.12], [0.80, 0.25, 0.80], [0.12, 0.80, 0.85], [0.95, 0.45, 0.10], [0.9, 0.9, 0.95]];

// ---------------------------------------------------------------------------------------------------------------------
//  airside gate hold-room
// ---------------------------------------------------------------------------------------------------------------------
fn air_bay(e: &mut E, st: &Style, tier: u8, gate: Option<&str>) {
    let len = e.len * 1.012;
    let (fy, hh) = (AIR_FY, AIR_H);
    let sd = e.seed;
    let ymid = (fy + hh) * 0.5;
    let lit = e.lit;
    // ramp-level podium: solid concrete block with bag-room doors
    e.tex(0.0, (fy - 0.3) * 0.5, 3.35, len, fy - 0.3, 6.3, [1.05, 1.05, 1.02], 0.8, TEX_CONCRETE, [len / 3.0, 1.0], 0.12);
    if tier < 2 {
        let nd = if sd % 2 == 0 { 1 } else { 0 };
        if nd == 1 {
            e.bx(0.8, 1.25, AIR_D - 0.1 + 0.02, 2.7, 2.4, 0.08, [0.20, 0.22, 0.25], 0.6);
            e.em(0.8, 2.6, AIR_D - 0.02 + 0.02, 0.9, 0.1, 0.06, AMBER, 1.0 + 2.0 * e.night);
        }
        e.bx(0.0, 0.18, AIR_D + 0.15, len, 0.36, 0.3, [0.18, 0.18, 0.2], 0.9);
    }
    // floor, back wall, ceiling, roof slab
    e.tex(0.0, fy - 0.15, 3.5, len, 0.3, 6.4, st.floor, st.floor_r.min(0.3), TEX_TERRAZZO, [len / 2.0, 3.2], 0.05 + 0.12 * lit);
    e.back_wall(fy, hh, dim(st.wall, 0.8), 0.24);
    e.lit_bx(0.0, (hh + CON_FY + CON_H) * 0.5, SKIN_Z, len, CON_FY + CON_H - hh, 0.2, dim(st.wall, 0.8), 0.7, 0.14);
    if st.wood {
        e.tex(0.0, hh - 0.08, 3.9, len, 0.16, 5.4, st.ceil, 0.55, TEX_WOOD, [len / 2.0, 3.0], 0.20);
    } else {
        e.tex(0.0, hh - 0.08, 3.9, len, 0.16, 5.4, st.ceil, 0.9, TEX_ACOUSTIC, [len / 1.2, 4.5], 0.28);
    }
    e.tex(0.0, hh + 0.2, 3.55, len, 0.4, 6.9, [0.86, 0.86, 0.85], 0.7, TEX_CONCRETE, [len / 4.0, 1.5], 0.0);
    e.bx(0.0, hh + 0.05, AIR_D + 0.3, len, 1.0, 0.22, [0.94, 0.94, 0.93], 0.5);
    // ceiling lights
    e.em(0.0, hh - 0.19, 2.7, len * 0.93, 0.05, 0.26, WARM, 3.4);
    e.em(0.0, hh - 0.19, 5.0, len * 0.93, 0.05, 0.26, WARM, 3.4);
    // glazing
    let gh = hh - fy;
    let gap = if e.door & D_JETB != 0 { 3.0 } else { 0.0 };
    e.front_glass(AIR_D, ymid, gh, [0.62, 0.74, 0.82], 0.10, gap);
    e.bxm(-len * 0.5, ymid, AIR_D, 0.10, gh, 0.18, [0.86, 0.87, 0.88], 0.4, 0.5);
    e.bxm(0.0, fy + 0.14, AIR_D, len, 0.28, 0.2, [0.80, 0.81, 0.83], 0.4, 0.5);
    e.bxm(0.0, hh - 0.08, AIR_D, len, 0.16, 0.2, [0.80, 0.81, 0.83], 0.4, 0.5);
    if tier == 2 {
        // far: one block for the seating, one glowing board, done
        e.bx(0.0, fy + 0.45, 3.1, len * 0.9, 0.5, 0.6, st.seat, 0.6);
        e.bx(0.0, fy + 0.45, 5.0, len * 0.9, 0.5, 0.6, st.seat, 0.6);
        return;
    }
    e.bx(0.0, fy + 0.45 + (gh - 0.45) * 0.55, AIR_D, len, 0.06, 0.1, [0.80, 0.81, 0.83], 0.4);
    // can lights
    for zz in [2.2f32, 3.6, 4.4, 5.8] {
        for xx in [-2.0f32, 0.0, 2.0] {
            e.cyl_em(xx, hh - 0.2, zz, 0.2, 0.04, WARM, 2.6);
        }
    }
    // back wall dressing: base, accent band, pilaster
    e.wall_strip(fy + 0.1, 1.6, 0.2, 0.06, [0.15, 0.15, 0.17], 0.0);
    e.wall_strip(fy + 1.25, 1.6, 0.30, 0.04, st.accent, 0.5);
    e.bx(-len * 0.5, ymid, 1.85, 0.5, gh, 0.3, [0.92, 0.92, 0.9], 0.5);
    let kind = sd % 11;
    // shop / restaurant bay with an illuminated sign
    if kind == 3 || kind == 8 {
        let col = SIGNS[(hash(sd + 5) % 8) as usize];
        e.em(0.0, fy + 3.55, 1.56, len * 0.82, 0.85, 0.10, col, 2.6);
        e.bx(0.0, fy + 1.6, 1.64, len * 0.8, 2.4, 0.06, [0.05, 0.05, 0.06], 0.4); // dark shopfront glazing
        let shop = (hash(sd + 23) % 8) as usize;
        if tier == 0 {
            e.text(SHOP_NAMES[shop], 0.0, fy + 3.55, 1.62, 0.42, [0.99, 0.99, 0.97], 1.6);
        }
        e.em(0.0, fy + 3.0, 1.9, len * 0.74, 0.04, 0.3, dim(WARM, 0.9), 1.4);
        shop_props(e, shop, len * 0.38, fy, 1.68, 2.7, tier, sd);
        e.bxm(0.0, fy + 0.55, 2.7, len * 0.7, 1.1, 0.5, [0.20, 0.20, 0.22], 0.5, 0.1);
        e.bxm(0.0, fy + 1.12, 2.7, len * 0.72, 0.05, 0.55, [0.85, 0.85, 0.86], 0.2, 0.2);
        if tier == 0 && matches!(shop, 0 | 7) {
            // cafe / bar seating in front of the counter
            for xx in [-1.8f32, 0.0, 1.8] {
                e.cyl(xx, fy + 0.40, 3.55, 0.34, 0.8, [0.15, 0.15, 0.17], 0.4, 0.4);
                e.cyl(xx, fy + 0.84, 3.55, 0.6, 0.04, [0.75, 0.55, 0.30], 0.5, 0.0);
                e.cyl(xx + 0.12, fy + 0.9, 3.5, 0.08, 0.1, [0.95, 0.95, 0.93], 0.3, 0.0);
            }
            e.pax(-1.8, fy, 4.05, 0.0, PaxPose::Sit, sd + 7, 0.0);
        }
        e.pax(0.0, fy, 2.1, std::f32::consts::PI, PaxPose::Stand, sd + 1, 0.0);
    } else {
        // flight information board
        if kind == 0 || kind == 5 {
            e.bx(0.0, fy + 2.95, 1.64, 2.7, 1.0, 0.07, [0.03, 0.03, 0.04], 0.3);
            for r in 0..5 {
                let wdt = 1.3 + h01(sd * 13 + r) * 1.1;
                let col = if r == 0 { COOL } else { AMBER };
                e.em(-1.2 + wdt * 0.5, fy + 3.3 - r as f32 * 0.17, 1.6, wdt, 0.07, 0.03, col, 2.0);
            }
        }
        // art installation: a ribbon of coloured panels
        if kind == 6 || kind == 10 {
            for i in 0..6 {
                let c = SIGNS[(hash(sd + i) % 8) as usize];
                e.lit_bx(-2.0 + i as f32 * 0.8, fy + 2.0 + (i as f32 * 0.9).sin() * 0.6, 1.62, 0.7, 1.4, 0.05, dim(c, 0.8), 0.4, 0.7);
            }
        }
    }
    // gate podium with a monitor and the gate number
    if kind == 1 || kind == 7 {
        e.bx(1.9, fy + 0.55, 2.4, 2.2, 1.1, 0.7, [0.92, 0.92, 0.9], 0.4);
        e.bx(1.9, fy + 1.12, 2.4, 2.3, 0.05, 0.76, [0.15, 0.15, 0.17], 0.3);
        e.em(1.6, fy + 1.45, 2.25, 0.5, 0.32, 0.04, COOL, 1.6);
        e.em(2.3, fy + 1.45, 2.25, 0.5, 0.32, 0.04, COOL, 1.6);
        e.bx(1.9, hh - 1.2, 2.4, 1.9, 0.55, 0.06, [0.05, 0.06, 0.08], 0.4);
        e.em(1.9, hh - 1.2, 2.37, 1.8, 0.5, 0.03, [0.2, 0.5, 1.0], 1.4);
        if tier == 0 {
            e.text("GATE", 1.9, hh - 1.4, 2.34, 0.28, [1.0, 1.0, 1.0], 2.4);
        }
        e.pax(1.9, fy, 3.0, std::f32::consts::PI, PaxPose::Stand, sd + 9, 0.0);
    }
    // hanging gate sign (boarding gates only): dark blade on two rods, gate number + arrow facing the lounge entrance
    if let (Some(g), true) = (gate, tier < 2) {
        let (sy, sz) = (hh - 0.95, 3.2);
        for sx in [-0.7f32, 0.7] {
            e.bxm(sx, hh - 0.45, sz, 0.02, 0.8, 0.02, [0.6, 0.62, 0.65], 0.3, 0.8);
        }
        e.bx(0.0, sy, sz, 1.9, 0.58, 0.07, [0.03, 0.035, 0.05], 0.4);
        e.bxm(0.0, sy + 0.29, sz, 1.94, 0.025, 0.09, [0.75, 0.77, 0.8], 0.3, 0.8);
        e.em(-0.62, sy, sz - 0.042, 0.58, 0.40, 0.012, AMBER, 1.0);
        // text is drawn on the +z face of a frame: spin the frame half a turn about the sign so it faces the entrance
        let saved = e.f;
        e.f = Frame { p: saved.p + saved.o * sz, t: -saved.t, o: -saved.o };
        e.text("GATE", 0.62, sy + 0.12, 0.056, 0.10, [0.04, 0.04, 0.05], 1.0);
        e.text(g, 0.62, sy - 0.07, 0.056, 0.17, [0.04, 0.04, 0.05], 1.0);
        e.text("BOARDING", -0.38, sy + 0.1, 0.05, 0.10, [1.0, 1.0, 1.0], 1.6);
        e.text("SF  >>>", -0.38, sy - 0.1, 0.05, 0.10, AMBER, 1.6);
        e.f = saved;
    }
    // gate seating: two rows facing the glass
    let occ_a = 0.30 + h01(sd + 40) * 0.25;
    let occ_b = 0.45 + h01(sd + 41) * 0.35;
    for (row, zrow) in [3.1f32, 5.0].iter().enumerate() {
        if row == 0 && (kind == 3 || kind == 8) {
            continue;
        }
        let occ = if row == 0 { occ_a } else { occ_b };
        for u in 0..3 {
            let ux = -1.9 + u as f32 * 1.9;
            e.bx(ux, fy + 0.44, *zrow, 1.72, 0.08, 0.5, st.seat, 0.55);
            e.bx(ux, fy + 0.78, *zrow - 0.27, 1.72, 0.5, 0.07, st.seat, 0.55);
            if tier == 0 {
                e.bxm(ux, fy + 0.22, *zrow - 0.04, 1.6, 0.05, 0.14, [0.6, 0.62, 0.65], 0.35, 0.8);
                e.bxm(ux - 0.78, fy + 0.2, *zrow - 0.04, 0.06, 0.4, 0.4, [0.6, 0.62, 0.65], 0.35, 0.8);
                e.bxm(ux + 0.78, fy + 0.2, *zrow - 0.04, 0.06, 0.4, 0.4, [0.6, 0.62, 0.65], 0.35, 0.8);
            }
            for s in 0..3 {
                let sx = ux - 0.56 + s as f32 * 0.56;
                let id = sd.wrapping_mul(31).wrapping_add(row as u32 * 17 + u as u32 * 5 + s as u32);
                if h01(id) < occ {
                    e.pax(sx, fy, *zrow + 0.02, 0.0, PaxPose::Sit, id, 0.0);
                    if h01(id + 1) < 0.5 {
                        e.case(sx + 0.3, *zrow + 0.75, fy, id + 2);
                    }
                }
            }
        }
    }
    // standing at the glass, walking the aisle
    let nstand = (hash(sd + 60) % 3) as u32;
    for i in 0..nstand {
        let id = sd + 70 + i;
        let pose = if h01(id) < 0.4 { PaxPose::Phone } else { PaxPose::Stand };
        e.pax(-2.2 + h01(id + 9) * 4.4, fy, 5.95, 0.0, pose, id, 0.0);
    }
    if tier == 0 {
        // travellers with roller bags walking the aisle: a continuous stream from bay to bay (nobody loops inside
        // one bay and pops back to its start)
        e.stream(2.35, fy, 1, 1.0, 1.12, 9.5);
    }
    // plants, bins, vending
    let plant = sd % 3 == 1;
    if plant && tier == 0 {
        let px = if sd & 4 == 0 { -2.5 } else { 2.5 };
        e.bx(px, fy + 0.3, 2.3, 0.7, 0.6, 0.7, [0.22, 0.22, 0.24], 0.6);
        e.dome(px, fy + 0.6, 2.3, 1.0, 1.1, [0.12, 0.34, 0.14]);
        e.dome(px + 0.2, fy + 1.1, 2.35, 0.7, 0.8, [0.16, 0.42, 0.18]);
        e.dome(px - 0.2, fy + 1.5, 2.2, 0.5, 0.6, [0.18, 0.46, 0.20]);
    }
    if sd % 4 == 2 && tier == 0 {
        e.cyl(-2.8, fy + 0.4, 2.1, 0.42, 0.8, [0.20, 0.28, 0.20], 0.6, 0.2);
        e.cyl(-2.8, fy + 0.82, 2.1, 0.44, 0.05, [0.1, 0.1, 0.1], 0.5, 0.2);
    }
    // charging pillar / water fountain
    if sd % 6 == 4 && tier == 0 {
        e.bxm(2.7, fy + 0.5, 2.0, 0.5, 1.0, 0.4, [0.78, 0.80, 0.82], 0.3, 0.6);
        e.em(2.7, fy + 0.8, 1.79, 0.3, 0.2, 0.02, COOL, 1.2);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  landside departures / check-in hall
// ---------------------------------------------------------------------------------------------------------------------
fn land_bay(e: &mut E, st: &Style, tier: u8) {
    let len = e.len * 1.012;
    let fy = LAND_FY;
    let hh = if st.vault { 8.2 } else { 4.15 };
    let sd = e.seed;
    let lit = e.lit;
    let gh = hh - fy;
    let ymid = (fy + hh) * 0.5;
    // floor, back wall, ceiling, roof
    e.tex(0.0, fy - 0.15, 3.6, len, 0.3, 6.6, st.floor, st.floor_r.min(0.3), TEX_TERRAZZO, [len / 2.0, 3.3], 0.05 + 0.12 * lit);
    e.back_wall(fy, hh, dim(st.wall, 0.8), 0.26);
    e.lit_bx(0.0, (hh + CON_FY + CON_H) * 0.5, SKIN_Z, len, (CON_FY + CON_H - hh).max(0.1), 0.2, dim(st.wall, 0.8), 0.7, 0.16);
    if !st.vault {
        if st.wood {
            e.tex(0.0, hh - 0.08, 4.0, len, 0.16, 5.5, st.ceil, 0.55, TEX_WOOD, [len / 2.0, 3.0], 0.20);
        } else {
            e.tex(0.0, hh - 0.08, 4.0, len, 0.16, 5.5, st.ceil, 0.9, TEX_ACOUSTIC, [len / 1.2, 4.6], 0.28);
        }
    }
    e.tex(0.0, hh + 0.2, 3.7, len, 0.4, 7.0, [0.86, 0.86, 0.85], 0.7, TEX_CONCRETE, [len / 4.0, 1.5], 0.0);
    e.bx(0.0, hh + 0.05, LAND_D + 0.28, len, 0.9, 0.22, [0.94, 0.94, 0.93], 0.5);
    // glazing: sliding doors every fourth bay
    let gap = if e.door & D_CURB != 0 { 2.6 } else { 0.0 };
    e.front_glass(LAND_D, ymid, gh, [0.62, 0.74, 0.82], 0.10, gap);
    e.bxm(-len * 0.5, ymid, LAND_D, 0.10, gh, 0.18, [0.86, 0.87, 0.88], 0.4, 0.5);
    e.bxm(0.0, fy + 0.14, LAND_D, len, 0.28, 0.2, [0.80, 0.81, 0.83], 0.4, 0.5);
    e.bxm(0.0, hh - 0.08, LAND_D, len, 0.16, 0.2, [0.80, 0.81, 0.83], 0.4, 0.5);
    if st.vault {
        // arched white ribs across the depth (the International Terminal's vault), light slots between them
        let n = 9;
        let (zc, rz, y0, ry) = (4.3f32, 2.55f32, 5.2f32, 2.9f32);
        let mut prev = (zc - rz, y0);
        for i in 1..=n {
            let a = std::f32::consts::PI * (1.0 - i as f32 / n as f32);
            let cur = (zc + rz * a.cos(), y0 + ry * a.sin());
            let (dz, dy) = (cur.0 - prev.0, cur.1 - prev.1);
            let l = (dz * dz + dy * dy).sqrt();
            e.tilt(0.0, (prev.1 + cur.1) * 0.5, (prev.0 + cur.0) * 0.5, 0.35, 0.30, l * 1.02, dz / l, dy / l, [0.95, 0.95, 0.94], 0.45);
            if tier == 0 || i % 3 == 0 {
                e.tilt(0.0, (prev.1 + cur.1) * 0.5 - 0.15, (prev.0 + cur.0) * 0.5, len * 0.9, 0.05, l, dz / l, dy / l, [0.88, 0.88, 0.87], 0.5);
            }
            prev = cur;
        }
        e.bx(0.0, y0 - 0.25, 1.78, len, y0 - 0.5, 0.2, st.wall, 0.7);
        e.em(0.0, y0 + ry - 0.25, zc, 0.12, 0.05, 4.2, WARM, 3.0);
        e.bx(0.0, hh - 0.3, 3.9, len, 0.3, 6.0, [0.94, 0.94, 0.93], 0.5);
        // the shell of the vault is the underside of the roof slab; light it
        e.lit_bx(0.0, hh - 0.5, 4.3, len, 0.05, 5.4, [0.96, 0.96, 0.95], 0.6, 0.45);
    }
    // ceiling lights
    let hl = if st.vault { 5.4 } else { hh - 0.19 };
    e.em(0.0, hl, 2.6, len * 0.93, 0.05, 0.28, WARM, 3.2);
    e.em(0.0, hl, 5.2, len * 0.93, 0.05, 0.28, WARM, 3.2);
    if tier == 2 {
        if e.door & (D_INNER | D_CURB) == 0 {
            e.bx(0.0, 0.62, 3.4, len * 0.9, 0.95, 0.9, st.wall, 0.4);
        }
        return;
    }
    let counter = e.door & (D_INNER | D_CURB) == 0;
    if counter {
        // check-in island: counter, belt behind, monitors, airline banner
        e.bx(0.0, fy + 0.5, 3.4, len * 0.92, 0.95, 0.8, [0.93, 0.93, 0.92], 0.35);
        e.bxm(0.0, fy + 1.0, 3.4, len * 0.94, 0.05, 0.9, [0.12, 0.12, 0.14], 0.2, 0.3);
        e.bxm(0.0, fy + 0.4, 2.55, len * 0.92, 0.3, 0.7, [0.18, 0.18, 0.20], 0.7, 0.4);
        let acol = SIGNS[(hash(sd / 7) % 8) as usize];
        e.em(0.0, if st.vault { 4.4 } else { hh - 0.7 }, 3.2, len * 0.9, 0.55, 0.08, acol, 1.8);
        if tier == 0 {
            for (i, xx) in [-1.8f32, 1.8].iter().enumerate() {
                e.bxm(*xx, fy + 1.25, 3.15, 0.5, 0.32, 0.05, [0.05, 0.05, 0.07], 0.3, 0.2);
                e.em(*xx, fy + 1.25, 3.12, 0.44, 0.26, 0.02, COOL, 1.8);
                e.bxm(*xx + 0.5, fy + 1.12, 3.5, 0.3, 0.18, 0.28, [0.20, 0.20, 0.22], 0.4, 0.3);
                e.pax(*xx, fy, 2.75, 0.0, PaxPose::Stand, sd + 100 + i as u32, 0.0);
            }
            e.text("CHECK IN", 0.0, if st.vault { 4.1 } else { hh - 1.2 } , 3.15, 0.32, [1.0, 1.0, 1.0], 2.2);
        }
        // queue rails and the queue
        let qz = 5.3;
        if tier == 0 {
            for i in 0..5 {
                let px = -2.8 + i as f32 * 1.4;
                e.cyl(px, fy + 0.5, qz + if i % 2 == 0 { 0.0 } else { 0.9 }, 0.06, 1.0, [0.78, 0.78, 0.8], 0.25, 0.9);
                e.cyl(px, fy + 0.02, qz + if i % 2 == 0 { 0.0 } else { 0.9 }, 0.28, 0.04, [0.78, 0.78, 0.8], 0.25, 0.9);
                if i > 0 {
                    let z0 = qz + if (i - 1) % 2 == 0 { 0.0 } else { 0.9 };
                    let z1 = qz + if i % 2 == 0 { 0.0 } else { 0.9 };
                    let dz = z1 - z0;
                    let l = (dz * dz + 1.4 * 1.4).sqrt();
                    let _ = l;
                    e.bx(px - 0.7, fy + 0.92, (z0 + z1) * 0.5, 1.4, 0.04, 0.05 + dz.abs(), [0.15, 0.2, 0.55], 0.6);
                }
            }
        } else {
            e.bx(0.0, fy + 0.92, qz + 0.2, len * 0.9, 0.04, 0.9, [0.15, 0.2, 0.55], 0.6);
        }
        let nq = 2 + hash(sd + 3) % 3;
        for i in 0..nq {
            let id = sd + 200 + i;
            let x = -2.4 + (i as f32) * 1.45 + h01(id) * 0.4;
            let z = qz + 0.1 + (i % 2) as f32 * 0.75;
            e.pax(x, fy, z, std::f32::consts::PI, if h01(id + 2) < 0.3 { PaxPose::Phone } else { PaxPose::Stand }, id, 0.0);
            e.case(x + 0.4, z - 0.1, fy, id + 5);
            if h01(id + 6) < 0.4 {
                e.case(x - 0.4, z + 0.1, fy, id + 8);
            }
        }
    }
    if !counter {
        // entrance lobby: wayfinding sign, benches and planters instead of check-in counters
        e.lit_bx(0.0, fy + 3.0, 1.6, len * 0.55, 0.6, 0.08, SIGNS[1], 0.4, 1.0);
        if tier == 0 {
            e.text(if e.door & D_CURB != 0 { "WELCOME TO SFO" } else { "TO GATES" }, 0.0, fy + 3.0, 1.54, 0.3, [1.0, 1.0, 1.0], 1.6);
        }
        for sg in [-1.0f32, 1.0] {
            e.bx(sg * 2.2, fy + 0.45, 3.0, 1.6, 0.08, 0.5, st.seat, 0.55);
            e.bx(sg * 2.2, fy + 0.8, 2.78, 1.6, 0.5, 0.07, st.seat, 0.55);
            e.bxm(sg * 2.2, fy + 0.22, 3.0, 1.5, 0.05, 0.14, [0.6, 0.62, 0.65], 0.35, 0.8);
            if tier < 2 {
                let id = sd.wrapping_add(500 + (sg > 0.0) as u32);
                if h01(id) < 0.6 {
                    e.pax(sg * 2.2, fy, 3.02, 0.0, PaxPose::Sit, id, 0.0);
                }
            }
            if tier == 0 {
                e.bx(sg * 2.7, fy + 0.3, 4.4, 0.7, 0.6, 0.7, [0.22, 0.22, 0.24], 0.6);
                e.dome(sg * 2.7, fy + 0.6, 4.4, 1.0, 1.2, [0.12, 0.34, 0.14]);
                e.dome(sg * 2.75, fy + 1.2, 4.45, 0.7, 0.8, [0.16, 0.42, 0.18]);
            }
        }
        // floor mat at the entrance
        e.bx(0.0, fy + 0.012, 5.6, 2.2, 0.025, 1.6, dim(st.accent, 0.8), 0.9);
    }
    // walkers between the rails and the glass
    if tier == 0 {
        // the opposite flow between the rails and the glass, a little brisker
        e.stream(6.45, fy, 2, -1.0, 1.32, 12.0);
    }
    // luggage cart
    if sd % 3 == 0 {
        let cx = 2.2;
        e.bxm(cx, fy + 0.18, 6.0, 0.55, 0.04, 1.0, [0.75, 0.76, 0.78], 0.3, 0.8);
        e.bxm(cx, fy + 0.55, 6.5, 0.55, 0.7, 0.03, [0.75, 0.76, 0.78], 0.3, 0.8);
        e.bxm(cx, fy + 1.0, 6.52, 0.55, 0.04, 0.12, [0.75, 0.76, 0.78], 0.3, 0.8);
        e.case(cx, 5.8, fy + 0.2, sd + 300);
        e.case(cx + 0.05, 6.15, fy + 0.2, sd + 301);
    }
    if e.door & D_CURB != 0 {
        curb_scene(e, tier);
    }
    // departures board hanging from the soffit
    if sd % 4 == 1 && tier == 0 {
        let by = if st.vault { 3.6 } else { hh - 1.0 };
        e.bx(0.0, by, 4.2, 3.4, 1.4, 0.09, [0.03, 0.03, 0.04], 0.3);
        e.bx(0.0, by + 0.8, 4.2, 0.05, 1.1, 0.05, [0.5, 0.5, 0.52], 0.4);
        e.text("DEPARTURES", 0.0, by + 0.38, 4.16, 0.30, [1.0, 1.0, 1.0], 2.4);
        for r in 0..4 {
            let w = 1.6 + h01(sd + 30 + r) * 1.4;
            e.em(-1.5 + w * 0.5, by - 0.02 - r as f32 * 0.2, 4.16, w, 0.09, 0.03, if r % 2 == 0 { AMBER } else { COOL }, 2.0);
        }
    }
    // kiosks against the wall
    if sd % 3 == 2 {
        for xx in [-1.2f32, 1.2] {
            e.bxm(xx, fy + 0.85, 2.15, 0.6, 1.5, 0.35, [0.14, 0.16, 0.20], 0.35, 0.3);
            e.em(xx, fy + 1.2, 1.96, 0.46, 0.4, 0.02, COOL, 1.6);
        }
        e.pax(1.2, fy, 1.75 + 0.5, std::f32::consts::PI, PaxPose::Phone, sd + 120, 0.0);
    }
    // shop with illuminated sign
    if sd % 8 == 5 {
        let col = SIGNS[(hash(sd + 11) % 8) as usize];
        e.em(0.0, fy + 3.1, 1.60, len * 0.8, 0.7, 0.08, col, 2.4);
        e.em(0.0, fy + 1.4, 1.6, len * 0.8, 1.8, 0.04, dim(WARM, 0.8), 1.2);
    }
    // columns / plants / bins
    if sd % 5 == 0 {
        e.cyl(len * 0.5 - 0.2, ymid, 4.4, 0.55, gh, [0.94, 0.94, 0.92], 0.35, 0.0);
    } else if sd % 5 == 1 && tier == 0 {
        e.bx(2.6, fy + 0.3, 2.0, 0.7, 0.6, 0.7, [0.22, 0.22, 0.24], 0.6);
        e.dome(2.6, fy + 0.6, 2.0, 1.0, 1.2, [0.12, 0.34, 0.14]);
        e.dome(2.75, fy + 1.2, 2.05, 0.7, 0.8, [0.16, 0.42, 0.18]);
    }
    if sd % 7 == 3 && tier == 0 {
        for (i, c) in [[0.12, 0.30, 0.62], [0.12, 0.45, 0.20], [0.12, 0.12, 0.13]].iter().enumerate() {
            e.cyl(-2.9 + i as f32 * 0.45, fy + 0.45, 6.3, 0.4, 0.9, *c, 0.5, 0.1);
        }
    }
}

/// Kerbside outside a curb entrance: a parked taxi / shuttle / car, passengers with luggage walking in from the vehicle.
fn curb_scene(e: &mut E, tier: u8) {
    let sd = e.seed;
    let pi = std::f32::consts::PI;
    if sd % 2 == 0 {
        let kinds = ["car_taxi", "airport_shuttle_coach", "car_suv", "car_sedan", "van_delivery"];
        let kind = kinds[(hash(sd + 61) % 5) as usize];
        let pos = e.f.at(-5.5 + h01(sd + 62) * 2.0, 0.0, LAND_D + 5.2);
        let dir = if hash(sd + 63) & 1 == 0 { e.f.t } else { -e.f.t };
        let lv = super::Livery { primary: SIGNS[(hash(sd + 64) % 8) as usize], secondary: [0.9, 0.9, 0.92], tail: [0.9, 0.9, 0.92], pattern: 0 };
        let paint = if kind == "car_taxi" { [0.95, 0.74, 0.08] } else if kind == "airport_shuttle_coach" { [0.92, 0.92, 0.95] } else { dim(lv.primary, 0.55) };
        let lv = super::Livery { primary: paint, secondary: paint, tail: paint, pattern: 0 };
        super::push_model(e.b, kind, make_transform(pos, e.f.hdg(dir), 0.0, 0.0, Vec3::ONE), Some(&lv), &super::Pose::STATIC, e.night);
        // trunk open: a passenger lifting bags out
        let bx = pos - dir * 3.2;
        let pxz = (bx - e.f.p).dot(e.f.t);
        if tier == 0 {
            e.pax(pxz, 0.0, LAND_D + 5.6, pi, PaxPose::Stand, sd + 65, 0.0);
            e.case(pxz + 0.7, LAND_D + 5.3, 0.0, sd + 66);
        }
    }
    // arrivals: families rolling bags to the doors
    if tier < 2 {
        for i in 0..3u32 {
            let id = sd.wrapping_add(700 + i * 17);
            let period = 15.0 + h01(id) * 5.0;
            let u = ((e.t / period + h01(id + 1)) % 1.0 + 1.0) % 1.0;
            let z = LAND_D + 13.0 - u * 16.0;
            let x = -3.0 + 3.0 * i as f32 + (u * 9.0 + i as f32).sin() * 0.6;
            let y = if z < LAND_D { LAND_FY } else { 0.0 };
            e.pax(x, y, z, pi, PaxPose::Walk, id, e.t * 6.0 + h01(id + 2) * 6.0);
            e.case(x + 0.45, z + 0.2, y, id + 5);
            if i == 1 {
                e.pax(x - 0.9, y, z + 0.5, pi, PaxPose::Walk, id + 40, e.t * 6.0 + 1.0);
            }
        }
    }
}

/// A surveillance camera position inside / in front of a terminal, derived from the real footprints so interior feeds
/// always sit inside the walkable concourse outline.
pub struct CctvSpot {
    pub entrance: bool,
    pub label: String,
    pub pos: [f32; 3],
    pub look: [f32; 3],
    pub fov: f32,
    pub sweep_deg: f32,
}

pub fn cctv_spots(ap: &AirportDef) -> Vec<CctvSpot> {
    let Some(world) = world_for(ap) else { return vec![] };
    let solids: Vec<PolyB> = geo::load_geo(ap.icao)
        .map(|g| g.polys.iter().filter(|p| p.kind != P_APRON && p.pts.len() >= 3).map(|p| mk_poly(&p.pts)).collect())
        .unwrap_or_default();
    // elevated roadways / ramps (a pole camera sitting in a flyover deck would see only concrete)
    let flyovers: Vec<(Vec<Vec2>, f32)> = geo::load_geo(ap.icao)
        .map(|g| g.lines.iter().filter(|l| l.level > 0).map(|l| (l.pts.iter().map(|q| Vec2::new(q[0], q[1])).collect(), l.width * 0.5 + 5.0)).collect())
        .unwrap_or_default();
    let near_flyover = |q: Vec2| flyovers.iter().any(|(pl, hw)| pl.windows(2).any(|w| seg_dist(q, w[0], w[1]) < *hw));
    let mut order: Vec<usize> = (0..world.terms.len()).filter(|i| world.terms[*i].cells.len() >= 40).collect();
    order.sort_by_key(|i| std::cmp::Reverse(world.terms[*i].cells.len()));
    let names = ["INTERNATIONAL TERMINAL", "TERMINAL 1", "TERMINAL 2", "TERMINAL 3", "CONCOURSE"];
    let mut used: Vec<u8> = Vec::new();
    let mut out = Vec::new();
    for &ti in order.iter().take(4) {
        let tc = &world.terms[ti];
        let base = names[(tc.style as usize).min(4)];
        let dup = used.iter().filter(|s| **s == tc.style).count();
        used.push(tc.style);
        let label = if dup == 0 { base.to_string() } else { format!("{} ({})", base, dup + 1) };
        // curb entrance: a landside bay with a kerb door, camera on a pole out on the forecourt with a clear line to the doors
        let mut best: Option<(i32, Vec2, Vec2, f32)> = None;
        for b in world.bays.iter().filter(|b| b.term as usize == ti && !b.air && b.pav && b.door & D_CURB != 0) {
            for d in [15.0f32, 19.0, 24.0] {
                let t = Vec2::new(b.o.y, -b.o.x);
                let cp = b.p + b.o * (LAND_D + d) + t * 3.0;
                if solids.iter().any(|s| s.contains(cp) || s.contains(b.p + b.o * (LAND_D + d * 0.5))) {
                    continue;
                }
                if (0..=4).any(|k| near_flyover(b.p + b.o * (LAND_D + d * k as f32 / 4.0) + t * 3.0 * (k as f32 / 4.0))) {
                    continue;
                }
                let score = (hash(b.seed + 5) % 100) as i32 + if d < 20.0 { 40 } else { 0 };
                if best.map_or(true, |(bs, ..)| score > bs) {
                    best = Some((score, b.p, b.o, d));
                }
            }
        }
        if let Some((_, p, o, d)) = best {
            let t = Vec2::new(o.y, -o.x);
            let cp = p + o * (LAND_D + d) + t * 3.0;
            let lp = p + o * (LAND_D + 0.5) - t * 1.0;
            out.push(CctvSpot { entrance: true, label: format!("{} - CURB ENTRANCE", label), pos: [cp.x, 6.8, cp.y], look: [lp.x, 1.7, lp.y], fov: 58.0, sweep_deg: 14.0 });
        }
        // two ceiling cameras: pick the spot and heading that see the most people / furniture
        let weight = |k: u8| -> f32 {
            match k {
                K_WALK | K_TALK | K_CLEAN | K_GUARD | K_KIDS | K_LOST => 4.0,
                K_SECURITY | K_FOOD | K_CAROUSEL => 3.0,
                K_SEATS | K_SHOP | K_INFO => 2.0,
                K_FIDS | K_ADVERT => 1.0,
                _ => 0.0,
            }
        };
        let mut picks: Vec<(f32, Vec2, Vec2)> = Vec::new();
        let step = (tc.cells.len() / 260).max(1);
        for c in tc.cells.iter().step_by(step) {
            if edge_dist(&tc.poly, *c) < 7.0 || (world.elev.is_some_and(|(ec, _, et)| et as usize == ti && ec.distance(*c) < 6.0)) {
                continue;
            }
            for k in 0..12 {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let dir = Vec2::new(a.cos(), a.sin());
                let mut sc = 0.0f32;
                let mut ped = 0.0f32;
                for p in &tc.props {
                    let r = p.p - *c;
                    let d = r.length();
                    if d < 3.0 || d > 30.0 {
                        continue;
                    }
                    if r.dot(dir) / d > 0.62 {
                        sc += weight(p.kind) * (1.0 - d / 36.0);
                        if matches!(p.kind, K_WALK | K_TALK | K_CLEAN | K_GUARD | K_KIDS | K_LOST | K_SEATS | K_SECURITY) {
                            ped += 1.0;
                        }
                    }
                }
                // a long clear sight line inside the footprint reads better than staring at a wall
                let far = *c + dir * 24.0;
                if !pip_pts(&tc.poly, far) {
                    sc *= 0.55;
                }
                picks.push((sc + ped * 0.4, *c, dir));
            }
        }
        picks.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut chosen: Vec<(f32, Vec2, Vec2)> = Vec::new();
        for pk in picks {
            if chosen.len() >= 2 {
                break;
            }
            if chosen.iter().all(|c| c.1.distance(pk.1) > 28.0) && pk.0 > 0.5 {
                chosen.push(pk);
            }
        }
        for (i, (_, c, dir)) in chosen.iter().enumerate() {
            let look = *c + *dir * 16.0;
            out.push(CctvSpot {
                entrance: false,
                label: format!("{} - {}", label, if i == 0 { "CONCOURSE" } else { "GATE LOUNGE" }),
                pos: [c.x, CON_FY + 3.3, c.y],
                look: [look.x, CON_FY + 0.9, look.y],
                fov: 76.0,
                sweep_deg: 24.0,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
//  per-frame entry point
// ---------------------------------------------------------------------------------------------------------------------
/// True when the camera stands inside a terminal concourse or a pavilion (gate lounge / departures hall): drives the
/// polished-floor reflections in post.
pub fn cam_in_concourse(ap: &AirportDef, cam: Vec3) -> bool {
    let Some(world) = world_for(ap) else { return false };
    let c2 = Vec2::new(cam.x, cam.z);
    if cam.y >= 1.5 && cam.y <= CON_TOP + 6.0 && world.terms.iter().any(|tc| tc.poly.len() > 2 && pip_pts(&tc.poly, c2)) {
        return true;
    }
    world.bays.iter().any(|b| {
        if !b.pav || b.p.distance(c2) > 12.0 {
            return false;
        }
        let (fy, front) = if b.air { (AIR_FY, AIR_D) } else { (LAND_FY, LAND_D) };
        if cam.y < fy + 0.8 || cam.y > fy + 4.6 {
            return false;
        }
        let rel = c2 - b.p;
        let (x, z) = (rel.dot(Vec2::new(b.o.y, -b.o.x)), rel.dot(b.o));
        x.abs() <= b.len * 0.5 && z >= SKIN_Z && z <= front
    })
}

pub fn push_ksfo_interiors(batches: &mut SceneBatches, ap: &AirportDef, night: f32, cam: Vec3, t: f32) {
    let Some(world) = world_for(ap) else { return };
    let bays = &world.bays;
    let c2 = Vec2::new(cam.x, cam.z);
    let mut vis: Vec<(f32, usize)> = Vec::with_capacity(256);
    for (i, b) in bays.iter().enumerate() {
        let d = b.p.distance(c2);
        if d < R_DRAW && b.pav {
            vis.push((d, i));
        }
    }
    vis.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut left = 16000i32;
    let lit = 0.25 + 0.75 * night.clamp(0.0, 1.0);
    // the walkable concourse is only ever seen from inside a terminal
    let mut cleft = 22000i32;
    concourse(batches, world, cam, night, lit, t, &mut cleft);
    for (d, i) in vis {
        if left <= 0 {
            break;
        }
        let bay = &bays[i];
        let tier = if d < R_FULL { 0 } else if d < R_MID { 1 } else { 2 };
        let st = &STYLES[bay.style as usize];
        let f = Frame { p: Vec3::new(bay.p.x, 0.0, bay.p.y), t: Vec3::new(bay.o.y, 0.0, -bay.o.x), o: Vec3::new(bay.o.x, 0.0, bay.o.y) };
        let mut e = E { b: batches, f, left: &mut left, len: bay.len, night, lit, t, seed: bay.seed, door: bay.door, style: bay.style };
        if bay.air {
            let gate = world.jb.iter().find(|(_, bi)| *bi == i).map(|(g, _)| g.rsplit('_').next().unwrap_or(g));
            air_bay(&mut e, st, tier, gate);
        } else {
            land_bay(&mut e, st, tier);
        }
    }
}

/// Boarding passengers walking the bridge corridor from the rotunda (`a`) to the aircraft door (`b`); floor level `fy`.
pub fn jetbridge_interior(b: &mut SceneBatches, a: Vec3, c: Vec3, fy: f32, hdg: f32, t: f32, night: f32, seed: u32) {
    let cam = crew::cam_pos();
    let mid = (a + c) * 0.5;
    if cam.distance(mid) > 70.0 {
        return;
    }
    let axis = Vec3::new(c.x - a.x, 0.0, c.z - a.z);
    let l = axis.length();
    if l < 4.0 {
        return;
    }
    let dir = axis / l;
    let side = Vec3::new(-dir.z, 0.0, dir.x);
    let n = 3 + (hash(seed) % 3);
    for i in 0..n {
        let sp = 0.9 + h01(seed + i * 3) * 0.3;
        let u = ((t * sp / l + (i as f32) / n as f32 + h01(seed + 7)) % 1.0 + 1.0) % 1.0;
        let lat = (h01(seed + i * 5 + 1) - 0.5) * 1.1;
        let p = Vec3::new(a.x, fy, a.z) + dir * (0.8 + u * (l - 1.6)) + side * lat;
        crew::pax(b, p, hdg, PaxPose::Walk, seed + i * 11, t, t * 6.0 * sp + i as f32 * 2.3, night);
        // a roller bag trailing behind
        let bp = p - dir * 0.5 + side * 0.28;
        b.push(
            MeshKind::ChamferBox,
            inst(Mat4::from_cols(
                (side * 0.40).extend(0.0),
                (Vec3::Y * 0.55).extend(0.0),
                (dir * 0.24).extend(0.0),
                (bp + Vec3::Y * 0.30).extend(1.0),
            ), [0.1, 0.12, 0.2], 1.0, [0.0; 3], 0.0, 0.5, 0.05, 0.0, false),
            false,
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------------
//  walkable concourse: floor, ceiling, skin walls, stairs, furniture, elevator lobby
// ---------------------------------------------------------------------------------------------------------------------
pub(crate) const CON_TOP: f32 = CON_FY + CON_H;
const R_CELLS: f32 = 135.0;
const R_PROPS: f32 = 150.0;
const SHOP_NAMES: [&str; 8] = ["COFFEE", "BOOKS", "DUTY FREE", "SF GIFTS", "SUSHI", "TECH", "NEWS", "WINE BAR"];

/// Type-specific shop / restaurant dressing (index into `SHOP_NAMES`).  Bay-local frame: x along the shopfront
/// (`hw` half width), the back wall face at z = `zb`, the sales counter at z = `zc` (customers stand at larger z),
/// floor at `fy`.  Tier 0 gets the full set, tier 1 the elements that read from a distance.
#[allow(clippy::too_many_arguments)]
fn shop_props(e: &mut E, kind: usize, hw: f32, fy: f32, zb: f32, zc: f32, tier: u8, sd: u32) {
    let near = tier == 0;
    let wall_d = 0.34; // depth of the back-wall shelving
    let zs = zb + wall_d * 0.5 + 0.02;
    let shelf_rows = |e: &mut E, rows: u32, y0: f32, dy: f32, col: [f32; 3]| {
        for r in 0..rows {
            e.bxm(0.0, fy + y0 + r as f32 * dy, zs, hw * 1.9, 0.03, wall_d, col, 0.4, 0.3);
        }
    };
    match kind {
        // COFFEE: menu boards, espresso machine, grinders, a lit pastry case, cup stacks
        0 => {
            e.bx(0.0, fy + 1.0, zs, hw * 1.9, 2.0, wall_d, [0.26, 0.17, 0.11], 0.6);
            for k in 0..3 {
                let x = (k as f32 - 1.0) * hw * 0.62;
                e.bx(x, fy + 2.55, zb + 0.03, hw * 0.56, 0.75, 0.04, [0.04, 0.04, 0.045], 0.5);
                if near {
                    for l in 0..5 {
                        let wl = hw * (0.30 + 0.18 * h01(sd + k * 9 + l));
                        e.em(x - hw * 0.22 + wl * 0.5, fy + 2.82 - l as f32 * 0.12, zb + 0.06, wl, 0.035, 0.01, if l == 0 { AMBER } else { [0.95, 0.95, 0.9] }, 1.2);
                    }
                }
            }
            e.bxm(-hw * 0.45, fy + 1.32, zc, 0.72, 0.5, 0.42, [0.78, 0.79, 0.81], 0.18, 0.9);
            e.bx(-hw * 0.45, fy + 1.6, zc, 0.6, 0.06, 0.36, [0.1, 0.1, 0.1], 0.4);
            if near {
                for sg in [-1.0f32, 1.0] {
                    e.cyl(-hw * 0.45 + sg * 0.18, fy + 1.12, zc + 0.24, 0.07, 0.1, [0.15, 0.15, 0.16], 0.3, 0.8);
                }
                for k in 0..2 {
                    e.cyl(-hw * 0.05 + k as f32 * 0.22, fy + 1.25, zc - 0.05, 0.16, 0.38, [0.12, 0.12, 0.13], 0.4, 0.5);
                    e.cyl(-hw * 0.05 + k as f32 * 0.22, fy + 1.5, zc - 0.05, 0.14, 0.14, [0.75, 0.82, 0.85], 0.1, 0.0);
                }
                for k in 0..4 {
                    e.cyl(hw * 0.05 + k as f32 * 0.09, fy + 1.16, zc + 0.2, 0.08, 0.12 + 0.03 * (k % 2) as f32, [0.95, 0.95, 0.93], 0.4, 0.0);
                }
            }
            // pastry case
            e.glass(hw * 0.55, fy + 1.3, zc + 0.15, 1.1, 0.42, [0.85, 0.9, 0.92], 0.18);
            e.em(hw * 0.55, fy + 1.52, zc, 1.1, 0.02, 0.4, WARM, 1.4);
            if near {
                for k in 0..8 {
                    let x = hw * 0.55 - 0.42 + (k % 4) as f32 * 0.28;
                    let z = zc - 0.08 + (k / 4) as f32 * 0.16;
                    e.dome(x, fy + 1.11, z, 0.16, 0.07, [0.78, 0.55, 0.28]);
                }
            }
        }
        // BOOKS / NEWS: shelves packed with spines, a front table of stacked bestsellers, a magazine rack
        1 | 6 => {
            e.bx(0.0, fy + 1.15, zs - 0.05, hw * 1.9, 2.3, 0.08, [0.36, 0.25, 0.16], 0.7);
            shelf_rows(e, 5, 0.3, 0.42, [0.42, 0.30, 0.20]);
            if near {
                for r in 0..5u32 {
                    let mut x = -hw * 0.93;
                    let mut i = 0u32;
                    while x < hw * 0.93 && i < 40 {
                        let id = sd.wrapping_add(r * 97 + i * 13);
                        let w = 0.06 + 0.05 * h01(id);
                        let h = 0.24 + 0.1 * h01(id + 1);
                        if h01(id + 2) > 0.08 {
                            let c = SIGNS[(hash(id + 3) % 8) as usize];
                            e.bx(x + w * 0.5, fy + 0.32 + r as f32 * 0.42 + h * 0.5, zs, w * 0.92, h, 0.22, dim(c, 0.45 + 0.35 * h01(id + 4)), 0.7);
                        }
                        x += w * 1.6;
                        i += 1;
                    }
                }
            } else {
                for r in 0..5u32 {
                    e.bx(0.0, fy + 0.46 + r as f32 * 0.42, zs, hw * 1.85, 0.27, 0.22, dim(SIGNS[(hash(sd + r) % 8) as usize], 0.5), 0.7);
                }
            }
            if kind == 6 {
                // magazine rack: tilted shelves of covers
                for r in 0..4 {
                    for k in 0..6 {
                        let c = SIGNS[(hash(sd + r * 11 + k) % 8) as usize];
                        e.lit_bx(-hw * 0.6 + k as f32 * hw * 0.24, fy + 0.6 + r as f32 * 0.36, zc - 0.2, hw * 0.2, 0.3, 0.02, dim(c, 0.85), 0.5, 0.25);
                    }
                }
            } else if near {
                // bestseller stacks on the counter
                for k in 0..6 {
                    let c = SIGNS[(hash(sd + k * 5) % 8) as usize];
                    let x = -hw * 0.6 + (k % 3) as f32 * 0.3;
                    for l in 0..(2 + k % 3) {
                        e.bx(x, fy + 1.12 + l as f32 * 0.035, zc - 0.1 + (k / 3) as f32 * 0.28, 0.2, 0.032, 0.26, dim(c, 0.55 + 0.1 * l as f32), 0.6);
                    }
                }
            }
        }
        // DUTY FREE: backlit glass shelving of bottles, a perfume tester island and a big lit brand panel
        2 => {
            e.em(0.0, fy + 1.4, zb + 0.04, hw * 1.9, 2.2, 0.03, [0.95, 0.92, 0.86], 0.9);
            for r in 0..4u32 {
                let y = fy + 0.55 + r as f32 * 0.5;
                e.bxm(0.0, y, zs, hw * 1.9, 0.02, wall_d, [0.8, 0.88, 0.9], 0.05, 0.0);
                let n = if near { 18 } else { 6 };
                for k in 0..n {
                    let id = sd.wrapping_add(r * 41 + k);
                    let x = -hw * 0.9 + (k as f32 + 0.5) * hw * 1.8 / n as f32;
                    let col = [[0.55, 0.32, 0.08], [0.18, 0.35, 0.16], [0.85, 0.88, 0.9], [0.45, 0.1, 0.12]][(hash(id) % 4) as usize];
                    let (d, h) = if near { (0.08, 0.26 + 0.06 * h01(id + 1)) } else { (hw * 1.8 / n as f32 * 0.7, 0.3) };
                    e.raw(MeshKind::Cylinder, x, y + 0.01 + h * 0.5, zs, d, h, d, col, 0.08, 0.1, col, 0.15);
                }
            }
            // perfume testers lined up on the counter top
            if near {
                for k in 0..10 {
                    let c = SIGNS[(hash(sd + 7 * k) % 8) as usize];
                    e.bxm(-hw * 0.5 + k as f32 * hw * 0.11, fy + 1.15, zc + 0.1, 0.06, 0.12, 0.06, dim(c, 0.9), 0.1, 0.2);
                }
            }
            e.lit_bx(0.0, fy + 2.75, zb + 0.06, hw * 1.2, 0.5, 0.04, [0.08, 0.08, 0.09], 0.3, 0.2);
            e.em(0.0, fy + 2.75, zb + 0.09, hw * 0.8, 0.16, 0.01, [0.95, 0.85, 0.55], 1.4);
        }
        // SF GIFTS: folded-shirt cubbies, a hanging rack, mugs and a red cable-car model on the counter
        3 => {
            e.bx(0.0, fy + 1.15, zs - 0.05, hw * 1.9, 2.3, 0.08, [0.85, 0.85, 0.84], 0.6);
            let cols = if near { 8 } else { 3 };
            for r in 0..4u32 {
                for k in 0..cols {
                    let id = sd.wrapping_add(r * 17 + k);
                    let c = [[0.1, 0.18, 0.45], [0.75, 0.12, 0.12], [0.92, 0.92, 0.9], [0.18, 0.18, 0.2], [0.92, 0.55, 0.12], [0.3, 0.55, 0.3]][(hash(id) % 6) as usize];
                    let w = hw * 1.8 / cols as f32;
                    e.bx(-hw * 0.9 + (k as f32 + 0.5) * w, fy + 0.45 + r as f32 * 0.45, zs, w * 0.85, 0.22, 0.28, c, 0.85);
                }
            }
            e.bxm(hw * 0.35, fy + 1.55, zc + 0.75, 1.3, 0.03, 0.03, [0.7, 0.72, 0.75], 0.3, 0.9);
            if near {
                for k in 0..7 {
                    let c = [[0.1, 0.18, 0.45], [0.75, 0.12, 0.12], [0.92, 0.92, 0.9], [0.92, 0.55, 0.12]][(hash(sd + k * 3) % 4) as usize];
                    e.bx(hw * 0.35 - 0.55 + k as f32 * 0.18, fy + 1.15, zc + 0.75, 0.04, 0.7, 0.5, c, 0.9);
                }
                for k in 0..5 {
                    e.cyl(-hw * 0.6 + k as f32 * 0.14, fy + 1.13, zc, 0.09, 0.1, [0.95, 0.95, 0.93], 0.3, 0.0);
                }
                e.bx(-hw * 0.1, fy + 1.2, zc - 0.05, 0.36, 0.22, 0.18, [0.75, 0.10, 0.08], 0.5);
                e.bx(-hw * 0.1, fy + 1.33, zc - 0.05, 0.38, 0.03, 0.2, [0.88, 0.85, 0.75], 0.5);
            }
        }
        // SUSHI: bar with stools, red lanterns, a noren curtain and a chef behind the counter
        4 => {
            e.bx(0.0, fy + 1.0, zs, hw * 1.9, 2.0, wall_d, [0.62, 0.50, 0.36], 0.55);
            e.bx(0.0, fy + 2.4, zb + 0.06, hw * 1.9, 0.08, 0.06, [0.75, 0.12, 0.1], 0.5);
            for k in 0..4 {
                let x = -hw * 0.75 + k as f32 * hw * 0.5;
                e.cyl_em(x, fy + 2.55, zc + 0.2, 0.32, 0.42, [1.0, 0.32, 0.18], 1.3);
                if near {
                    e.cyl(x, fy + 0.35, zc + 0.75, 0.36, 0.06, [0.25, 0.15, 0.1], 0.5, 0.0);
                    e.cyl(x, fy + 0.18, zc + 0.75, 0.05, 0.36, [0.6, 0.6, 0.62], 0.3, 0.9);
                }
            }
            if near {
                for k in 0..6 {
                    e.bx(-hw * 0.75 + k as f32 * hw * 0.3, fy + 2.95, zc + 0.9, hw * 0.27, 0.5, 0.02, [0.1, 0.16, 0.32], 0.8);
                }
                e.bxm(0.0, fy + 1.1, zc - 0.05, hw * 1.6, 0.04, 0.2, [0.6, 0.62, 0.64], 0.3, 0.8);
                for k in 0..9 {
                    let c = [[0.95, 0.45, 0.32], [0.95, 0.92, 0.88], [0.2, 0.3, 0.15]][(k % 3) as usize];
                    e.bx(-hw * 0.7 + k as f32 * hw * 0.17, fy + 1.15, zc - 0.05, 0.07, 0.04, 0.05, c, 0.6);
                }
                e.pax(hw * 0.2, fy, zb + 0.6, 0.0, PaxPose::Stand, sd + 9, 0.0);
            }
        }
        // TECH: headphone pegboard, a big promo screen, display tables of lit phones and laptops
        5 => {
            e.bx(0.0, fy + 1.1, zs - 0.05, hw * 1.9, 2.2, 0.06, [0.9, 0.9, 0.92], 0.4);
            e.em(0.0, fy + 2.0, zb + 0.06, hw * 0.9, 0.55, 0.02, [0.2, 0.45, 0.95], 1.3);
            let n = if near { 7 } else { 3 };
            for r in 0..3u32 {
                for k in 0..n {
                    let c = [[0.08, 0.08, 0.09], [0.9, 0.9, 0.92], [0.85, 0.2, 0.2], [0.2, 0.4, 0.8]][(hash(sd + r * 13 + k) % 4) as usize];
                    e.bx(-hw * 0.85 + (k as f32 + 0.5) * hw * 1.7 / n as f32, fy + 0.5 + r as f32 * 0.38, zs + 0.05, 0.16, 0.24, 0.08, c, 0.4);
                }
            }
            for t in 0..2 {
                let x = (t as f32 - 0.5) * hw * 0.9;
                e.bx(x, fy + 0.45, zc + 0.45, 1.2, 0.9, 0.7, [0.85, 0.85, 0.86], 0.35);
                if near {
                    for k in 0..4 {
                        let xx = x - 0.42 + k as f32 * 0.28;
                        e.bx(xx, fy + 0.91, zc + 0.45, 0.09, 0.012, 0.17, [0.05, 0.05, 0.06], 0.2);
                        e.em(xx, fy + 0.92, zc + 0.45, 0.08, 0.004, 0.155, [0.35, 0.6, 1.0], 1.2);
                    }
                }
            }
        }
        // WINE BAR: backlit bottle wall, pendant lights, high stools, glasses on the bar
        _ => {
            e.em(0.0, fy + 1.55, zb + 0.04, hw * 1.9, 1.9, 0.03, [1.0, 0.72, 0.42], 1.0);
            let n = if near { 16 } else { 5 };
            for r in 0..4u32 {
                let y = fy + 0.75 + r as f32 * 0.45;
                e.bx(0.0, y, zs, hw * 1.9, 0.03, wall_d, [0.25, 0.16, 0.10], 0.6);
                for k in 0..n {
                    let x = -hw * 0.9 + (k as f32 + 0.5) * hw * 1.8 / n as f32;
                    let col = [[0.15, 0.03, 0.05], [0.2, 0.28, 0.12], [0.55, 0.42, 0.12]][(hash(sd + r * 7 + k) % 3) as usize];
                    let d = if near { 0.075 } else { hw * 1.8 / n as f32 * 0.7 };
                    e.raw(MeshKind::Cylinder, x, y + 0.17, zs, d, 0.32, d, col, 0.06, 0.0, [0.0; 3], 0.0);
                }
            }
            for k in 0..3 {
                let x = (k as f32 - 1.0) * hw * 0.6;
                e.cyl(x, fy + 2.9, zc + 0.1, 0.01, 0.8, [0.1, 0.1, 0.1], 0.5, 0.5);
                e.cyl_em(x, fy + 2.45, zc + 0.1, 0.22, 0.14, WARM, 2.2);
                if near {
                    e.cyl(x, fy + 0.75, zc + 0.75, 0.38, 0.05, [0.12, 0.08, 0.06], 0.5, 0.0);
                    e.cyl(x, fy + 0.37, zc + 0.75, 0.05, 0.74, [0.55, 0.45, 0.3], 0.3, 0.9);
                    e.cyl(x - 0.15, fy + 1.17, zc + 0.05, 0.06, 0.12, [0.85, 0.9, 0.92], 0.05, 0.0);
                }
            }
        }
    }
}


fn prop_frame(p: &Prop) -> Frame {
    Frame { p: Vec3::new(p.p.x, CON_FY, p.p.y), t: Vec3::new(p.f.y, 0.0, -p.f.x), o: Vec3::new(p.f.x, 0.0, p.f.y) }
}

/// ping-pong position in -1..1 and travel direction for `w` in 0..1
fn pingpong(w: f32) -> (f32, f32) {
    let w = (w % 1.0 + 1.0) % 1.0;
    if w < 0.5 {
        (-1.0 + 4.0 * w, 1.0)
    } else {
        (3.0 - 4.0 * w, -1.0)
    }
}

/// Like `pingpong`, but the walker pauses for a beat at either end of the route (checking a phone, looking for a
/// gate sign) before turning round.  Returns (position -1..1, direction, moving).
fn pingpong_pause(w: f32, pause: f32) -> (f32, f32, bool) {
    let w = (w % 1.0 + 1.0) % 1.0;
    let (leg, dir) = if w < 0.5 { (w * 2.0, 1.0) } else { ((w - 0.5) * 2.0, -1.0) };
    let k = pause.clamp(0.0, 0.4);
    let u = ((leg - k) / (1.0 - 2.0 * k)).clamp(0.0, 1.0);
    let moving = leg > k && leg < 1.0 - k;
    let x = if dir > 0.0 { -1.0 + 2.0 * u } else { 1.0 - 2.0 * u };
    (x, dir, moving)
}

fn concourse(b: &mut SceneBatches, world: &World, cam: Vec3, night: f32, lit: f32, t: f32, left: &mut i32) {
    if cam.y < 1.5 || cam.y > CON_TOP + 6.0 {
        return;
    }
    let c2 = Vec2::new(cam.x, cam.z);
    let Some(ti) = world.terms.iter().position(|tc| tc.poly.len() > 2 && pip_pts(&tc.poly, c2)) else { return };
    let tc = &world.terms[ti];
    let st = &STYLES[tc.style as usize];
    let ident = Frame { p: Vec3::ZERO, t: Vec3::X, o: Vec3::Z };
    // props first, nearest first
    let mut pv: Vec<(f32, usize)> = tc.props.iter().enumerate().map(|(i, p)| (p.p.distance(c2), i)).filter(|(d, _)| *d < R_PROPS).collect();
    pv.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (d, i) in pv {
        if *left <= 0 {
            break;
        }
        let p = &tc.props[i];
        let tier = if d < 45.0 { 0 } else if d < 100.0 { 1 } else { 2 };
        let mut e = E { b, f: prop_frame(p), left, len: 0.0, night, lit, t, seed: p.seed, door: 0, style: tc.style };
        prop_draw(&mut e, p, st, tier);
    }
    // elevator lobby
    if let Some((c, f, et)) = world.elev {
        if et as usize == ti && c.distance(c2) < 120.0 {
            let fr = Frame { p: Vec3::new(c.x, CON_FY, c.y), t: Vec3::new(f.y, 0.0, -f.x), o: Vec3::new(f.x, 0.0, f.y) };
            let mut e = E { b, f: fr, left, len: 0.0, night, lit, t, seed: 77, door: 0, style: tc.style };
            elevator_lobby(&mut e, st, c.distance(c2));
        }
    }
    // skin walls, floor skirts, ceiling strips along every boundary bay of this terminal
    for bay in world.bays.iter().filter(|bay| bay.term as usize == ti) {
        if *left <= 0 || bay.p.distance(c2) > R_PROPS + 40.0 {
            continue;
        }
        let f = Frame { p: Vec3::new(bay.p.x, 0.0, bay.p.y), t: Vec3::new(bay.o.y, 0.0, -bay.o.x), o: Vec3::new(bay.o.x, 0.0, bay.o.y) };
        let mut e = E { b, f, left, len: bay.len, night, lit, t, seed: bay.seed, door: bay.door, style: bay.style };
        let len = bay.len * 1.012;
        if !bay.pav {
            e.tex(0.0, (CON_FY + CON_TOP) * 0.5, SKIN_Z, len, CON_H, 0.2, dim(st.wall, 0.8), 0.7, TEX_PLASTER, [len / 1.5, CON_H / 1.5], 0.24);
        } else if bay.door & D_INNER == 0 {
            e.bx(0.0, CON_FY + 0.07, SKIN_Z - 0.12, len, 0.14, 0.05, dim(st.wall, 0.35), 0.5);
        }
        // trim along the ceiling
        e.bx(0.0, CON_TOP - 0.1, SKIN_Z - 0.08, len, 0.2, 0.12, dim(st.wall, 0.7), 0.6);
        // floor skirt and ceiling strip hide the cell grid's ragged edge
        let stair = bay.door & D_INNER != 0 && !bay.air;
        let strips: &[(f32, f32)] = if stair { &[(-1.0, 1.0), (1.0, 1.0)] } else { &[(0.0, 0.0)] };
        for (sg, _) in strips {
            let (x, w) = if stair { (sg * (1.6 + (len - 3.2) * 0.25), (len - 3.2) * 0.5) } else { (0.0, len) };
            e.raw(MeshKind::Box, x, CON_FY - 0.09, SKIN_Z - 1.7, w, 0.1, 3.4, st.floor, st.floor_r, 0.0, st.floor, 0.32 + 0.30 * lit);
        }
        e.raw(MeshKind::Box, 0.0, CON_TOP + 0.07, SKIN_Z - 1.7, len, 0.1, 3.4, st.ceil, 0.8, 0.0, st.ceil, 0.40);
    }
    // stairs behind the landside doors
    for r in world.ramps.iter().filter(|r| r.term as usize == ti) {
        if r.a.distance(c2) < 140.0 {
            stairs(b, left, r, st, night, lit, t);
        }
    }
    // ragged-edge cells
    {
        let mut e = E { b, f: ident, left, len: 0.0, night, lit, t, seed: 3, door: 0, style: tc.style };
        let mut pieces: Vec<(Vec2, f32)> = Vec::new();
        for (c, sz) in &tc.sub {
            if c.distance(c2) > R_CELLS * 0.8 {
                continue;
            }
            let glow = 0.32 + 0.30 * lit;
            pieces.clear();
            floor_pieces(&world.ramps, ti, *c, *sz, &mut pieces);
            for (q, qs) in &pieces {
                e.tex(q.x, CON_FY - 0.07, q.y, *qs, 0.14, *qs, st.floor, st.floor_r.min(0.3), TEX_TERRAZZO, [*qs * 0.5, *qs * 0.5], glow * 0.45);
            }
            e.raw(MeshKind::Box, c.x, CON_TOP + 0.07, c.y, *sz, 0.14, *sz, st.ceil, 0.8, 0.0, st.ceil, 0.40);
        }
    }
    // floor and ceiling cells
    let floor_tex = !(tc.style == 2 || tc.style == 3);
    let ceil_tex = st.wood;
    let mut pieces: Vec<(Vec2, f32)> = Vec::new();
    for (k, c) in tc.cells.iter().enumerate() {
        if *left <= 0 {
            break;
        }
        let d = c.distance(c2);
        if d > R_CELLS {
            continue;
        }
        let h = hash(k as u32 * 31 + ti as u32 * 7);
        pieces.clear();
        floor_pieces(&world.ramps, ti, *c, CELL, &mut pieces);
        let mut e = E { b, f: ident, left, len: 0.0, night, lit, t, seed: h, door: 0, style: tc.style };
        let tint = 0.94 + 0.12 * h01(h);
        let fc = [st.floor[0] * tint, st.floor[1] * tint, st.floor[2] * tint];
        let glow = 0.32 + 0.30 * lit;
        for (q, qs) in &pieces {
            // polished terrazzo / porcelain tile (1 m tiles); the dark carpeted styles get the same pattern, tinted
            let _ = floor_tex;
            e.tex(q.x, CON_FY - 0.07, q.y, *qs, 0.14, *qs, fc, st.floor_r.min(0.3), TEX_TERRAZZO, [*qs * 0.5, *qs * 0.5], glow * 0.45);
        }
        // ceiling
        if ceil_tex {
            e.tex(c.x, CON_TOP + 0.07, c.y, CELL, 0.14, CELL, st.ceil, 0.7, TEX_WOOD, [2.0, 2.0], 0.40);
        } else {
            e.tex(c.x, CON_TOP + 0.07, c.y, CELL, 0.14, CELL, st.ceil, 0.9, TEX_ACOUSTIC, [CELL / 1.2, CELL / 1.2], 0.32);
        }
        let (ix, iz) = ((c.x / CELL).floor() as i32, (c.y / CELL).floor() as i32);
        if (ix + iz) & 1 == 0 {
            e.em(c.x, CON_TOP - 0.03, c.y, 0.5, 0.05, 3.0, WARM, 1.5);
        } else if d < 70.0 {
            e.cyl_em(c.x - 1.0, CON_TOP - 0.03, c.y - 1.0, 0.26, 0.04, WARM, 1.6);
            e.cyl_em(c.x + 1.0, CON_TOP - 0.03, c.y + 1.0, 0.26, 0.04, WARM, 1.6);
        }
        if tc.style == 0 && ix & 1 == 0 && d < 90.0 {
            // white ribs of the international terminal's soffit
            e.bx(c.x, CON_TOP - 0.28, c.y, 0.35, 0.4, CELL, [0.93, 0.93, 0.92], 0.5);
        }
    }
}

fn stairs(b: &mut SceneBatches, left: &mut i32, r: &Ramp, st: &Style, night: f32, lit: f32, t: f32) {
    let d = (r.b - r.a).normalize_or_zero();
    let l = r.a.distance(r.b);
    let fr = Frame { p: Vec3::new(r.a.x, 0.0, r.a.y), t: Vec3::new(d.y, 0.0, -d.x), o: Vec3::new(d.x, 0.0, d.y) };
    let mut e = E { b, f: fr, left, len: 0.0, night, lit, t, seed: 5, door: 0, style: 0 };
    let n = 22;
    let run = l / n as f32;
    let rise = (CON_FY - LAND_FY) / n as f32;
    let hw = r.w * 0.5;
    for i in 0..n {
        let top = LAND_FY + (i + 1) as f32 * rise;
        let z = (i as f32 + 0.5) * run;
        e.bx(0.0, top * 0.5, z, r.w, top, run + 0.02, dim(st.floor, 1.1), 0.5);
        e.em(0.0, top + 0.005, z + run * 0.5 - 0.03, r.w, 0.012, 0.05, [0.9, 0.9, 0.85], 0.35);
        for sg in [-1.0f32, 1.0] {
            e.lit_bx(sg * (hw + 0.14), (top + 1.0) * 0.5, z, 0.28, top + 1.0, run + 0.02, dim(st.wall, 0.9), 0.6, 0.12);
        }
    }
    // handrails and a lit sign above the first step
    for sg in [-1.0f32, 1.0] {
        let hl = ((l * l) + (CON_FY - LAND_FY).powi(2)).sqrt();
        let (dz, dy) = (l / hl, (CON_FY - LAND_FY) / hl);
        e.tilt(sg * (hw - 0.06), LAND_FY + (CON_FY - LAND_FY) * 0.5 + 0.95, l * 0.5, 0.05, 0.05, hl, dz, dy, [0.75, 0.77, 0.8], 0.3);
    }
    e.em(0.0, 3.0, 0.5, 2.4, 0.4, 0.06, SIGNS[2], 1.0);
    e.text("TO TERMINAL", 0.0, 3.0, 0.45, 0.22, [0.04, 0.12, 0.05], 1.0);
    // light spill: ceiling over the stair well
    for k in 0..3 {
        e.em(0.0, CON_TOP - 0.05, 2.0 + k as f32 * 3.5, 0.4, 0.05, 2.4, WARM, 1.5);
    }
}

fn elevator_lobby(e: &mut E, st: &Style, dist: f32) {
    let steel = [0.62, 0.64, 0.68];
    // lobby floor inlay and ceiling coffer
    e.bx(0.0, 0.015, 0.8, 7.0, 0.03, 7.0, st.accent, 0.4);
    e.bx(0.0, 0.03, 0.8, 6.5, 0.02, 6.5, dim(st.floor, 1.05), 0.3);
    e.em(0.0, CON_H - 0.05, 0.8, 5.0, 0.06, 5.0, WARM, 1.1);
    // shaft: solid back and sides in steel, glass side lights, open front with open doors
    let (hs, top) = (1.55f32, CON_H);
    e.bxm(0.0, top * 0.5, -hs, 3.2, top, 0.12, steel, 0.35, 0.8);
    for sg in [-1.0f32, 1.0] {
        e.bxm(sg * hs, top * 0.5, 0.0, 0.12, top, 3.2, dim(steel, 0.85), 0.35, 0.8);
        e.glass(sg * (hs - 0.1), 1.6, 0.0, 0.03, 2.4, [0.6, 0.78, 0.85], 0.16);
        e.bxm(sg * 1.15, top * 0.5, hs, 0.8, top, 0.14, steel, 0.35, 0.8);
        e.bxm(sg * 0.98, 1.1, hs + 0.1, 0.5, 2.2, 0.05, [0.7, 0.72, 0.75], 0.25, 0.9);
    }
    e.bxm(0.0, 2.35 + (top - 2.35) * 0.5, hs, 1.6, top - 2.35, 0.14, steel, 0.35, 0.8);
    // car interior
    e.bxm(0.0, 0.05, 0.0, 2.9, 0.1, 2.9, [0.25, 0.26, 0.28], 0.5, 0.4);
    e.em(0.0, 2.3, 0.0, 2.5, 0.05, 2.5, WARM, 1.6);
    e.bxm(0.0, 0.95, -1.45, 2.8, 0.06, 0.06, [0.8, 0.8, 0.82], 0.2, 0.9);
    for sg in [-1.0f32, 1.0] {
        e.bxm(sg * 1.4, 0.95, 0.0, 0.06, 0.06, 2.8, [0.8, 0.8, 0.82], 0.2, 0.9);
    }
    e.em(1.2, 1.2, 1.1, 0.18, 0.45, 0.04, [0.8, 0.9, 1.0], 0.8);
    // call panel and signage
    e.em(1.75, 1.2, 1.56, 0.22, 0.4, 0.05, [0.15, 0.8, 0.3], 1.1);
    e.em(0.0, 2.75, hs + 0.12, 2.6, 0.38, 0.05, SIGNS[2], 1.1);
    if dist < 40.0 {
        e.text("ATCT TOWER", 0.0, 2.75, hs + 0.16, 0.2, [0.02, 0.1, 0.04], 1.0);
    }
    e.glass(0.0, 4.2, hs + 0.05, 3.1, 1.6, [0.6, 0.78, 0.85], 0.14);
}

/// two-sided flight information stand
fn fids_stand(e: &mut E, tier: u8, back: bool) {
    e.bxm(0.0, 0.95, 0.0, 0.1, 1.9, 0.1, [0.15, 0.15, 0.17], 0.4, 0.6);
    e.bx(0.0, 1.9, 0.0, 1.3, 1.5, 0.12, [0.06, 0.07, 0.09], 0.4);
    for sg in [1.0f32, if back { -1.0 } else { 1.0 }] {
        e.em(0.0, 1.9, sg * 0.07, 1.2, 1.4, 0.02, [0.03, 0.08, 0.2], 1.0);
        for r in 0..7 {
            let y = 2.4 - r as f32 * 0.2;
            let c = if r == 0 { AMBER } else { [0.85, 0.9, 1.0] };
            e.em(-0.3, y, sg * 0.085, 0.4, 0.07, 0.01, c, 1.2);
            e.em(0.1, y, sg * 0.085, 0.3, 0.07, 0.01, c, 1.2);
            let st = [[0.2, 0.9, 0.3], AMBER, [0.9, 0.2, 0.2]][((e.seed >> r) % 3) as usize];
            e.em(0.45, y, sg * 0.085, 0.22, 0.07, 0.01, st, 1.2);
        }
        if tier == 0 && sg > 0.0 {
            e.text("DEPARTURES", 0.0, 2.55, 0.095, 0.1, AMBER, 1.2);
        }
    }
}

fn prop_draw(e: &mut E, p: &Prop, st: &Style, tier: u8) {
    let sd = p.seed;
    let pi = std::f32::consts::PI;
    match p.kind {
        K_COL => {
            if st.vault {
                e.raw(MeshKind::Cylinder, 0.0, CON_H * 0.5, 0.0, 0.8, CON_H, 0.8, dim(st.wall, 0.95), 0.4, 0.0, dim(st.wall, 0.95), 0.3);
            } else {
                e.lit_bx(0.0, CON_H * 0.5, 0.0, 0.75, CON_H, 0.75, dim(st.wall, 0.92), 0.5, 0.3);
            }
            e.bx(0.0, 1.1, 0.0, 0.8, 0.08, 0.8, st.accent, 0.4);
            e.bxm(0.0, 0.06, 0.0, 0.84, 0.12, 0.84, [0.3, 0.3, 0.32], 0.4, 0.6);
            e.em(0.0, CON_H - 0.5, 0.0, 0.8, 0.06, 0.8, WARM, 1.0);
        }
        K_SEATS => {
            for (ri, dir) in [1.0f32, -1.0].iter().enumerate() {
                e.bx(0.0, 0.46, dir * 0.30, 6.9, 0.08, 0.5, st.seat, 0.6);
                e.bx(0.0, 0.82, dir * 0.06, 6.9, 0.55, 0.08, st.seat, 0.6);
                for k in 0..4 {
                    let x = -3.0 + k as f32 * 2.0;
                    e.bxm(x, 0.55, dir * 0.30, 0.05, 0.14, 0.5, [0.7, 0.72, 0.75], 0.3, 0.8);
                }
                if tier < 2 {
                    for i in 0..12 {
                        let x = (i as f32 - 5.5) * 0.58;
                        let id = sd.wrapping_mul(13).wrapping_add(i * 7 + ri as u32 * 101);
                        if h01(id) < 0.3 {
                            e.pax(x, 0.0, dir * 0.32, if *dir > 0.0 { 0.0 } else { pi }, PaxPose::Sit, id, 0.0);
                            if h01(id + 1) < 0.4 {
                                e.case(x + 0.3, dir * 0.9, 0.0, id + 2);
                            }
                        }
                    }
                }
            }
            e.bxm(0.0, 0.25, 0.0, 6.7, 0.08, 0.12, [0.45, 0.46, 0.5], 0.4, 0.8);
            for k in 0..3 {
                e.bxm(-3.0 + k as f32 * 3.0, 0.13, 0.0, 0.07, 0.26, 0.7, [0.45, 0.46, 0.5], 0.4, 0.8);
            }
        }
        K_SHOP => {
            let sc = SIGNS[(sd % 8) as usize];
            let name = SHOP_NAMES[((sd >> 3) % 8) as usize];
            e.lit_bx(0.0, 1.6, -1.6, 5.2, 3.2, 0.12, dim(st.wall, 0.85), 0.6, 0.15);
            e.bx(0.0, 0.08, -1.4, 4.8, 0.16, 0.5, [0.15, 0.15, 0.18], 0.6);
            shop_props(e, ((sd >> 3) % 8) as usize, 2.45, 0.0, -1.54, 0.35, tier, sd);
            e.em(0.0, 3.05, -1.3, 4.8, 0.04, 0.3, WARM, 1.4);
            // counter, till and glass partitions
            e.bx(0.0, 0.52, 0.35, 4.4, 1.04, 0.7, st.accent, 0.4);
            e.bxm(0.0, 1.06, 0.35, 4.5, 0.05, 0.8, [0.88, 0.88, 0.9], 0.3, 0.2);
            e.bx(1.4, 1.25, 0.2, 0.35, 0.3, 0.3, [0.1, 0.1, 0.12], 0.4);
            e.em(1.4, 1.42, 0.12, 0.3, 0.2, 0.02, [0.3, 0.7, 1.0], 1.0);
            for sg in [-1.0f32, 1.0] {
                e.glass(sg * 2.5, 1.0, -0.6, 0.03, 2.0, [0.6, 0.78, 0.85], 0.16);
                e.bxm(sg * 2.5, 1.0, -0.6, 0.06, 2.0, 0.06, [0.7, 0.72, 0.75], 0.3, 0.8);
            }
            // lit fascia sign
            e.lit_bx(0.0, 3.15, 0.0, 5.0, 0.8, 0.2, sc, 0.4, 1.0);
            if tier == 0 {
                e.text(name, 0.0, 3.15, 0.14, 0.4, [0.99, 0.99, 0.97], 1.4);
            }
            e.pax(-0.6, 0.0, -0.55, 0.0, PaxPose::Stand, sd + 1, 0.0);
            if h01(sd + 2) < 0.7 {
                e.pax(0.4 + h01(sd + 3), 0.0, 1.35, pi, PaxPose::Stand, sd + 4, 0.0);
                if h01(sd + 5) < 0.5 {
                    e.case(1.9, 1.5, 0.0, sd + 6);
                }
            }
        }
        K_PLANT => {
            e.bx(0.0, 0.35, 0.0, 0.9, 0.7, 0.9, [0.24, 0.24, 0.26], 0.5);
            e.dome(0.0, 0.8, 0.0, 1.4, 1.3, [0.12, 0.34, 0.14]);
            e.dome(0.25, 1.45, 0.1, 1.0, 1.0, [0.16, 0.42, 0.18]);
            e.dome(-0.2, 2.0, -0.1, 0.8, 0.9, [0.18, 0.46, 0.20]);
        }
        K_FIDS => fids_stand(e, tier, true),
        K_ADVERT => {
            let c = SIGNS[(sd % 8) as usize];
            e.bxm(0.0, 1.3, 0.0, 1.7, 2.4, 0.14, [0.14, 0.14, 0.16], 0.4, 0.6);
            e.em(0.0, 1.3, 0.08, 1.55, 2.25, 0.02, dim(c, 0.9), 1.0);
            e.em(0.0, 1.6, 0.1, 0.8, 0.8, 0.02, [0.98, 0.98, 0.95], 1.0);
            e.em(0.0, 0.8, 0.1, 1.1, 0.12, 0.02, [0.98, 0.98, 0.95], 1.0);
        }
        K_BINS => {
            for (i, c) in [[0.18, 0.2, 0.22], [0.1, 0.3, 0.55], [0.12, 0.45, 0.2]].iter().enumerate() {
                let x = (i as f32 - 1.0) * 0.55;
                e.bx(x, 0.55, 0.0, 0.46, 1.1, 0.4, *c, 0.5);
                e.bx(x, 1.12, 0.0, 0.5, 0.05, 0.44, dim(*c, 0.7), 0.5);
            }
        }
        K_REST => {
            let wall = dim(st.wall, 0.95);
            for sg in [-1.0f32, 1.0] {
                e.bx(sg * 2.55, 1.65, 2.0, 2.9, 3.3, 0.2, wall, 0.5);
                e.bx(sg * 3.9, 1.65, 0.0, 0.2, 3.3, 4.2, wall, 0.5);
            }
            e.bx(0.0, 1.65, -2.0, 8.0, 3.3, 0.2, wall, 0.5);
            e.bx(0.0, 2.8, 2.0, 2.3, 1.0, 0.2, wall, 0.5);
            e.bx(0.0, 3.4, 0.0, 8.0, 0.2, 4.2, dim(wall, 0.8), 0.6);
            e.em(0.0, 1.2, 1.2, 2.0, 2.4, 0.05, dim(WARM, 0.55), 0.8);
            e.em(0.0, 3.0, 1.9, 1.0, 0.3, 0.05, SIGNS[3], 0.8);
            e.em(-1.9, 2.3, 2.12, 0.5, 0.7, 0.03, [0.1, 0.35, 0.9], 1.1);
            e.em(1.9, 2.3, 2.12, 0.5, 0.7, 0.03, [0.9, 0.15, 0.4], 1.1);
            e.bx(0.0, 3.1, 2.12, 8.0, 0.1, 0.04, st.accent, 0.4);
            if tier == 0 {
                e.text("RESTROOMS", 0.0, 3.62, 2.12, 0.22, [0.95, 0.95, 0.95], 1.0);
            }
        }
        K_INFO => {
            e.bx(0.0, 0.55, 0.0, 3.2, 1.1, 0.9, st.accent, 0.4);
            e.bxm(0.0, 1.12, 0.0, 3.3, 0.05, 1.0, [0.9, 0.9, 0.92], 0.3, 0.2);
            e.bx(0.0, 1.5, -0.2, 0.9, 0.5, 0.06, [0.05, 0.05, 0.07], 0.3);
            e.em(0.0, 1.5, -0.16, 0.8, 0.4, 0.02, [0.3, 0.6, 1.0], 1.0);
            e.cyl(0.0, 1.6, -0.5, 0.12, 3.2, [0.7, 0.72, 0.75], 0.3, 0.8);
            e.lit_bx(0.0, 3.2, -0.5, 1.4, 0.6, 0.12, SIGNS[1], 0.4, 1.0);
            if tier == 0 {
                e.text("INFO", 0.0, 3.2, -0.43, 0.35, [1.0, 1.0, 1.0], 1.4);
            }
            e.pax(0.0, 0.0, -0.55, 0.0, PaxPose::Stand, sd + 1, 0.0);
        }
        K_CAROUSEL => {
            let dark = [0.12, 0.12, 0.13];
            e.bxm(0.0, 0.3, 0.0, 5.4, 0.6, 3.9, [0.5, 0.5, 0.54], 0.4, 0.7);
            for sg in [-1.0f32, 1.0] {
                e.raw(MeshKind::Cylinder, sg * 2.7, 0.3, 0.0, 3.9, 0.6, 3.9, [0.5, 0.5, 0.54], 0.4, 0.7, [0.0; 3], 0.0);
                e.raw(MeshKind::Cylinder, sg * 2.7, 0.64, 0.0, 3.5, 0.08, 3.5, dark, 0.9, 0.0, [0.0; 3], 0.0);
            }
            e.bx(0.0, 0.64, 0.0, 5.4, 0.08, 3.5, dark, 0.9);
            e.bxm(0.0, 0.8, 0.0, 4.6, 0.32, 1.0, [0.6, 0.62, 0.66], 0.3, 0.8);
            for sg in [-1.0f32, 1.0] {
                e.bx(sg * 2.4, 0.9, 0.0, 0.1, 0.8, 0.9, [0.9, 0.7, 0.1], 0.6);
            }
            // bags riding the belt
            if tier < 2 {
                for k in 0..7 {
                    let a = (e.t * 0.12 + k as f32 / 7.0) * std::f32::consts::TAU;
                    let (x, z) = (a.cos() * 3.8, a.sin() * 1.5);
                    e.case(x, z, 0.68, sd.wrapping_add(k * 13));
                }
                for k in 0..4 {
                    let id = sd.wrapping_add(900 + k);
                    let (x, z) = ((k as f32 - 1.5) * 1.9, if k % 2 == 0 { 2.45 } else { -2.45 });
                    e.pax(x, 0.0, z, if z > 0.0 { pi } else { 0.0 }, if h01(id) < 0.3 { PaxPose::Phone } else { PaxPose::Stand }, id, 0.0);
                    if h01(id + 1) < 0.5 {
                        e.case(x + 0.5, z * 1.05, 0.0, id + 2);
                    }
                }
            }
            e.bxm(2.9, 2.0, 0.0, 0.08, 4.0, 0.08, [0.4, 0.4, 0.42], 0.4, 0.8);
            e.bxm(-2.9, 2.0, 0.0, 0.08, 4.0, 0.08, [0.4, 0.4, 0.42], 0.4, 0.8);
            e.lit_bx(0.0, 3.9, 0.0, 6.0, 0.8, 0.14, SIGNS[1], 0.4, 1.0);
            if tier == 0 {
                let s = format!("BAG CLAIM {}", 1 + (sd >> 4) % 8);
                e.text(&s, 0.0, 3.9, 0.1, 0.45, [1.0, 1.0, 1.0], 1.4);
                e.text(&s, 0.0, 3.9, -0.1, 0.45, [1.0, 1.0, 1.0], 1.4);
            }
        }
        K_SECURITY => {
            for ln in 0..3 {
                let x = (ln as f32 - 1.0) * 2.8;
                e.bxm(x, 0.6, 0.0, 0.95, 1.1, 1.7, [0.5, 0.52, 0.56], 0.45, 0.5);
                e.bx(x, 0.75, 0.86, 0.6, 0.55, 0.05, [0.02, 0.02, 0.03], 0.9);
                e.bx(x, 0.75, -0.86, 0.6, 0.55, 0.05, [0.02, 0.02, 0.03], 0.9);
                e.bxm(x, 0.45, -1.7, 0.7, 0.1, 1.6, [0.7, 0.72, 0.75], 0.3, 0.8);
                e.bxm(x, 0.45, 1.7, 0.7, 0.1, 1.6, [0.7, 0.72, 0.75], 0.3, 0.8);
                for k in 0..3 {
                    e.bx(x + 0.05, 0.55 + k as f32 * 0.12, 1.9, 0.5, 0.1, 0.42, [0.2, 0.22, 0.25], 0.6);
                }
                e.bxm(x - 0.7, 1.1, -2.2, 0.06, 2.2, 0.06, [0.7, 0.72, 0.75], 0.3, 0.8);
                e.bxm(x + 0.7, 1.1, -2.2, 0.06, 2.2, 0.06, [0.7, 0.72, 0.75], 0.3, 0.8);
                e.bxm(x, 2.2, -2.2, 1.5, 0.06, 0.06, [0.7, 0.72, 0.75], 0.3, 0.8);
                e.em(x, 1.18, 0.4, 0.3, 0.2, 0.02, [0.3, 0.9, 0.4], 1.0);
                // queue rails
                for k in 0..4 {
                    let z = 2.5 + k as f32 * 0.8;
                    e.bxm(x - 0.7, 0.5, z, 0.05, 1.0, 0.05, [0.2, 0.2, 0.22], 0.3, 0.8);
                    e.bxm(x + 0.7, 0.5, z, 0.05, 1.0, 0.05, [0.2, 0.2, 0.22], 0.3, 0.8);
                    e.bx(x + 0.7, 0.9, z + 0.4, 0.02, 0.05, 0.8, [0.1, 0.1, 0.45], 0.6);
                }
                if tier < 2 {
                    e.pax(x + 0.7, 0.0, -2.8, 0.0, PaxPose::Stand, sd + ln * 5 + 1, 0.0);
                    let id = sd.wrapping_add(ln * 9 + 40);
                    if h01(id) < 0.8 {
                        e.pax(x, 0.0, 3.1 + h01(id + 1) * 1.2, pi, PaxPose::Stand, id, 0.0);
                        e.case(x + 0.3, 3.0, 0.0, id + 3);
                    }
                    if h01(id + 4) < 0.6 {
                        e.pax(x, 0.0, 4.4 + h01(id + 5), pi, PaxPose::Phone, id + 6, 0.0);
                    }
                }
            }
            e.bxm(-4.1, 2.2, 0.0, 0.08, 4.4, 0.08, [0.4, 0.4, 0.42], 0.4, 0.8);
            e.bxm(4.1, 2.2, 0.0, 0.08, 4.4, 0.08, [0.4, 0.4, 0.42], 0.4, 0.8);
            e.lit_bx(0.0, 4.2, 0.0, 8.2, 0.8, 0.14, SIGNS[0], 0.4, 1.0);
            if tier == 0 {
                e.text("SECURITY CHECKPOINT", 0.0, 4.2, 0.1, 0.4, [1.0, 1.0, 1.0], 1.4);
            }
        }
        K_FOOD => {
            for (i, (x, z)) in [(-1.7, -1.1), (1.7, -1.1), (-1.7, 1.2), (1.7, 1.2)].iter().enumerate() {
                e.cyl(*x, 0.74, *z, 0.95, 0.05, [0.82, 0.8, 0.76], 0.4, 0.0);
                e.cyl(*x, 0.37, *z, 0.1, 0.74, [0.3, 0.3, 0.32], 0.4, 0.8);
                for (cx, cz, face) in [(-0.75f32, 0.0f32, pi * 0.5), (0.75, 0.0, -pi * 0.5)] {
                    e.bx(x + cx, 0.45, z + cz, 0.42, 0.06, 0.42, st.accent, 0.5);
                    e.bx(x + cx + cx.signum() * 0.2, 0.7, z + cz, 0.05, 0.5, 0.42, st.accent, 0.5);
                    let id = sd.wrapping_mul(7).wrapping_add(i as u32 * 3 + (cx > 0.0) as u32);
                    if tier < 2 && h01(id) < 0.55 {
                        e.pax(x + cx, 0.0, z + cz, face, PaxPose::Sit, id, 0.0);
                    }
                }
                e.bx(*x, 0.8, *z, 0.2, 0.08, 0.2, [0.9, 0.9, 0.9], 0.5);
            }
            e.cyl(0.0, 2.0, 0.0, 0.12, 4.0, [0.4, 0.4, 0.42], 0.4, 0.8);
            e.lit_bx(0.0, 4.2, 0.0, 2.6, 0.55, 0.14, SIGNS[6], 0.4, 1.0);
            if tier == 0 {
                e.text("FOOD COURT", 0.0, 4.2, 0.1, 0.3, [1.0, 1.0, 1.0], 1.4);
            }
        }
        K_WALK => {
            if tier >= 2 {
                return;
            }
            let sp = 0.7 + h01(sd + 3) * 0.5;
            // long route (+-8 m) with a pause at each end, so people clearly come and go
            let (x, dir, moving) = pingpong_pause(e.t * sp * 0.03 + h01(sd + 1), 0.12);
            let face = if dir > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
            let wx = x * 8.0;
            let pose = if moving { PaxPose::Walk } else if h01(sd + 13) < 0.5 { PaxPose::Phone } else { PaxPose::Stand };
            e.pax(wx, 0.0, 0.0, face, pose, sd + 7, e.t * 6.0 * sp + h01(sd) * 6.0);
            e.case(wx - dir * 0.5, 0.25, 0.0, sd + 9);
            if h01(sd + 11) < 0.5 {
                e.pax(wx - dir * 1.1, 0.0, -0.5, face, if moving { PaxPose::Walk } else { PaxPose::Stand }, sd + 12, e.t * 6.0 * sp + 2.0);
            }
        }
        K_TALK => {
            if tier >= 2 {
                return;
            }
            e.pax(-0.45, 0.0, 0.0, std::f32::consts::FRAC_PI_2, PaxPose::Stand, sd + 1, 0.0);
            e.pax(0.45, 0.0, 0.1, -std::f32::consts::FRAC_PI_2, if h01(sd) < 0.3 { PaxPose::Phone } else { PaxPose::Stand }, sd + 2, 0.0);
            if h01(sd + 3) < 0.6 {
                e.pax(0.0, 0.0, -0.8, 0.0, PaxPose::Stand, sd + 4, 0.0);
            }
            e.case(-0.9, -0.3, 0.0, sd + 5);
            e.case(0.9, 0.3, 0.0, sd + 6);
        }
        K_CLEAN => {
            if tier >= 2 {
                return;
            }
            // cleaner pushing a janitor cart along the concourse, a wet-floor sign left behind
            let (x, dir) = pingpong(e.t * 0.032 + h01(sd + 1));
            let wx = x * 5.5;
            let face = if dir > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
            e.pax(wx - dir * 0.15, 0.0, 0.0, face, PaxPose::Walk, sd + 7, e.t * 4.2 + h01(sd) * 6.0);
            let cx = wx + dir * 0.95;
            e.bxm(cx, 0.52, 0.0, 0.95, 0.55, 0.55, [0.16, 0.30, 0.55], 0.5, 0.2);
            e.bx(cx - dir * 0.1, 0.92, 0.0, 0.5, 0.28, 0.45, [0.10, 0.10, 0.12], 0.7);
            e.bxm(cx + dir * 0.52, 0.78, 0.0, 0.05, 0.9, 0.5, [0.7, 0.72, 0.75], 0.3, 0.8);
            e.cyl(cx - dir * 0.42, 0.62, 0.0, 0.07, 1.25, [0.55, 0.38, 0.2], 0.6, 0.0);
            let sx = (wx - dir * 3.4).clamp(-6.2, 6.2);
            e.bx(sx, 0.32, 0.5, 0.34, 0.62, 0.12, [0.98, 0.82, 0.08], 0.5);
            e.bx(sx, 0.34, 0.56, 0.2, 0.22, 0.02, [0.08, 0.08, 0.08], 0.6);
            // a wet patch the cleaner has just mopped
            e.raw(MeshKind::Cylinder, sx + dir * 1.2, 0.012, 0.5, 2.4, 0.015, 1.4, [0.35, 0.37, 0.40], 0.05, 0.2, [0.0; 3], 0.0);
        }
        K_GUARD => {
            if tier >= 2 {
                return;
            }
            // security guard on a slow patrol: dark uniform, hi-vis stripe, now and then stopping to scan the hall
            let (x, dir) = pingpong(e.t * 0.02 + h01(sd + 1));
            let wx = x * 8.0;
            let face = if dir > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
            e.pax(wx, 0.0, 0.0, face, PaxPose::Walk, sd + 7, e.t * 5.2 + h01(sd) * 6.0);
            e.raw(MeshKind::Box, wx, 1.18, 0.0, 0.30, 0.58, 0.50, [0.04, 0.06, 0.15], 0.7, 0.0, [0.0; 3], 0.0);
            e.raw(MeshKind::Box, wx, 1.36, 0.0, 0.33, 0.07, 0.52, [0.95, 0.85, 0.15], 0.4, 0.0, [0.5, 0.45, 0.05], 0.4);
            e.raw(MeshKind::Box, wx, 1.77, 0.0, 0.24, 0.07, 0.26, [0.04, 0.06, 0.15], 0.7, 0.0, [0.0; 3], 0.0);
        }
        K_KIDS => {
            if tier >= 2 {
                return;
            }
            // two kids chasing each other in circles while a parent waits with the bags
            let (cx, cz) = (0.0f32, 0.0f32);
            let rad = 2.6;
            let spd = 1.1 + h01(sd) * 0.5;
            for k in 0..2u32 {
                let a = e.t * spd * 0.9 + h01(sd + 3) * 6.3 - k as f32 * 0.85;
                let (px, pz) = (cx + a.cos() * rad, cz + a.sin() * rad * 0.8);
                let (dx, dz) = (-a.sin() * rad, a.cos() * rad * 0.8);
                let face = dx.atan2(dz);
                crew::set_pax_scale(if k == 0 { 0.60 } else { 0.68 });
                e.pax(px, 0.0, pz, face, PaxPose::Walk, sd + 31 + k, e.t * 11.0 * spd + k as f32 * 2.0);
                crew::set_pax_scale(0.0);
            }
            e.pax(0.4, 0.0, 0.2, 0.0, PaxPose::Phone, sd + 5, 0.0);
            e.case(-0.4, 0.4, 0.0, sd + 6);
            e.case(0.0, 0.7, 0.0, sd + 8);
            e.raw(MeshKind::Box, 0.9, 0.38, 0.5, 0.4, 0.7, 0.3, [0.2, 0.55, 0.85], 0.5, 0.0, [0.0; 3], 0.0);
        }
        K_LOST => {
            // an unattended bag: cones, a guard on the radio, a worried passenger pointing it out
            e.case(0.0, 0.0, 0.0, sd + 1);
            e.case(0.35, 0.15, 0.0, sd + 2);
            for (cx, cz) in [(-0.9f32, -0.9f32), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
                e.raw(MeshKind::Cone, cx, 0.3, cz, 0.30, 0.6, 0.30, [1.0, 0.38, 0.06], 0.6, 0.0, [0.0; 3], 0.0);
                e.raw(MeshKind::Box, cx, 0.34, cz, 0.20, 0.08, 0.20, [0.95, 0.95, 0.95], 0.5, 0.0, [0.0; 3], 0.0);
            }
            if tier < 2 {
                e.pax(-2.0, 0.0, 0.5, std::f32::consts::FRAC_PI_2, PaxPose::Phone, sd + 3, 0.0);
                e.pax(2.1, 0.0, -0.3, -std::f32::consts::FRAC_PI_2, PaxPose::Stand, sd + 4, 0.0);
                e.raw(MeshKind::Box, 2.1, 1.16, -0.3, 0.30, 0.56, 0.50, [0.04, 0.06, 0.15], 0.7, 0.0, [0.0; 3], 0.0);
                e.raw(MeshKind::Box, 2.1, 1.34, -0.3, 0.33, 0.07, 0.52, [0.95, 0.85, 0.15], 0.4, 0.0, [0.5, 0.45, 0.05], 0.4);
                e.pax(-1.4, 0.0, -1.9, 0.0, PaxPose::Stand, sd + 9, 0.0);
            }
        }
        _ => {}
    }
}
