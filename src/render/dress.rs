//! Building dressing for every baked airport (it started at KSFO): everything the surveyed footprint extrusions lack.  Rooftop plant (HVAC, fans, bulkheads),
//! parapets with coping, curtain-wall glazing with mullions and slab fins (offices, hotels), open parking decks with slab
//! edges / columns / lit bays (garages, rental-car facility), barrel-vault roofs and lit doors (hangars), dock doors and
//! canopies (cargo), glowing roof signs, obstruction lights and the guideway on elevated rail lines.  The placements are
//! computed once per airport from `assets/real/<ICAO>.geo` (on the same terrain base heights as the extruded buildings);
//! every frame only the instances near the camera are replayed.
use super::SceneBatches;
use super::{TEX_CONCRETE, TEX_ENAMEL, TEX_WINDOWS};
use crate::data::airports::AirportDef;
use crate::data::real::geo::{self, GeoData};
use crate::render::mesh::{inst, inst_tex, make_transform, InstanceRaw, MeshKind};
use glam::{Vec2, Vec3};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Garage,
    Hangar,
    Cargo,
    Office,
    Small,
}

struct Bld {
    pts: Vec<Vec2>,
    h: f32,
    kind: Kind,
    c: Vec2,
    radius: f32,
    seed: u32,
    /// Terrain height under the footprint (the lowest point, as `geomesh` extrudes it): 0 on the flattened airfield.
    base: f32,
}

struct Stat {
    mesh: MeshKind,
    item: InstanceRaw,
    c: Vec3,
    r2: f32,
    e_day: f32,
    e_night: f32,
}

struct Dress {
    stats: Vec<Stat>,
    blds: Vec<Bld>,
}

/// The dressing of the current airport (rebuilt when the airport changes).
static DRESS: Mutex<Option<(&'static str, Arc<Dress>)>> = Mutex::new(None);

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn h01(x: u32) -> f32 {
    (hash(x) & 0xffff) as f32 / 65535.0
}

fn area(p: &[Vec2]) -> f32 {
    let n = p.len();
    (0..n).map(|i| p[i].x * p[(i + 1) % n].y - p[(i + 1) % n].x * p[i].y).sum::<f32>() * 0.5
}
fn pip(poly: &[Vec2], p: Vec2) -> bool {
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
fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}
fn edge_dist(poly: &[Vec2], p: Vec2) -> f32 {
    (0..poly.len()).map(|i| seg_dist(p, poly[i], poly[(i + 1) % poly.len()])).fold(f32::MAX, f32::min)
}

struct Builder {
    v: Vec<Stat>,
    /// Added to every item's height: the terrain base of the building being dressed.
    y_off: f32,
}

impl Builder {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, mesh: MeshKind, c: Vec3, size: Vec3, yaw: f32, pitch: f32, rgb: [f32; 3], rough: f32, metal: f32, em: [f32; 3], e_day: f32, e_night: f32, r: f32) {
        let c = c + Vec3::Y * self.y_off;
        let item = inst(make_transform(c, yaw, pitch, 0.0, size), rgb, 1.0, em, 0.0, rough, metal, 0.0, false);
        self.v.push(Stat { mesh, item, c, r2: r * r, e_day, e_night });
    }
    /// Instance with an explicit pattern mode and raw `tex_params` (procedural shader materials).
    #[allow(clippy::too_many_arguments)]
    fn add_pm(&mut self, mesh: MeshKind, c: Vec3, size: Vec3, yaw: f32, pitch: f32, rgb: [f32; 3], rough: f32, metal: f32, pmode: f32, tex: [f32; 4], em: [f32; 3], e_night: f32, r: f32) {
        let c = c + Vec3::Y * self.y_off;
        let mut item = inst(make_transform(c, yaw, pitch, 0.0, size), rgb, 1.0, em, 0.0, rough, metal, pmode, false);
        item.tex_params = tex;
        self.v.push(Stat { mesh, item, c, r2: r * r, e_day: 0.0, e_night });
    }
    #[allow(clippy::too_many_arguments)]
    fn add_tex(&mut self, mesh: MeshKind, c: Vec3, size: Vec3, yaw: f32, rgb: [f32; 3], rough: f32, metal: f32, em: [f32; 3], e_night: f32, layer: u32, uv: [f32; 2], blend: f32, r: f32) {
        let c = c + Vec3::Y * self.y_off;
        let item = inst_tex(make_transform(c, yaw, 0.0, 0.0, size), rgb, 1.0, em, 0.0, rough, metal, 0.0, false, layer, uv, blend);
        self.v.push(Stat { mesh, item, c, r2: r * r, e_day: 0.0, e_night });
    }
}

fn build(ap: &AirportDef, g: &GeoData) -> Dress {
    use geo::*;
    let mut b = Builder { v: Vec::new(), y_off: 0.0 };
    let ter = crate::render::geomesh::Terrain::load(ap.icao, ap.elevation_ft);
    let term_c: Vec<Vec2> = g
        .polys
        .iter()
        .filter(|p| p.kind == P_TERMINAL && p.pts.len() >= 3)
        .map(|p| p.pts.iter().map(|q| Vec2::new(q[0], q[1])).sum::<Vec2>() / p.pts.len() as f32)
        .collect();
    // ---- gather and classify buildings
    let mut cand: Vec<(f32, Bld)> = Vec::new();
    for (pi, p) in g.polys.iter().enumerate() {
        if !matches!(p.kind, P_BUILDING | P_HANGAR | P_PARKING) || p.pts.len() < 3 || p.height < 3.0 {
            continue;
        }
        let pts: Vec<Vec2> = p.pts.iter().map(|q| Vec2::new(q[0], q[1])).collect();
        let a = area(&pts).abs();
        let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
        if a < 700.0 || c.length() > 2600.0 {
            continue;
        }
        let near_term = term_c.iter().any(|t| t.distance(c) < 520.0);
        let kind = if p.kind == P_HANGAR {
            Kind::Hangar
        } else if p.kind == P_PARKING || (near_term && (5000.0..90000.0).contains(&a) && (7.0..32.0).contains(&p.height)) {
            Kind::Garage
        } else if a > 6000.0 && p.height <= 16.0 {
            Kind::Cargo
        } else if p.height >= 12.0 {
            Kind::Office
        } else {
            Kind::Small
        };
        let radius = pts.iter().map(|q| q.distance(c)).fold(0.0, f32::max);
        let base = pts.iter().chain(std::iter::once(&c)).map(|q| ter.ground(q.x, q.y)).fold(f32::MAX, f32::min);
        cand.push((a, Bld { pts, h: p.height, kind, c, radius, seed: pi as u32, base }));
    }
    cand.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal));
    cand.truncate(520);
    let blds: Vec<Bld> = cand.into_iter().map(|c| c.1).collect();

    let concrete = [0.62, 0.62, 0.60];
    let _grey = [0.62, 0.65, 0.68];
    for bl in &blds {
        b.y_off = bl.base;
        let n = bl.pts.len();
        let a = area(&bl.pts);
        let ccw = a > 0.0;
        let h = bl.h;
        let sd = bl.seed.wrapping_mul(7919);
        let big_r = bl.radius + 1500.0;
        // OBB for hangars / cargo
        let mut ax = Vec2::X;
        let mut best = f32::MAX;
        for k in 0..n {
            let d = (bl.pts[(k + 1) % n] - bl.pts[k]).normalize_or_zero();
            if d == Vec2::ZERO {
                continue;
            }
            let np = Vec2::new(-d.y, d.x);
            let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for q in &bl.pts {
                let (u, v) = (q.dot(d), q.dot(np));
                u0 = u0.min(u);
                u1 = u1.max(u);
                v0 = v0.min(v);
                v1 = v1.max(v);
            }
            let ar = (u1 - u0) * (v1 - v0);
            if ar < best {
                best = ar;
                ax = d;
            }
        }
        let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let np_ax = Vec2::new(-ax.y, ax.x);
        for q in &bl.pts {
            u0 = u0.min(q.dot(ax));
            u1 = u1.max(q.dot(ax));
            v0 = v0.min(q.dot(np_ax));
            v1 = v1.max(q.dot(np_ax));
        }
        let (obb_l, obb_w) = (u1 - u0, v1 - v0);
        let oc = ax * ((u0 + u1) * 0.5) + np_ax * ((v0 + v1) * 0.5);
        let yaw_ax = ax.x.atan2(-ax.y).to_degrees();

        // ---- per-edge items: parapet, glazing, deck bays
        let floors = ((h - 1.0) / 3.15).floor().max(1.0) as i32;
        for k in 0..n {
            let (p0, p1) = (bl.pts[k], bl.pts[(k + 1) % n]);
            let len = p0.distance(p1);
            if len < 2.5 {
                continue;
            }
            let d = (p1 - p0) / len;
            let out = if ccw { Vec2::new(d.y, -d.x) } else { Vec2::new(-d.y, d.x) };
            let mid = (p0 + p1) * 0.5;
            let yaw = d.x.atan2(-d.y).to_degrees();
            // parapet with coping
            let pm = mid - out * 0.2;
            b.add(MeshKind::Box, Vec3::new(pm.x, h + 0.5, pm.y), Vec3::new(0.35, 1.0, len), yaw, 0.0, concrete, 0.8, 0.0, [0.0; 3], 0.0, 0.0, big_r);
            b.add(MeshKind::Box, Vec3::new(pm.x, h + 1.04, pm.y), Vec3::new(0.52, 0.09, len + 0.1), yaw, 0.0, [0.75, 0.76, 0.77], 0.5, 0.2, [0.0; 3], 0.0, 0.0, 700.0);
            match bl.kind {
                Kind::Office if len > 5.0 => {
                    // curtain-wall glazing proud of the extrusion, slab-edge fins and a roof-line soffit light
                    let gp = mid + out * 0.3;
                    let gh = (h - 1.4).max(3.0);
                    b.add_tex(MeshKind::Box, Vec3::new(gp.x, 0.7 + gh * 0.5, gp.y), Vec3::new(0.16, gh, len - 0.4), yaw, [0.11, 0.17, 0.23], 0.12, 0.55, [1.0, 0.86, 0.6], 0.0, TEX_WINDOWS, [(len / 3.0).max(1.0), (gh / 3.6).max(1.0)], 0.94, 1300.0);
                    for f in 0..floors {
                        let fy = 0.7 + (f + 1) as f32 * 3.6;
                        if fy < h {
                            b.add(MeshKind::Box, Vec3::new(gp.x + out.x * 0.12, fy, gp.y + out.y * 0.12), Vec3::new(0.34, 0.5, len), yaw, 0.0, [0.78, 0.79, 0.8], 0.4, 0.4, [0.0; 3], 0.0, 0.0, 900.0);
                        }
                    }
                }
                Kind::Garage if len > 6.0 => {
                    // open deck levels: slab edges, dark bays with a fluorescent ceiling strip, columns
                    let first = 4.6;
                    let lv = (((h - first) / 3.2).floor() as i32).max(0);
                    for f in 0..=lv {
                        let fy = if f == 0 { 0.0 } else { first + (f - 1) as f32 * 3.2 };
                        let bay_h = 2.3;
                        if fy + bay_h + 0.4 > h + 0.2 {
                            break;
                        }
                        let bp = mid + out * 0.24;
                        b.add(MeshKind::Box, Vec3::new(bp.x, fy + 0.35 + bay_h * 0.5, bp.y), Vec3::new(0.2, bay_h, (len - 1.2).max(1.0)), yaw, 0.0, [0.025, 0.027, 0.03], 0.9, 0.0, [1.0, 0.92, 0.7], 0.0, 0.0, 700.0);
                        b.add(MeshKind::Box, Vec3::new(bp.x - out.x * 0.1, fy + 0.35 + bay_h - 0.1, bp.y - out.y * 0.1), Vec3::new(0.2, 0.12, (len - 1.6).max(1.0)), yaw, 0.0, [0.9, 0.95, 1.0], 0.3, 0.0, [0.85, 0.93, 1.0], 0.06, 2.6, 700.0);
                        let sp = mid + out * 0.34;
                        b.add(MeshKind::Box, Vec3::new(sp.x, fy + bay_h + 0.62, sp.y), Vec3::new(0.5, 0.78, len), yaw, 0.0, [0.72, 0.72, 0.70], 0.85, 0.0, [0.0; 3], 0.0, 0.0, 1200.0);
                    }
                    let cols = (len / 8.0).floor() as i32;
                    for ci in 0..=cols {
                        let cp = p0 + d * (ci as f32 / cols.max(1) as f32 * len) + out * 0.3;
                        b.add(MeshKind::Box, Vec3::new(cp.x, h * 0.5, cp.y), Vec3::new(0.55, h, 0.55), yaw, 0.0, [0.74, 0.74, 0.72], 0.8, 0.0, [0.0; 3], 0.0, 0.0, 900.0);
                    }
                }
                Kind::Cargo if len > 10.0 => {
                    // metal cladding band, dock doors, wall-pack lights
                    let sp = mid + out * 0.12;
                    b.add_tex(MeshKind::Box, Vec3::new(sp.x, h * 0.5 + 0.2, sp.y), Vec3::new(0.14, h - 0.6, len - 0.2), yaw, [0.72, 0.76, 0.80], 0.45, 0.6, [0.0; 3], 0.0, TEX_ENAMEL, [(len / 2.0).max(1.0), 1.0], 0.45, 1300.0);
                    if len > 24.0 {
                        let nd = (len / 12.0).floor() as i32;
                        for di in 0..nd {
                            let dp = p0 + d * ((di as f32 + 0.5) / nd as f32 * len) + out * 0.22;
                            b.add(MeshKind::Box, Vec3::new(dp.x, 1.8, dp.y), Vec3::new(0.2, 3.5, 3.1), yaw, 0.0, [0.16, 0.17, 0.19], 0.6, 0.3, [1.0, 0.8, 0.4], 0.0, 0.35, 650.0);
                            b.add(MeshKind::Box, Vec3::new(dp.x + out.x * 0.15, 0.5, dp.y + out.y * 0.15), Vec3::new(0.2, 0.9, 3.4), yaw, 0.0, [0.95, 0.75, 0.05], 0.7, 0.0, [0.0; 3], 0.0, 0.0, 450.0);
                            let wp = dp + out * 0.4;
                            b.add(MeshKind::Box, Vec3::new(wp.x, 4.3, wp.y), Vec3::new(0.3, 0.2, 0.5), yaw, 0.0, [0.9, 0.9, 0.9], 0.4, 0.0, [1.0, 0.95, 0.85], 0.1, 6.0, 900.0);
                        }
                    }
                }
                _ => {}
            }
        }

        // ---- type specific masses
        match bl.kind {
            Kind::Hangar => {
                let rise = (obb_w * 0.16).clamp(3.0, 9.0);
                // standing-seam barrel vault (pmode 68: seams over the arch every 0.6 m, tex_params.y = vault length)
                b.add_pm(MeshKind::Cylinder, Vec3::new(oc.x, h, oc.y), Vec3::new(obb_w * 0.99, obb_l * 0.99, rise * 2.0), yaw_ax, 90.0, [0.74, 0.77, 0.80], 0.4, 0.55, 68.0, [0.0, obb_l * 0.99, 1.0, 0.0], [0.0; 3], 0.0, big_r);
                // sliding hangar doors on both short ends (pmode 67: ~12 m leaves, sheeting ribs, vision panels glowing at
                // night, wicket doors, kick band, leaf numbers), the head track box above and a concrete threshold
                let dw = obb_w * 0.84;
                let dh = h * 0.86;
                let leaves = (dw / 12.0).round().max(2.0);
                for s in [-1.0f32, 1.0] {
                    let ep = oc + ax * (s * (obb_l * 0.5 + 0.25));
                    b.add_pm(MeshKind::Box, Vec3::new(ep.x, dh * 0.5, ep.y), Vec3::new(dw, dh, 0.3), yaw_ax, 0.0, [0.84, 0.86, 0.88], 0.48, 0.35, 67.0, [7.0, leaves, dh, 0.0], [0.0; 3], 0.0, 1100.0);
                    let tp = oc + ax * (s * (obb_l * 0.5 + 0.55));
                    b.add(MeshKind::Box, Vec3::new(tp.x, dh + 0.55, tp.y), Vec3::new(dw + 2.0, 1.1, 0.9), yaw_ax, 0.0, [0.56, 0.58, 0.60], 0.5, 0.5, [0.0; 3], 0.0, 0.0, 1100.0);
                    let thp = oc + ax * (s * (obb_l * 0.5 + 2.2));
                    b.add_tex(MeshKind::Box, Vec3::new(thp.x, 0.04, thp.y), Vec3::new(dw + 2.0, 0.1, 4.0), yaw_ax, [0.66, 0.66, 0.64], 0.85, 0.0, [0.0; 3], 0.0, TEX_CONCRETE, [dw / 6.0, 1.0], 0.8, 700.0);
                }
            }
            Kind::Cargo | Kind::Small | Kind::Office | Kind::Garage => {}
        }

        // ---- rooftop plant
        let nunits = {
            let step = (area(&bl.pts).abs().sqrt() / 9.0).clamp(9.0, 17.0);
            let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for q in &bl.pts {
                x0 = x0.min(q.x);
                x1 = x1.max(q.x);
                z0 = z0.min(q.y);
                z1 = z1.max(q.y);
            }
            let mut cnt = 0;
            let mut x = x0 + step * 0.5;
            let mut gi = 0u32;
            while x < x1 && cnt < 70 {
                let mut z = z0 + step * 0.5;
                while z < z1 && cnt < 70 {
                    gi += 1;
                    let hh = h01(sd.wrapping_add(gi * 977));
                    let p = Vec2::new(x + (hh - 0.5) * step * 0.4, z + (h01(sd ^ gi.wrapping_mul(131)) - 0.5) * step * 0.4);
                    z += step;
                    if hh > 0.42 || !pip(&bl.pts, p) || edge_dist(&bl.pts, p) < 3.5 {
                        continue;
                    }
                    cnt += 1;
                    let kindsel = h01(sd.wrapping_add(gi * 31));
                    let yaw = hh * 360.0;
                    if kindsel < 0.55 {
                        // packaged rooftop unit with louvres and a fan
                        let (w, l, uh) = (1.8 + kindsel * 2.5, 2.6 + hh * 3.0, 1.0 + kindsel);
                        b.add(MeshKind::Box, Vec3::new(p.x, h + uh * 0.5 + 0.12, p.y), Vec3::new(w, uh, l), yaw, 0.0, [0.66, 0.68, 0.70], 0.5, 0.5, [0.0; 3], 0.0, 0.0, 650.0);
                        b.add(MeshKind::Cylinder, Vec3::new(p.x, h + uh + 0.2, p.y), Vec3::new(w * 0.55, 0.12, w * 0.55), 0.0, 0.0, [0.1, 0.1, 0.11], 0.7, 0.4, [0.0; 3], 0.0, 0.0, 400.0);
                    } else if kindsel < 0.78 {
                        // chiller / cooling tower: round tank with a fan shroud
                        b.add(MeshKind::Cylinder, Vec3::new(p.x, h + 1.4, p.y), Vec3::new(2.8, 2.6, 2.8), 0.0, 0.0, [0.55, 0.6, 0.64], 0.55, 0.45, [0.0; 3], 0.0, 0.0, 650.0);
                        b.add(MeshKind::Cylinder, Vec3::new(p.x, h + 2.75, p.y), Vec3::new(2.0, 0.12, 2.0), 0.0, 0.0, [0.08, 0.08, 0.09], 0.7, 0.4, [0.0; 3], 0.0, 0.0, 400.0);
                    } else {
                        // exhaust stack / vent pipe
                        b.add(MeshKind::Cylinder, Vec3::new(p.x, h + 1.6, p.y), Vec3::new(0.5, 3.2, 0.5), 0.0, 0.0, [0.5, 0.52, 0.55], 0.5, 0.6, [0.0; 3], 0.0, 0.0, 500.0);
                        b.add(MeshKind::Cone, Vec3::new(p.x, h + 3.4, p.y), Vec3::new(0.8, 0.4, 0.8), 0.0, 0.0, [0.45, 0.47, 0.5], 0.5, 0.6, [0.0; 3], 0.0, 0.0, 400.0);
                    }
                }
                x += step;
            }
            cnt
        };
        let _ = nunits;
        // stair / elevator bulkhead with a lit door and a mechanical screen
        if area(&bl.pts).abs() > 1600.0 {
            let sp = bl.c + ax * ((h01(sd + 5) - 0.5) * obb_l * 0.3);
            if pip(&bl.pts, sp) && edge_dist(&bl.pts, sp) > 5.0 {
                b.add(MeshKind::ChamferBox, Vec3::new(sp.x, h + 1.7, sp.y), Vec3::new(5.0, 3.4, 4.2), yaw_ax, 0.0, [0.66, 0.66, 0.64], 0.8, 0.0, [1.0, 0.9, 0.65], 0.0, 0.0, 900.0);
                let dp = sp + ax * 2.15;
                b.add(MeshKind::Box, Vec3::new(dp.x, h + 1.1, dp.y), Vec3::new(1.0, 2.0, 0.12), yaw_ax, 0.0, [0.9, 0.85, 0.7], 0.5, 0.0, [1.0, 0.85, 0.5], 0.2, 2.5, 500.0);
            }
        }
        // glowing roof sign (hotels / offices) and tall-building crown
        if bl.kind == Kind::Office && h >= 16.0 && obb_l > 18.0 {
            const PAL: [[f32; 3]; 5] = [[0.95, 0.10, 0.10], [0.15, 0.45, 1.0], [0.1, 0.85, 0.55], [1.0, 0.8, 0.2], [0.95, 0.95, 1.0]];
            let col = PAL[(hash(sd) % 5) as usize];
            for s in [-1.0f32, 1.0] {
                let sp = oc + np_ax * (s * (obb_w * 0.5 - 0.6));
                let nrm = np_ax * s;
                let _ = nrm;
                b.add(MeshKind::Box, Vec3::new(sp.x, h + 2.4, sp.y), Vec3::new(0.35, 1.5, (obb_l * 0.38).min(26.0)), yaw_ax, 0.0, col, 0.3, 0.0, col, 0.4, 3.4, 1800.0);
            }
        }
    }

    // ---- AirTrain guideway on every elevated rail line near the field
    b.y_off = 0.0;
    for l in g.lines.iter().filter(|l| l.kind == L_RAIL && l.level > 0) {
        let h = (l.level as f32 * 6.5).min(8.0);
        for w in l.pts.windows(2) {
            let (p0, p1) = (Vec2::new(w[0][0], w[0][1]), Vec2::new(w[1][0], w[1][1]));
            if p0.length() > 3000.0 {
                continue;
            }
            let len = p0.distance(p1);
            if len < 1.0 {
                continue;
            }
            let d = (p1 - p0) / len;
            let yaw = d.x.atan2(-d.y).to_degrees();
            let mid = (p0 + p1) * 0.5;
            b.add(MeshKind::Box, Vec3::new(mid.x, h - 0.6, mid.y), Vec3::new(4.2, 1.3, len + 0.3), yaw, 0.0, [0.72, 0.72, 0.70], 0.8, 0.0, [0.0; 3], 0.0, 0.0, 1600.0);
            let rn = Vec2::new(-d.y, d.x);
            for s in [-1.0f32, 1.0] {
                let q = mid + rn * (s * 2.05);
                b.add(MeshKind::Box, Vec3::new(q.x, h + 0.35, q.y), Vec3::new(0.14, 0.7, len + 0.3), yaw, 0.0, [0.74, 0.75, 0.76], 0.6, 0.2, [0.4, 0.7, 1.0], 0.0, 0.25, 1200.0);
            }
            b.add(MeshKind::Box, Vec3::new(mid.x, h + 0.08, mid.y), Vec3::new(1.2, 0.1, len + 0.2), yaw, 0.0, [0.15, 0.15, 0.17], 0.8, 0.3, [0.0; 3], 0.0, 0.0, 900.0);
            let np = (len / 22.0).ceil().max(1.0) as i32;
            for i in 0..np {
                let q = p0 + d * ((i as f32 + 0.5) / np as f32 * len);
                b.add_tex(MeshKind::Box, Vec3::new(q.x, (h - 1.2) * 0.5, q.y), Vec3::new(1.6, h - 1.2, 1.6), yaw, [0.66, 0.66, 0.64], 0.8, 0.0, [0.0; 3], 0.0, TEX_CONCRETE, [1.0, 2.0], 0.7, 1100.0);
            }
        }
    }

    Dress { stats: b.v, blds }
}

fn dress_for(ap: &AirportDef) -> Arc<Dress> {
    let mut cur = DRESS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((icao, d)) = cur.as_ref() {
        if *icao == ap.icao {
            return d.clone();
        }
    }
    let d = Arc::new(match geo::load_geo(ap.icao) {
        Some(g) => build(ap, &g),
        None => Dress { stats: Vec::new(), blds: Vec::new() },
    });
    *cur = Some((ap.icao, d.clone()));
    d
}

pub fn push_building_dressing(batches: &mut SceneBatches, ap: &AirportDef, night: f32, cam: Vec3) {
    let d = dress_for(ap);
    let mut left = 22000i32;
    for s in &d.stats {
        if left <= 0 {
            break;
        }
        let dv = s.c - cam;
        if dv.length_squared() > s.r2 {
            continue;
        }
        let mut it = s.item;
        it.emissive_rgb_str[3] = s.e_day + s.e_night * night;
        batches.push(s.mesh, it, false);
        left -= 1;
    }
    // near-field mullions on curtain walls, and aviation obstruction lights
    let mut mull = 900i32;
    for bl in &d.blds {
        let dc = bl.c.distance(Vec2::new(cam.x, cam.z));
        if bl.kind == Kind::Office && dc < bl.radius + 230.0 {
            let n = bl.pts.len();
            let ccw = area(&bl.pts) > 0.0;
            for k in 0..n {
                let (p0, p1) = (bl.pts[k], bl.pts[(k + 1) % n]);
                let len = p0.distance(p1);
                if len < 5.0 || mull <= 0 {
                    continue;
                }
                let dd = (p1 - p0) / len;
                let out = if ccw { Vec2::new(dd.y, -dd.x) } else { Vec2::new(-dd.y, dd.x) };
                if (Vec2::new(cam.x, cam.z) - (p0 + p1) * 0.5).dot(out) < 0.0 {
                    continue;
                }
                let yaw = dd.x.atan2(-dd.y).to_degrees();
                let nm = (len / 3.0) as i32;
                for mi in 0..=nm {
                    let q = p0 + dd * (mi as f32 / nm.max(1) as f32 * len) + out * 0.42;
                    if Vec2::new(cam.x, cam.z).distance(q) > 230.0 {
                        continue;
                    }
                    mull -= 1;
                    batches.push(MeshKind::Box, inst(make_transform(Vec3::new(q.x, bl.base + bl.h * 0.5 + 0.1, q.y), yaw, 0.0, 0.0, Vec3::new(0.1, bl.h - 1.2, 0.12)), [0.62, 0.64, 0.67], 1.0, [0.0; 3], 0.0, 0.35, 0.7, 0.0, false), false);
                }
            }
        }
        if bl.h >= 18.0 && dc < 2800.0 {
            let top = Vec3::new(bl.c.x, bl.base + bl.h + 3.0, bl.c.y);
            let blink = if bl.h > 45.0 { 1.0 } else { 0.55 + 0.45 * ((cam.x * 0.0 + bl.seed as f32 * 0.7).sin()) };
            super::airlights::light(batches, top, [1.0, 0.05, 0.03], 5.0 * blink, 0.5, 2.2, 0.35);
        }
    }
}

#[cfg(test)]
mod tests {
    /// `cargo test --lib list_ksfo_hangars -- --ignored --nocapture` prints hangar footprints (centre, size, height): a
    /// helper for placing screenshot cameras.
    #[test]
    #[ignore]
    fn list_ksfo_hangars() {
        use crate::data::real::geo::*;
        let g = load_geo("KSFO").expect("geo");
        for p in g.polys.iter().filter(|p| p.kind == P_HANGAR) {
            let n = p.pts.len() as f32;
            let c = p.pts.iter().fold([0.0f32; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]);
            let r = p.pts.iter().map(|q| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt()).fold(0.0, f32::max);
            println!("hangar c=({:.0},{:.0}) r={:.0} h={:.1}", c[0], c[1], r, p.height);
        }
    }
}
