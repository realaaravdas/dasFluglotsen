//! Builds static GPU meshes from baked real-world airport data (terrain, pavements, buildings, roads, rail).

use crate::data::real::geo::*;
use crate::render::mesh::{InstanceRaw, Vertex};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

pub struct GeoBatch {
    pub verts: Vec<Vertex>,
    pub idx: Vec<u32>,
    pub mat: InstanceRaw,
    pub cast_shadow: bool,
}

pub struct GeoWorld {
    pub batches: Vec<GeoBatch>,
    pub landcover: Option<LandCover>,
    pub sea_y: f32,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Terrain height field relative to the airport datum (y = 0 at field elevation).
pub struct Terrain {
    dem: Option<Dem>,
    lc: Option<LandCover>,
    elev_m: f32,
}

impl Terrain {
    fn dem_h(&self, x: f32, z: f32) -> f32 {
        let Some(d) = &self.dem else { return self.elev_m };
        let n = d.size as f32;
        let fx = ((x + DEM_SIZE_M * 0.5) / DEM_SIZE_M * n - 0.5).clamp(0.0, n - 1.001);
        let fz = ((z + DEM_SIZE_M * 0.5) / DEM_SIZE_M * n - 0.5).clamp(0.0, n - 1.001);
        let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let s = d.size as usize;
        let g = |xx: usize, zz: usize| d.heights[zz * s + xx];
        g(x0, z0) * (1.0 - tx) * (1.0 - tz) + g(x0 + 1, z0) * tx * (1.0 - tz) + g(x0, z0 + 1) * (1.0 - tx) * tz + g(x0 + 1, z0 + 1) * tx * tz
    }

    pub fn lc_at(&self, x: f32, z: f32) -> Option<[u8; 4]> {
        let lc = self.lc.as_ref()?;
        let e = LC_HALF_EXTENT_M;
        if x.abs() >= e || z.abs() >= e {
            return None;
        }
        let s = lc.size as f32;
        let px = (((x + e) / (2.0 * e) * s) as usize).min(lc.size as usize - 1);
        let pz = (((z + e) / (2.0 * e) * s) as usize).min(lc.size as usize - 1);
        let o = (pz * lc.size as usize + px) * 4;
        Some([lc.rgba[o], lc.rgba[o + 1], lc.rgba[o + 2], lc.rgba[o + 3]])
    }

    pub fn sea_y(&self) -> f32 {
        -self.elev_m
    }

    pub fn is_water(&self, x: f32, z: f32) -> bool {
        match self.lc_at(x, z) {
            Some(c) => c[1] > 127,
            None => self.dem_h(x, z) <= 0.6,
        }
    }

    /// Ground height (metres, relative to the field datum).
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        if self.is_water(x, z) {
            return self.sea_y();
        }
        let r = (x * x + z * z).sqrt();
        let f = smoothstep(1700.0, 4300.0, r);
        let h = (self.dem_h(x, z) - self.elev_m) * f;
        h.max(self.sea_y() + 0.45)
    }
}

fn identity_mat(color: [f32; 3], rough: f32, metal: f32, pmode: f32, layer: u32, uv_scale: f32, blend: f32, emissive: ([f32; 3], f32)) -> InstanceRaw {
    InstanceRaw {
        model: Mat4::IDENTITY.to_cols_array_2d(),
        base_color_alpha: [color[0], color[1], color[2], 1.0],
        emissive_rgb_str: [emissive.0[0], emissive.0[1], emissive.0[2], emissive.1],
        material_params: [rough, metal, pmode, 0.0],
        tex_params: [layer as f32, uv_scale, uv_scale, blend],
    }
}

#[derive(Default)]
struct Acc {
    verts: Vec<Vertex>,
    idx: Vec<u32>,
}

impl Acc {
    fn tri(&mut self, a: Vertex, b: Vertex, c: Vertex, want: Vec3) {
        let (pa, pb, pc) = (Vec3::from(a.pos), Vec3::from(b.pos), Vec3::from(c.pos));
        let n = (pb - pa).cross(pc - pa);
        if n.length_squared() < 1e-12 {
            return;
        }
        let base = self.verts.len() as u32;
        if n.dot(want) >= 0.0 {
            self.verts.extend_from_slice(&[a, b, c]);
        } else {
            self.verts.extend_from_slice(&[a, c, b]);
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    fn quad(&mut self, p: [[f32; 3]; 4], uv: [[f32; 2]; 4], n: Vec3) {
        let v = |i: usize| Vertex { pos: p[i], normal: n.to_array(), uv: uv[i] };
        self.tri(v(0), v(1), v(2), n);
        self.tri(v(0), v(2), v(3), n);
    }
}

/// Polyline ribbon following the terrain. `y_off` lifted above ground; `flat` forces y = y_off.
fn ribbon(acc: &mut Acc, pts: &[[f32; 2]], width: f32, y_off: f32, flat: bool, ter: &Terrain, uv_len: f32, min_y: f32) {
    ribbon_ex(acc, pts, width, y_off, flat, ter, uv_len, min_y, None);
}

/// Height (m above ground) of a bridge deck at distance `d` along a way of length `total`:
/// plateau at `top`, easing to `h0`/`h1` at the ends over `ramp` metres.
fn deck_lift(d: f32, total: f32, top: f32, h0: f32, h1: f32) -> f32 {
    let ramp = (total * 0.5).min((top / 0.045).max(110.0)).max(1.0);
    let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * t * (t * (t * 6.0 - 15.0) + 10.0) };
    let a = h0 + (top - h0) * ease(d / ramp);
    let b = h1 + (top - h1) * ease((total - d) / ramp);
    a.min(b).max(h0.min(h1).min(top))
}

type Edges = Vec<([f32; 3], [f32; 3], f32)>; // left, right, ground y under the centreline

fn ribbon_ex(acc: &mut Acc, pts: &[[f32; 2]], width: f32, y_off: f32, flat: bool, ter: &Terrain, uv_len: f32, min_y: f32, lift: Option<(f32, f32, f32)>) -> Edges {
    if pts.len() < 2 {
        return Vec::new();
    }
    // subdivide long segments so the ribbon hugs terrain
    let mut p: Vec<[f32; 2]> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let n = if flat { 1 } else { ((len / 8.0).ceil() as usize).max(1) };
        for k in 0..n {
            let t = k as f32 / n as f32;
            p.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    p.push(*pts.last().unwrap());
    let mut cumd = vec![0.0f32; p.len()];
    for i in 1..p.len() {
        cumd[i] = cumd[i - 1] + ((p[i][0] - p[i - 1][0]).powi(2) + (p[i][1] - p[i - 1][1]).powi(2)).sqrt();
    }
    let total_len = *cumd.last().unwrap();
    let h = |x: f32, z: f32| if flat { y_off } else { ter.ground(x, z).max(min_y) + y_off };
    let mut left: Vec<[f32; 3]> = Vec::with_capacity(p.len());
    let mut right: Vec<[f32; 3]> = Vec::with_capacity(p.len());
    for i in 0..p.len() {
        let prev = if i > 0 { p[i - 1] } else { p[i] };
        let next = if i + 1 < p.len() { p[i + 1] } else { p[i] };
        let d1 = Vec3::new(p[i][0] - prev[0], 0.0, p[i][1] - prev[1]).normalize_or_zero();
        let d2 = Vec3::new(next[0] - p[i][0], 0.0, next[1] - p[i][1]).normalize_or_zero();
        let d = if d1 == Vec3::ZERO { d2 } else if d2 == Vec3::ZERO { d1 } else { (d1 + d2).normalize_or_zero() };
        let d = if d == Vec3::ZERO { d1 } else { d };
        let nrm = Vec3::new(-d.z, 0.0, d.x);
        // miter length, clamped
        let m = if d1 != Vec3::ZERO && d2 != Vec3::ZERO { (1.0 / d.dot(d1).max(0.55)).min(1.8) } else { 1.0 };
        let hw = width * 0.5 * m;
        let mut y = h(p[i][0], p[i][1]);
        if let Some((top, h0, h1)) = lift {
            y += deck_lift(cumd[i], total_len, top, h0, h1);
        }
        left.push([p[i][0] + nrm.x * hw, y, p[i][1] + nrm.z * hw]);
        right.push([p[i][0] - nrm.x * hw, y, p[i][1] - nrm.z * hw]);
    }
    let mut acc_len = 0.0f32;
    for i in 0..p.len() - 1 {
        let seg = ((p[i + 1][0] - p[i][0]).powi(2) + (p[i + 1][1] - p[i][1]).powi(2)).sqrt();
        let (u0, u1) = (acc_len / uv_len, (acc_len + seg) / uv_len);
        acc_len += seg;
        acc.quad([left[i], left[i + 1], right[i + 1], right[i]], [[0.0, u0], [0.0, u1], [1.0, u1], [1.0, u0]], Vec3::Y);
    }
    (0..p.len()).map(|i| (left[i], right[i], h(p[i][0], p[i][1]))).collect()
}

/// Round cap / junction disc so ribbons that meet or end on other ribbons have no gaps or spikes.
fn disc(acc: &mut Acc, c: [f32; 2], r: f32, y_off: f32, ter: &Terrain) {
    let n = 20;
    let y = ter.ground(c[0], c[1]) + y_off;
    let pt = |k: usize| {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let (x, z) = (c[0] + a.cos() * r, c[1] + a.sin() * r);
        Vertex { pos: [x, ter.ground(x, z) + y_off, z], normal: [0.0, 1.0, 0.0], uv: [0.5 + a.cos() * 0.5, 0.5 + a.sin() * 0.5] }
    };
    let ctr = Vertex { pos: [c[0], y, c[1]], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] };
    for k in 0..n {
        acc.tri(ctr, pt(k + 1), pt(k), Vec3::Y);
    }
}

fn road_end_heights(geo: &GeoData) -> Vec<(f32, f32)> {
        let ends: Vec<(usize, [f32; 2], u8)> = geo.lines.iter().enumerate()
            .filter(|(_, l)| matches!(l.kind, L_ROAD_MAJOR | L_ROAD_MINOR | L_SERVICE) && l.pts.len() >= 2)
            .flat_map(|(i, l)| [(i, l.pts[0], l.level), (i, *l.pts.last().unwrap(), l.level)]).collect();
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (k, e) in ends.iter().enumerate() {
            grid.entry(((e.1[0] / 6.0).floor() as i32, (e.1[1] / 6.0).floor() as i32)).or_default().push(k);
        }
        let near = |i: usize, q: [f32; 2], own: u8| -> f32 {
            let (cx, cz) = ((q[0] / 6.0).floor() as i32, (q[1] / 6.0).floor() as i32);
            let mut best = 0u8;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for &k in grid.get(&(cx + dx, cz + dz)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let e = &ends[k];
                        if e.0 != i && (e.1[0] - q[0]).hypot(e.1[1] - q[1]) < 5.0 && e.2 <= own {
                            best = best.max(e.2);
                        }
                    }
                }
            }
            best as f32 * 6.5
        };
        geo.lines.iter().enumerate().map(|(i, l)| {
            if l.level == 0 || l.pts.len() < 2 { (0.0, 0.0) } else { (near(i, l.pts[0], l.level), near(i, *l.pts.last().unwrap(), l.level)) }
        }).collect()
    
}

/// Chaikin corner-cutting (endpoints preserved) so baked, simplified road polylines become smooth carriageway curves.
fn smooth_path(pts: &[[f32; 2]], iters: usize) -> Vec<[f32; 2]> {
    let mut p = pts.to_vec();
    for _ in 0..iters {
        if p.len() < 3 {
            break;
        }
        let mut q = Vec::with_capacity(p.len() * 2);
        q.push(p[0]);
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            // very short segments are left alone
            if len < 2.0 {
                q.push(b);
                continue;
            }
            q.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
            q.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
        }
        q.push(*p.last().unwrap());
        p = q;
    }
    p
}

fn poly_area(p: &[[f32; 2]]) -> f32 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (x1, z1) = (p[i][0], p[i][1]);
        let (x2, z2) = (p[(i + 1) % p.len()][0], p[(i + 1) % p.len()][1]);
        a += x1 * z2 - x2 * z1;
    }
    a * 0.5
}

fn fan_flat(acc: &mut Acc, pts: &[[f32; 2]], y: f32, uv_scale: f32) {
    let flat: Vec<f64> = pts.iter().flat_map(|p| [p[0] as f64, p[1] as f64]).collect();
    let Ok(tris) = earcutr::earcut(&flat, &[], 2) else { return };
    for t in tris.chunks_exact(3) {
        let v = |i: usize| Vertex { pos: [pts[i][0], y, pts[i][1]], normal: [0.0, 1.0, 0.0], uv: [pts[i][0] * uv_scale, pts[i][1] * uv_scale] };
        acc.tri(v(t[0]), v(t[1]), v(t[2]), Vec3::Y);
    }
}

/// Extrude a footprint between y0 and y1. Returns (walls, roof) accumulations are separate.
fn extrude(walls: &mut Acc, roof: &mut Acc, pts: &[[f32; 2]], y0: f32, y1: f32, wall_tile: f32) {
    let ccw = poly_area(pts) > 0.0;
    let n = pts.len();
    let mut u = 0.0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 0.05 {
            continue;
        }
        // outward normal: for area>0 (x east, z south) interior is on the right of travel
        let nrm = if ccw { Vec3::new(dz, 0.0, -dx) } else { Vec3::new(-dz, 0.0, dx) }.normalize_or_zero();
        let (u0, u1) = (u / wall_tile, (u + len) / wall_tile);
        u += len;
        let v1 = (y1 - y0) / wall_tile;
        walls.quad(
            [[a[0], y0, a[1]], [b[0], y0, b[1]], [b[0], y1, b[1]], [a[0], y1, a[1]]],
            [[u0, v1], [u1, v1], [u1, 0.0], [u0, 0.0]],
            nrm,
        );
    }
    fan_flat(roof, pts, y1, 0.08);
}

fn hash2(x: f32, z: f32) -> f32 {
    ((x * 12.9898 + z * 78.233).sin() * 43758.5453).fract().abs()
}

fn add_box(acc: &mut Acc, c: [f32; 3], sx: f32, sy: f32, sz: f32, yaw_deg: f32) {
    let (s, co) = yaw_deg.to_radians().sin_cos();
    let rot = |x: f32, z: f32| [c[0] + x * co - z * s, c[2] + x * s + z * co];
    let (hx, hz) = (sx * 0.5, sz * 0.5);
    let (y0, y1) = (c[1], c[1] + sy);
    let corners = [rot(-hx, -hz), rot(hx, -hz), rot(hx, hz), rot(-hx, hz)];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let n = Vec3::new(b[1] - a[1], 0.0, -(b[0] - a[0])).normalize_or_zero();
        acc.quad([[a[0], y0, a[1]], [b[0], y0, b[1]], [b[0], y1, b[1]], [a[0], y1, a[1]]], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], n);
    }
    acc.quad([[corners[0][0], y1, corners[0][1]], [corners[1][0], y1, corners[1][1]], [corners[2][0], y1, corners[2][1]], [corners[3][0], y1, corners[3][1]]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Vec3::Y);
}

/// Low-poly canopy: apex, two rings, bottom apex with smooth radial normals.
fn add_blob(acc: &mut Acc, c: [f32; 3], rx: f32, ry: f32, seed: f32) {
    const SEG: usize = 7;
    let rot = seed * std::f32::consts::TAU;
    let ring = |y: f32, r: f32, k: usize| -> [f32; 3] {
        let a = rot + k as f32 / SEG as f32 * std::f32::consts::TAU;
        [c[0] + a.cos() * r, y, c[2] + a.sin() * r]
    };
    let top = [c[0], c[1] + ry, c[2]];
    let bot = [c[0], c[1] - ry * 0.55, c[2]];
    let vtx = |p: [f32; 3]| {
        let n = Vec3::new(p[0] - c[0], (p[1] - c[1]) * 0.8, p[2] - c[2]).normalize_or_zero();
        Vertex { pos: p, normal: n.to_array(), uv: [p[0] * 0.3, p[2] * 0.3] }
    };
    for k in 0..SEG {
        let k2 = (k + 1) % SEG;
        let (a1, b1) = (ring(c[1] + ry * 0.35, rx * 0.85, k), ring(c[1] + ry * 0.35, rx * 0.85, k2));
        let (a2, b2) = (ring(c[1] - ry * 0.15, rx, k), ring(c[1] - ry * 0.15, rx, k2));
        acc.tri(vtx(top), vtx(a1), vtx(b1), Vec3::new(a1[0] - c[0], 1.0, a1[2] - c[2]));
        acc.tri(vtx(a1), vtx(a2), vtx(b2), Vec3::new(a1[0] - c[0], 0.2, a1[2] - c[2]));
        acc.tri(vtx(a1), vtx(b2), vtx(b1), Vec3::new(a1[0] - c[0], 0.2, a1[2] - c[2]));
        acc.tri(vtx(bot), vtx(b2), vtx(a2), Vec3::new(a2[0] - c[0], -1.0, a2[2] - c[2]));
    }
}

fn add_cone(acc: &mut Acc, c: [f32; 3], r: f32, h: f32, yaw_deg: f32) {
    const SEG: usize = 8;
    let apex = [c[0], c[1] + h, c[2]];
    for k in 0..SEG {
        let a0 = yaw_deg.to_radians() + k as f32 / SEG as f32 * std::f32::consts::TAU;
        let a1 = yaw_deg.to_radians() + (k + 1) as f32 / SEG as f32 * std::f32::consts::TAU;
        let p0 = [c[0] + a0.cos() * r, c[1], c[2] + a0.sin() * r];
        let p1 = [c[0] + a1.cos() * r, c[1], c[2] + a1.sin() * r];
        let n = Vec3::new((a0.cos() + a1.cos()) * 0.5, 0.45, (a0.sin() + a1.sin()) * 0.5).normalize();
        let v = |p: [f32; 3]| Vertex { pos: p, normal: n.to_array(), uv: [0.0, 0.0] };
        acc.tri(v(p0), v(p1), v(apex), n);
    }
}

fn dist_to_seg(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> (f32, [f32; 2]) {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dz * dz).max(1e-6);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
    let q = [a[0] + dx * t, a[1] + dz * t];
    (((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt(), [dx / l2.sqrt(), dz / l2.sqrt()])
}

/// Walk a polyline emitting a point every `step` metres (with the local unit direction).
fn walk(pts: &[[f32; 2]], step: f32, mut f: impl FnMut([f32; 2], [f32; 2])) {
    let mut carry = step * 0.5;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-4 {
            continue;
        }
        let d = [dx / len, dz / len];
        let mut t = carry;
        while t < len {
            f([a[0] + d[0] * t, a[1] + d[1] * t], d);
            t += step;
        }
        carry = t - len;
    }
}

/// Point-in-polygon (even-odd).
fn pip(pts: &[[f32; 2]], x: f32, z: f32) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (pi, pj) = (pts[i], pts[j]);
        if (pi[1] > z) != (pj[1] > z) && x < (pj[0] - pi[0]) * (z - pi[1]) / (pj[1] - pi[1]) + pi[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Curtain-wall facade: one textured quad per storey per wall (texture carries mullions, glass, spandrels),
/// a parapet with coping, and rooftop plant for large roofs.
fn extrude_banded(solid: &mut Acc, shop: &mut Acc, roof: &mut Acc, pts: &[[f32; 2]], y0: f32, y1: f32, floor_h: f32, aprons: &[&[[f32; 2]]], terminal: bool) {
    let ccw = poly_area(pts) > 0.0;
    let n = pts.len();
    let floors = (((y1 - y0) / floor_h).floor() as i32).max(1);
    let fh = (y1 - y0) / floors as f32;
    let bay = 6.0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 0.05 {
            continue;
        }
        let nrm = if ccw { Vec3::new(dz, 0.0, -dx) } else { Vec3::new(-dz, 0.0, dx) }.normalize_or_zero();
        // whole number of bays per wall so mullions meet at the corners
        let bays = (len / bay).round().max(1.0);
        let (u0, u1) = (0.0, bays / 2.0);
        // landside walls (no apron within 22 m in front) get a shopfront ground floor, canopy and columns;
        // airside walls keep the plain curtain wall (boarding bridges dock there).
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let probe = [mid[0] + nrm.x * 22.0, mid[1] + nrm.z * 22.0];
        let landside = len > 9.0 && !aprons.iter().any(|ap| ap.len() > 2 && pip(ap, probe[0], probe[1]));
        for f in 0..floors {
            let ya = y0 + f as f32 * fh;
            let yb = ya + fh;
            let acc: &mut Acc = if f == 0 && landside { &mut *shop } else { &mut *solid };
            acc.quad(
                [[a[0], ya, a[1]], [b[0], ya, b[1]], [b[0], yb, b[1]], [a[0], yb, a[1]]],
                [[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]],
                nrm,
            );
        }
        let dirv = Vec3::new(dx, 0.0, dz) / len;
        if landside {
            // canopy slab over the entrance zone
            let depth = if terminal { 3.6 } else { 2.4 };
            let yc = y0 + fh - 0.45;
            let (ox, oz) = (nrm.x * depth, nrm.z * depth);
            let t = 0.32;
            let pa = [a[0] + ox, a[1] + oz];
            let pb = [b[0] + ox, b[1] + oz];
            roof.quad([[a[0], yc + t, a[1]], [b[0], yc + t, b[1]], [pb[0], yc + t, pb[1]], [pa[0], yc + t, pa[1]]], [[0.0, 0.0], [len / 12.0, 0.0], [len / 12.0, 0.3], [0.0, 0.3]], Vec3::Y);
            roof.quad([[a[0], yc, a[1]], [b[0], yc, b[1]], [pb[0], yc, pb[1]], [pa[0], yc, pa[1]]], [[0.0, 0.0], [len / 12.0, 0.0], [len / 12.0, 0.3], [0.0, 0.3]], -Vec3::Y);
            roof.quad([[pa[0], yc, pa[1]], [pb[0], yc, pb[1]], [pb[0], yc + t, pb[1]], [pa[0], yc + t, pa[1]]], [[0.0, 0.0], [len / 12.0, 0.0], [len / 12.0, 0.05], [0.0, 0.05]], nrm);
            // slim columns along the canopy edge
            let ncol = ((len / 7.0).floor() as i32).max(1);
            for k in 0..ncol {
                let s_ = (k as f32 + 0.5) * len / ncol as f32;
                let cxz = [a[0] + dirv.x * s_ + ox * 0.93, a[1] + dirv.z * s_ + oz * 0.93];
                add_box(roof, [cxz[0], y0, cxz[1]], 0.34, yc - y0, 0.34, 0.0);
            }
        }
        if terminal && len > 12.0 {
            // vertical pilaster fins on the bay lines give the facade depth and long shadows
            let yaw = dz.atan2(dx).to_degrees();
            for k in 1..(bays as i32) {
                let s_ = k as f32 * len / bays;
                let c = [a[0] + dirv.x * s_ + nrm.x * 0.22, a[1] + dirv.z * s_ + nrm.z * 0.22];
                add_box(roof, [c[0], y0 + if landside { fh } else { 0.0 }, c[1]], 0.30, (y1 - y0) - if landside { fh } else { 0.0 }, 0.5, yaw);
            }
        }
        // parapet: coping wall standing on the roof edge, slightly inset
        let ph = 1.1;
        let o = nrm * -0.25;
        solid.quad(
            [[a[0] + o.x, y1, a[1] + o.z], [b[0] + o.x, y1, b[1] + o.z], [b[0] + o.x, y1 + ph, b[1] + o.z], [a[0] + o.x, y1 + ph, a[1] + o.z]],
            [[0.0, 0.0], [len / 6.0, 0.0], [len / 6.0, 0.1], [0.0, 0.1]],
            nrm,
        );
        // coping cap
        let o2 = nrm * 0.12;
        roof.quad(
            [[a[0] + o2.x, y1 + ph + 0.02, a[1] + o2.z], [b[0] + o2.x, y1 + ph + 0.02, b[1] + o2.z], [b[0] - o.x, y1 + ph + 0.02, b[1] - o.z], [a[0] - o.x, y1 + ph + 0.02, a[1] - o.z]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            Vec3::Y,
        );
    }
    fan_flat(roof, pts, y1 + 0.02, 0.08);
    // rooftop plant: HVAC boxes, a few vents, deterministic per footprint
    let (mut minx, mut maxx, mut minz, mut maxz) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for q in pts {
        minx = minx.min(q[0]);
        maxx = maxx.max(q[0]);
        minz = minz.min(q[1]);
        maxz = maxz.max(q[1]);
    }
    let area = poly_area(pts).abs();
    let count = ((area / 900.0) as usize).clamp(0, 40);
    let seed0 = hash2(minx, minz);
    for k in 0..count * 3 {
        if k / 3 >= count {
            break;
        }
        let h1 = hash2(seed0 * 91.0 + k as f32, 1.7);
        let h2 = hash2(seed0 * 53.0 + k as f32 * 3.1, 9.3);
        let x = minx + (maxx - minx) * h1;
        let z = minz + (maxz - minz) * h2;
        let (sx, sz) = (2.0 + h1 * 4.0, 1.6 + h2 * 3.5);
        // all four corners inside, and clear of the parapet
        let ok = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().all(|(cx, cz)| pip(pts, x + cx * (sx * 0.5 + 1.6), z + cz * (sz * 0.5 + 1.6)));
        if !ok {
            continue;
        }
        add_box(roof, [x, y1 + 0.02, z], sx, 1.2 + h1 * 1.6, sz, h2 * 20.0);
    }
}

pub fn build_world(icao: &str, elev_ft: i32) -> Option<GeoWorld> {
    let geo = load_geo(icao)?;
    let elev_m = elev_ft as f32 * 0.3048;
    let ter = Terrain { dem: load_dem(icao), lc: load_landcover(icao), elev_m };
    let mut batches: Vec<GeoBatch> = Vec::new();

    // ---------------- Terrain: warped grid, dense at the airport, coarse to the horizon ----------------
    {
        const N: usize = 961;
        let half = DEM_SIZE_M * 0.5;
        let a = 0.32f32;
        let warp = |s: f32| half * (a * s + (1.0 - a) * s * s * s);
        let mut acc = Acc::default();
        acc.verts.reserve(N * N);
        let mut hmap = vec![0.0f32; N * N];
        let coords: Vec<f32> = (0..N).map(|i| warp(i as f32 / (N - 1) as f32 * 2.0 - 1.0)).collect();
        for j in 0..N {
            for i in 0..N {
                hmap[j * N + i] = ter.ground(coords[i], coords[j]);
            }
        }
        for j in 0..N {
            for i in 0..N {
                let (x, z) = (coords[i], coords[j]);
                let h = hmap[j * N + i];
                let hl = hmap[j * N + i.saturating_sub(1)];
                let hr = hmap[j * N + (i + 1).min(N - 1)];
                let hu = hmap[j.saturating_sub(1) * N + i];
                let hd = hmap[(j + 1).min(N - 1) * N + i];
                let dx = coords[(i + 1).min(N - 1)] - coords[i.saturating_sub(1)];
                let dz = coords[(j + 1).min(N - 1)] - coords[j.saturating_sub(1)];
                let n = Vec3::new(-(hr - hl) / dx.max(1.0), 1.0, -(hd - hu) / dz.max(1.0)).normalize();
                // sink the terrain a little so pavements and roads never z-fight with it
                acc.verts.push(Vertex { pos: [x, h - 0.14, z], normal: n.to_array(), uv: [x * 0.01, z * 0.01] });
            }
        }
        acc.idx.reserve((N - 1) * (N - 1) * 6);
        for j in 0..N - 1 {
            for i in 0..N - 1 {
                let a0 = (j * N + i) as u32;
                let (b0, c0, d0) = (a0 + 1, a0 + N as u32, a0 + N as u32 + 1);
                acc.idx.extend_from_slice(&[a0, c0, b0, b0, c0, d0]);
            }
        }
        batches.push(GeoBatch {
            verts: acc.verts,
            idx: acc.idx,
            mat: identity_mat([0.24, 0.34, 0.21], 0.92, 0.0, 2.0, 1, 85.0 * 0.01 * 0.0 + 1.0, 0.6, ([0.0; 3], 0.0)),
            cast_shadow: false,
        });
    }

    // ---------------- Pavements ----------------
    // bridge deck heights: each end meets a neighbouring way's level (0 = ground) so ramps blend in
    const LEVEL_H: f32 = 6.5;
    let end_h = road_end_heights(&geo);
    let mut bridge_conc = Acc::default();
    let mut bridge_rail = Acc::default();
    let mut apron = Acc::default();
    for p in geo.polys.iter().filter(|p| p.kind == P_APRON) {
        fan_flat(&mut apron, &p.pts, 0.02, 1.0 / 5.0);
    }
    let mut taxi = Acc::default();
    let mut center = Acc::default();
    let mut road_major = Acc::default();
    let mut road_minor = Acc::default();
    let mut service = Acc::default();
    let mut rail = Acc::default();
    let mut jetb = Acc::default();
    let mut jetb_roof = Acc::default();
    for (li, l) in geo.lines.iter().enumerate() {
        match l.kind {
            L_TAXIWAY | L_TAXILANE => {
                ribbon(&mut taxi, &l.pts, l.width, 0.035, true, &ter, 16.0, 0.0);
                if l.kind == L_TAXIWAY {
                    ribbon(&mut center, &l.pts, 0.30, 0.050, true, &ter, 16.0, 0.0);
                }
            }
            L_ROAD_MAJOR | L_ROAD_MINOR | L_SERVICE => {
                // distinct heights per class so crossings never z-fight; discs close junction gaps
                let (acc, y) = match l.kind {
                    L_ROAD_MAJOR => (&mut road_major, 0.16),
                    L_ROAD_MINOR => (&mut road_minor, 0.12),
                    _ => (&mut service, 0.08),
                };
                let sm = smooth_path(&l.pts, 3);
                if l.level > 0 {
                    let top = l.level as f32 * LEVEL_H;
                    let (h0, h1) = end_h[li];
                    let edges = ribbon_ex(acc, &sm, l.width, y, false, &ter, 16.0, 0.0, Some((top, h0, h1)));
                    for (i, w) in edges.windows(2).enumerate() {
                        for side in 0..2 {
                            let (a, b) = if side == 0 { (w[0].0, w[1].0) } else { (w[0].1, w[1].1) };
                            let d = Vec3::new(b[0] - a[0], 0.0, b[2] - a[2]).normalize_or_zero();
                            let nrm = Vec3::new(-d.z, 0.0, d.x);
                            let mid = Vec3::new(w[0].0[0] + w[0].1[0], 0.0, w[0].0[2] + w[0].1[2]) * 0.5;
                            let outv = Vec3::new(a[0] - mid.x, 0.0, a[2] - mid.z);
                            let n = if nrm.dot(outv) >= 0.0 { nrm } else { -nrm };
                            let dy = 1.3;
                            // fascia (deck depth) and jersey barrier on top
                            bridge_conc.quad([[a[0], a[1] - dy, a[2]], [b[0], b[1] - dy, b[2]], [b[0], b[1], b[2]], [a[0], a[1], a[2]]], [[0.0, 0.0], [1.0, 0.0], [1.0, 0.3], [0.0, 0.3]], n);
                            bridge_rail.quad([[a[0], a[1], a[2]], [b[0], b[1], b[2]], [b[0], b[1] + 0.95, b[2]], [a[0], a[1] + 0.95, a[2]]], [[0.0, 0.0], [1.0, 0.0], [1.0, 0.25], [0.0, 0.25]], n);
                            bridge_rail.quad([[a[0], a[1] + 0.95, a[2]], [b[0], b[1] + 0.95, b[2]], [b[0] - n.x * 0.35, b[1] + 0.95, b[2] - n.z * 0.35], [a[0] - n.x * 0.35, a[1] + 0.95, a[2] - n.z * 0.35]], [[0.0, 0.0], [1.0, 0.0], [1.0, 0.1], [0.0, 0.1]], Vec3::Y);
                            let _ = i;
                        }
                        // underside
                        bridge_conc.quad([[w[0].0[0], w[0].0[1] - 1.3, w[0].0[2]], [w[1].0[0], w[1].0[1] - 1.3, w[1].0[2]], [w[1].1[0], w[1].1[1] - 1.3, w[1].1[2]], [w[0].1[0], w[0].1[1] - 1.3, w[0].1[2]]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], -Vec3::Y);
                    }
                    // piers: a column with a cap beam every ~24 m where the deck is well above ground
                    let mut next = 12.0f32;
                    let mut acc_d = 0.0f32;
                    for (i, w) in edges.windows(2).enumerate() {
                        let step = ((w[1].0[0] - w[0].0[0]).powi(2) + (w[1].0[2] - w[0].0[2]).powi(2)).sqrt();
                        acc_d += step;
                        if acc_d < next {
                            continue;
                        }
                        next += 24.0;
                        let (a, b) = (edges[i].0, edges[i].1);
                        let c = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5];
                        let g = edges[i].2;
                        let hgt = c[1] - 1.3 - g;
                        if hgt < 2.0 {
                            continue;
                        }
                        let yaw = (b[2] - a[2]).atan2(b[0] - a[0]).to_degrees();
                        add_box(&mut bridge_conc, [c[0], g - 0.5, c[2]], 1.9, hgt - 0.6 + 0.5, 1.9, yaw + 90.0);
                        add_box(&mut bridge_conc, [c[0], c[1] - 1.3 - 0.9, c[2]], 1.4, 0.9, l.width * 0.85, yaw + 90.0);
                    }
                    continue;
                }
                ribbon(acc, &sm, l.width, y, false, &ter, 16.0, 0.0);
                let r = l.width * 0.5;
                if let (Some(a), Some(b)) = (sm.first(), sm.last()) {
                    disc(acc, *a, r, y, &ter);
                    disc(acc, *b, r, y, &ter);
                }
                // round the joins where the polyline bends noticeably
                for w in sm.windows(3) {
                    let d1 = Vec3::new(w[1][0] - w[0][0], 0.0, w[1][1] - w[0][1]).normalize_or_zero();
                    let d2 = Vec3::new(w[2][0] - w[1][0], 0.0, w[2][1] - w[1][1]).normalize_or_zero();
                    if d1.dot(d2) < 0.97 {
                        disc(acc, w[1], r, y, &ter);
                    }
                }
            }
            L_RAIL => ribbon(&mut rail, &l.pts, l.width, 0.06, false, &ter, 8.0, 0.0),
            L_JETBRIDGE if false => {
                // boxy elevated corridor
                let mut a = Acc::default();
                let mut b = Acc::default();
                let ring: Vec<[f32; 2]> = {
                    if l.pts.len() < 2 {
                        continue;
                    }
                    let (p0, p1) = (l.pts[0], *l.pts.last().unwrap());
                    let d = Vec3::new(p1[0] - p0[0], 0.0, p1[1] - p0[1]).normalize_or_zero();
                    let n = Vec3::new(-d.z, 0.0, d.x) * (l.width * 0.5);
                    vec![[p0[0] + n.x, p0[1] + n.z], [p1[0] + n.x, p1[1] + n.z], [p1[0] - n.x, p1[1] - n.z], [p0[0] - n.x, p0[1] - n.z]]
                };
                extrude(&mut a, &mut b, &ring, 3.6, 6.2, 6.0);
                jetb.verts.extend(a.verts.iter().cloned());
                let off = jetb.idx.len() as u32;
                let _ = off;
                // re-base indices
                let base = (jetb.verts.len() - a.verts.len()) as u32;
                jetb.idx.extend(a.idx.iter().map(|i| i + base));
                let base2 = jetb_roof.verts.len() as u32;
                jetb_roof.verts.extend(b.verts.iter().cloned());
                jetb_roof.idx.extend(b.idx.iter().map(|i| i + base2));
            }
            _ => {}
        }
    }
    let mut push = |acc: Acc, mat: InstanceRaw, shadow: bool| {
        if !acc.idx.is_empty() {
            batches.push(GeoBatch { verts: acc.verts, idx: acc.idx, mat, cast_shadow: shadow });
        }
    };
    push(apron, identity_mat([0.47, 0.48, 0.50], 0.86, 0.0, 1.0, 2, 1.0, 0.9, ([0.0; 3], 0.0)), false);
    push(taxi, identity_mat([0.21, 0.22, 0.24], 0.84, 0.0, 1.0, 0, 1.0, 0.9, ([0.0; 3], 0.0)), false);
    push(center, identity_mat([0.95, 0.76, 0.12], 0.55, 0.0, 0.0, 0, 1.0, 0.0, ([0.0; 3], 0.0)), false);
    push(road_major, identity_mat([0.16, 0.16, 0.17], 0.88, 0.0, 1.0, 0, 1.0, 0.9, ([0.0; 3], 0.0)), false);
    push(road_minor, identity_mat([0.19, 0.19, 0.20], 0.90, 0.0, 1.0, 0, 1.0, 0.9, ([0.0; 3], 0.0)), false);
    push(service, identity_mat([0.26, 0.26, 0.27], 0.90, 0.0, 1.0, 0, 1.0, 0.9, ([0.0; 3], 0.0)), false);
    push(bridge_conc, identity_mat([0.58, 0.57, 0.54], 0.9, 0.0, 1.0, 2, 0.25, 0.8, ([0.0; 3], 0.0)), true);
    push(bridge_rail, identity_mat([0.66, 0.65, 0.62], 0.85, 0.0, 1.0, 2, 0.3, 0.8, ([0.0; 3], 0.0)), true);
    push(rail, identity_mat([0.34, 0.33, 0.31], 0.95, 0.0, 0.0, 2, 1.0, 0.8, ([0.0; 3], 0.0)), false);
    push(jetb, identity_mat([0.78, 0.80, 0.84], 0.45, 0.2, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)), true);
    push(jetb_roof, identity_mat([0.62, 0.64, 0.68], 0.6, 0.2, 0.0, 7, 1.0, 0.4, ([0.0; 3], 0.0)), true);

    // ---------------- Buildings ----------------
    const WALL_PALETTE: [[f32; 3]; 8] = [
        [0.86, 0.84, 0.78], [0.78, 0.72, 0.62], [0.88, 0.88, 0.86], [0.66, 0.46, 0.38],
        [0.74, 0.76, 0.78], [0.82, 0.70, 0.55], [0.58, 0.60, 0.64], [0.90, 0.86, 0.72],
    ];
    const ROOF_PALETTE: [[f32; 3]; 4] = [[0.30, 0.18, 0.15], [0.26, 0.27, 0.29], [0.42, 0.40, 0.38], [0.20, 0.22, 0.26]];
    let apron_polys: Vec<&[[f32; 2]]> = geo.polys.iter().filter(|p| p.kind == P_APRON).map(|p| &p.pts[..]).collect();
    let mut walls: HashMap<usize, Acc> = HashMap::new();
    let mut roofs: HashMap<usize, Acc> = HashMap::new();
    for p in geo.polys.iter().filter(|p| p.kind != P_APRON) {
        let n = p.pts.len();
        if n < 3 {
            continue;
        }
        let (cx, cz) = (p.pts.iter().map(|q| q[0]).sum::<f32>() / n as f32, p.pts.iter().map(|q| q[1]).sum::<f32>() / n as f32);
        // lowest ground under the footprint so slopes don't float the building
        let mut gmin = f32::MAX;
        for q in p.pts.iter().chain(std::iter::once(&[cx, cz])) {
            gmin = gmin.min(ter.ground(q[0], q[1]));
        }
        let (kind_key, area) = (p.kind as usize, poly_area(&p.pts).abs());
        // deterministic hash for palette selection
        let hsh = ((cx * 12.9898 + cz * 78.233).sin() * 43758.5453).fract().abs();
        let (wall_slot, roof_slot) = match p.kind {
            P_TERMINAL => (100, 200),
            P_HANGAR => (101, 201),
            P_PARKING => (102, 202),
            _ => {
                let tall = p.height > 14.0;
                if tall {
                    (103 + (hsh * 3.0) as usize, 203)
                } else {
                    ((hsh * 8.0) as usize % 8, 204 + (hsh * 4.0) as usize % 4)
                }
            }
        };
        let _ = (kind_key, area);
        let top = gmin + p.height.max(2.5);
        let banded = matches!(p.kind, P_TERMINAL) || (p.kind == P_BUILDING && p.height > 14.0);
        if banded {
            let floor_h = if p.kind == P_TERMINAL { 5.0 } else { 3.8 };
            let mut solid = walls.remove(&wall_slot).unwrap_or_default();
            let mut glass = walls.remove(&(wall_slot + 20)).unwrap_or_default();
            let racc = roofs.entry(roof_slot).or_default();
            extrude_banded(&mut solid, &mut glass, racc, &p.pts, gmin - 0.4, top, floor_h, &apron_polys, p.kind == P_TERMINAL);
            walls.insert(wall_slot, solid);
            walls.insert(wall_slot + 20, glass);
        } else {
            let wacc = walls.entry(wall_slot).or_default();
            let racc = roofs.entry(roof_slot).or_default();
            extrude(wacc, racc, &p.pts, gmin - 0.4, top, if p.height > 14.0 { 14.0 } else { 6.0 });
        }
    }
    for (slot, acc) in walls {
        let mat = match slot {
            100 => identity_mat([0.92, 0.95, 1.0], 0.5, 0.45, 0.0, 10, 1.0, 1.0, ([0.0; 3], 0.0)),
            120..=125 => identity_mat([1.0, 1.0, 1.0], 0.5, 0.35, 0.0, 16, 1.0, 1.0, ([0.0; 3], 0.0)),
            101 => identity_mat([0.70, 0.72, 0.75], 0.55, 0.45, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)),
            102 => identity_mat([0.58, 0.58, 0.58], 0.9, 0.0, 0.0, 2, 1.0, 0.9, ([0.0; 3], 0.0)),
            103..=105 => {
                let tints = [[0.95, 0.97, 1.0], [1.0, 0.98, 0.92], [0.88, 0.93, 1.0]];
                identity_mat(tints[slot - 103], 0.5, 0.4, 0.0, 10, 1.0, 1.0, ([0.0; 3], 0.0))
            }
            s => identity_mat(WALL_PALETTE[s % 8], 0.9, 0.0, 0.0, 2, 0.5, 0.45, ([0.0; 3], 0.0)),
        };
        push(acc, mat, true);
    }
    for (slot, acc) in roofs {
        let mat = match slot {
            200 | 203 => identity_mat([1.0, 1.0, 1.0], 0.7, 0.1, 0.0, 17, 1.0, 1.0, ([0.0; 3], 0.0)),
            201 => identity_mat([0.58, 0.60, 0.63], 0.5, 0.5, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)),
            202 => identity_mat([0.38, 0.38, 0.40], 0.9, 0.0, 0.0, 2, 1.0, 0.8, ([0.0; 3], 0.0)),
            s => identity_mat(ROOF_PALETTE[(s - 204) % 4], 0.85, 0.0, 0.0, 9, 1.0, 0.7, ([0.0; 3], 0.0)),
        };
        push(acc, mat, true);
    }

    // ---------------- Airfield detail: lights, markings, windsocks, lamps, trees ----------------
    {
        let lit_blue = ([0.18, 0.34, 1.0], 6.0);
        let lit_white = ([1.0, 0.96, 0.85], 7.0);
        let lit_warm = ([1.0, 0.78, 0.45], 5.0);
        let mut edge = Acc::default();
        let mut rw_lights = Acc::default();
        let mut holds = Acc::default();
        let mut cl_green = Acc::default();
        let mut rw_center = Acc::default();
        let mut sign_face = Acc::default();
        let mut sign_body = Acc::default();
        let mut stand_paint = Acc::default();
        let mut taxi_segs: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
        let mut edge_count = 0usize;
        for l in &geo.lines {
            match l.kind {
                L_TAXIWAY | L_TAXILANE => {
                    for w in l.pts.windows(2) {
                        taxi_segs.push((w[0], w[1], l.width));
                    }
                    if l.kind == L_TAXIWAY && edge_count < 9000 {
                        let hw = l.width * 0.5 + 0.7;
                        walk(&l.pts, 14.0, |p, _d| {
                            add_box(&mut cl_green, [p[0], 0.02, p[1]], 0.26, 0.05, 0.26, 0.0);
                        });
                        walk(&l.pts, 22.0, |p, d| {
                            for sg in [-1.0f32, 1.0] {
                                edge_count += 1;
                                add_box(&mut edge, [p[0] - d[1] * hw * sg, 0.03, p[1] + d[0] * hw * sg], 0.22, 0.26, 0.22, 0.0);
                            }
                        });
                    }
                }
                L_RUNWAY => {
                    let hw = l.width * 0.5 + 1.6;
                    walk(&l.pts, 30.0, |p, _d| {
                        add_box(&mut rw_center, [p[0], 0.02, p[1]], 0.3, 0.05, 0.3, 0.0);
                    });
                    walk(&l.pts, 45.0, |p, d| {
                        for sg in [-1.0f32, 1.0] {
                            add_box(&mut rw_lights, [p[0] - d[1] * hw * sg, 0.03, p[1] + d[0] * hw * sg], 0.26, 0.3, 0.26, 0.0);
                        }
                    });
                }
                _ => {}
            }
        }
        // hold-short markings: two solid + two dashed yellow bars across the taxiway at every mapped hold position
        for pt in geo.points.iter().filter(|p| p.kind == PT_HOLD) {
            let mut best: Option<(f32, [f32; 2], f32)> = None;
            for (a, b, w) in &taxi_segs {
                let (d, dir) = dist_to_seg([pt.x, pt.z], *a, *b);
                if best.map(|b| d < b.0).unwrap_or(true) {
                    best = Some((d, dir, *w));
                }
            }
            if let Some((d, dir, w)) = best {
                if d > 25.0 {
                    continue;
                }
                let yaw = dir[1].atan2(dir[0]).to_degrees();
                let wide = w.clamp(14.0, 40.0);
                for (off, thick) in [(-0.45f32, 0.16f32), (0.45, 0.16), (1.1, 0.16), (1.75, 0.16)] {
                    add_box(&mut holds, [pt.x + dir[0] * off, 0.06, pt.z + dir[1] * off], thick, 0.008, wide, yaw);
                }
                // mandatory-instruction sign (red face is approximated as a lit black-on-yellow location sign) on both sides
                for sg in [-1.0f32, 1.0] {
                    let lat = (w * 0.5 + 4.0) * sg;
                    let (sx, sz) = (pt.x - dir[1] * lat, pt.z + dir[0] * lat);
                    let g = 0.0;
                    add_box(&mut sign_body, [sx, g + 0.35, sz], 2.0, 0.95, 0.14, yaw);
                    add_box(&mut sign_face, [sx, g + 0.42, sz], 1.8, 0.78, 0.16, yaw);
                    add_box(&mut sign_body, [sx, g, sz], 0.12, 0.4, 0.12, 0.0);
                }
            }
        }
        let mut lamps = Acc::default();
        let mut lamp_heads = Acc::default();
        let mut poles = Acc::default();
        let mut socks = Acc::default();
        let mut sock_pole = Acc::default();
        let mut trees: [Acc; 3] = [Acc::default(), Acc::default(), Acc::default()];
        let mut n_lamps = 0;
        let mut n_trees = 0;
        for pt in &geo.points {
            let g = ter.ground(pt.x, pt.z);
            match pt.kind {
                PT_LAMP if n_lamps < 2600 => {
                    n_lamps += 1;
                    add_box(&mut poles, [pt.x, g, pt.z], 0.16, 7.5, 0.16, 0.0);
                    add_box(&mut lamp_heads, [pt.x, g + 7.4, pt.z], 0.9, 0.14, 0.4, hash2(pt.x, pt.z) * 180.0);
                }
                PT_WINDSOCK => {
                    add_box(&mut sock_pole, [pt.x, g, pt.z], 0.14, 9.0, 0.14, 0.0);
                    add_cone(&mut socks, [pt.x, g + 8.2, pt.z], 0.55, 3.2, 0.0);
                }
                PT_TREE if n_trees < 9000 => {
                    n_trees += 1;
                    let h = hash2(pt.x, pt.z);
                    add_blob(&mut trees[(h * 3.0) as usize % 3], [pt.x, g + 5.0 + h * 2.0, pt.z], 3.0 + h * 2.2, 4.4 + h * 2.4, h);
                }
                _ => {}
            }
        }
        // procedural woodland where the land-cover raster says forest, kept clear of runways/aprons
        if ter.lc.is_some() {
            let runways: Vec<([f32; 2], [f32; 2])> = geo.lines.iter().filter(|l| l.kind == L_RUNWAY).flat_map(|l| l.pts.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect();
            let step = 21.0f32;
            let reach = 2600.0f32;
            let mut ix = -reach;
            while ix < reach && n_trees < 16000 {
                let mut iz = -reach;
                while iz < reach && n_trees < 16000 {
                    let h = hash2(ix * 0.37, iz * 0.91);
                    let (x, z) = (ix + (h - 0.5) * step * 0.9, iz + (hash2(iz, ix) - 0.5) * step * 0.9);
                    iz += step;
                    if let Some(c) = ter.lc_at(x, z) {
                        if c[0] < 140 || c[1] > 100 || c[2] > 160 {
                            continue;
                        }
                    } else {
                        continue;
                    }
                    if runways.iter().any(|(a, b)| dist_to_seg([x, z], *a, *b).0 < 160.0) {
                        continue;
                    }
                    if taxi_segs.iter().any(|(a, b, _)| dist_to_seg([x, z], *a, *b).0 < 60.0) {
                        continue;
                    }
                    // thin out beyond the dense near-field
                    let r = (x * x + z * z).sqrt();
                    if r > 1500.0 && hash2(x, z) > 0.5 {
                        continue;
                    }
                    let g = ter.ground(x, z);
                    if g <= ter.sea_y() + 0.6 {
                        continue;
                    }
                    n_trees += 1;
                    let hh = hash2(x * 1.7, z * 2.3);
                    add_blob(&mut trees[(hh * 3.0) as usize % 3], [x, g + 6.0 + hh * 3.0, z], 3.4 + hh * 2.6, 5.4 + hh * 3.2, hh);
                }
                ix += step;
            }
        }
        // stand markings: yellow lead-in line, stop bar and number box from the (clearance-adjusted) stand nodes
        if let Some(apd) = crate::data::airports::find_airport(icao) {
            for n in apd.taxi_nodes.iter().filter(|n| matches!(n.kind, crate::data::airports::TaxiNodeKind::Gate | crate::data::airports::TaxiNodeKind::RemoteStand)) {
                let r = n.heading_deg.to_radians();
                let f = [r.sin(), -r.cos()];
                let yaw = f[1].atan2(f[0]).to_degrees();
                // lead-in centreline running 42 m back from the nose-wheel stop
                for k in 0..21 {
                    let s_ = 1.0 + k as f32 * 2.0;
                    add_box(&mut stand_paint, [n.pos[0] - f[0] * s_, 0.075, n.pos[1] - f[1] * s_], 1.2, 0.01, 0.22, yaw);
                }
                // stop bar across the line, and a short taxi-in arrow head
                add_box(&mut stand_paint, [n.pos[0] + f[0] * 0.3, 0.075, n.pos[1] + f[1] * 0.3], 0.3, 0.01, 3.2, yaw);
                add_box(&mut stand_paint, [n.pos[0] - f[0] * 10.5, 0.076, n.pos[1] - f[1] * 10.5], 0.3, 0.01, 2.4, yaw + 25.0);
                add_box(&mut stand_paint, [n.pos[0] - f[0] * 10.5, 0.076, n.pos[1] - f[1] * 10.5], 0.3, 0.01, 2.4, yaw - 25.0);
                // stand identification board on a short post beside the stop bar
                let (rx, rz) = (-f[1], f[0]);
                add_box(&mut sign_body, [n.pos[0] + rx * 7.0, 0.0, n.pos[1] + rz * 7.0], 0.12, 1.6, 0.12, 0.0);
                add_box(&mut sign_body, [n.pos[0] + rx * 7.0, 1.4, n.pos[1] + rz * 7.0], 0.1, 0.55, 0.9, yaw);
                add_box(&mut sign_face, [n.pos[0] + rx * 7.0, 1.45, n.pos[1] + rz * 7.0], 0.14, 0.4, 0.75, yaw);
            }
        }
        let _ = lamps.verts.len();
        push(edge, identity_mat([0.1, 0.2, 0.7], 0.4, 0.0, 0.0, 0, 1.0, 0.0, lit_blue), false);
        push(rw_lights, identity_mat([0.9, 0.9, 0.85], 0.4, 0.0, 0.0, 0, 1.0, 0.0, lit_white), false);
        push(holds, identity_mat([0.95, 0.78, 0.1], 0.6, 0.0, 0.0, 0, 1.0, 0.0, ([0.0; 3], 0.0)), false);
        push(cl_green, identity_mat([0.1, 0.8, 0.25], 0.4, 0.0, 0.0, 0, 1.0, 0.0, ([0.15, 1.0, 0.35], 3.5)), false);
        push(rw_center, identity_mat([0.95, 0.95, 0.9], 0.4, 0.0, 0.0, 0, 1.0, 0.0, lit_white), false);
        push(sign_body, identity_mat([0.04, 0.04, 0.05], 0.7, 0.2, 0.0, 0, 1.0, 0.0, ([0.0; 3], 0.0)), true);
        push(sign_face, identity_mat([0.95, 0.78, 0.05], 0.5, 0.0, 0.0, 0, 1.0, 0.0, ([1.0, 0.8, 0.1], 0.9)), true);
        push(stand_paint, identity_mat([0.95, 0.78, 0.1], 0.6, 0.0, 0.0, 0, 1.0, 0.0, ([0.0; 3], 0.0)), false);
        push(poles, identity_mat([0.40, 0.42, 0.45], 0.5, 0.6, 0.0, 7, 1.0, 0.3, ([0.0; 3], 0.0)), true);
        push(lamp_heads, identity_mat([0.9, 0.85, 0.7], 0.4, 0.0, 0.0, 0, 1.0, 0.0, lit_warm), false);
        push(sock_pole, identity_mat([0.85, 0.85, 0.88], 0.5, 0.3, 0.0, 7, 1.0, 0.2, ([0.0; 3], 0.0)), false);
        push(socks, identity_mat([1.0, 0.45, 0.08], 0.8, 0.0, 0.0, 0, 1.0, 0.0, ([0.0; 3], 0.0)), false);
        let tcol = [[0.13, 0.24, 0.10], [0.19, 0.29, 0.12], [0.10, 0.20, 0.13]];
        for (i, t) in trees.into_iter().enumerate() {
            push(t, identity_mat(tcol[i], 0.95, 0.0, 0.0, 1, 0.5, 0.55, ([0.0; 3], 0.0)), true);
        }
    }

    let sea_y = ter.sea_y();
    Some(GeoWorld { batches, landcover: ter.lc, sea_y })
}


/// A drivable road centreline sampled at ~6 m with terrain heights, used for ambient traffic.
pub struct RoadPath {
    pub pts: Vec<[f32; 3]>,
    pub cum: Vec<f32>,
    pub total: f32,
    pub width: f32,
    pub major: bool,
}

/// Cached road centrelines of an airport's baked data (roads within ~3.2 km of the field).
pub fn road_paths(icao: &str, elev_ft: i32) -> std::sync::Arc<Vec<RoadPath>> {
    use std::sync::{Arc, Mutex, OnceLock};
    static C: OnceLock<Mutex<HashMap<String, Arc<Vec<RoadPath>>>>> = OnceLock::new();
    let m = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = m.lock().unwrap().get(icao) {
        return v.clone();
    }
    let mut out: Vec<RoadPath> = Vec::new();
    if let Some(geo) = load_geo(icao) {
        let ter = Terrain { dem: load_dem(icao), lc: None, elev_m: elev_ft as f32 * 0.3048 };
        let end_h = road_end_heights(&geo);
        for (li, l) in geo.lines.iter().enumerate().filter(|(_, l)| l.kind == L_ROAD_MAJOR || l.kind == L_ROAD_MINOR) {
            if l.pts.len() < 2 || l.pts.iter().all(|q| q[0].hypot(q[1]) > 3200.0) {
                continue;
            }
            let lp = smooth_path(&l.pts, 3);
            let seg_total: f32 = lp.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            let mut run = 0.0f32;
            let lift = |d: f32| if l.level > 0 { deck_lift(d, seg_total, l.level as f32 * 6.5, end_h[li].0, end_h[li].1) } else { 0.0 };
            let mut pts: Vec<[f32; 3]> = Vec::new();
            for w in lp.windows(2) {
                let (a, b) = (w[0], w[1]);
                let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                let n = ((len / 6.0).ceil() as usize).max(1);
                for k in 0..n {
                    let t = k as f32 / n as f32;
                    let (x, z) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                    pts.push([x, ter.ground(x, z).max(0.0) + 0.18 + lift(run + len * t), z]);
                }
                run += len;
            }
            let e = *lp.last().unwrap();
            pts.push([e[0], ter.ground(e[0], e[1]).max(0.0) + 0.18 + lift(seg_total), e[1]]);
            let mut cum = vec![0.0f32];
            for i in 1..pts.len() {
                let d = ((pts[i][0] - pts[i - 1][0]).powi(2) + (pts[i][2] - pts[i - 1][2]).powi(2)).sqrt();
                cum.push(cum[i - 1] + d);
            }
            let total = *cum.last().unwrap();
            if total > 40.0 {
                out.push(RoadPath { pts, cum, total, width: l.width.max(5.0), major: l.kind == L_ROAD_MAJOR });
            }
        }
    }
    // nearest roads first so the traffic budget goes to the airport precinct
    let d0 = |r: &RoadPath| r.pts.iter().map(|p| p[0].hypot(p[2])).fold(f32::MAX, f32::min);
    out.sort_by(|a, b| d0(a).partial_cmp(&d0(b)).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(500);
    let a = Arc::new(out);
    m.lock().unwrap().insert(icao.to_string(), a.clone());
    a
}
