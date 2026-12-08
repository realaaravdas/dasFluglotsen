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
    if pts.len() < 2 {
        return;
    }
    // subdivide long segments so the ribbon hugs terrain
    let mut p: Vec<[f32; 2]> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let n = if flat { 1 } else { ((len / 35.0).ceil() as usize).max(1) };
        for k in 0..n {
            let t = k as f32 / n as f32;
            p.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    p.push(*pts.last().unwrap());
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
        let y = h(p[i][0], p[i][1]);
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
    let mut apron = Acc::default();
    for p in geo.polys.iter().filter(|p| p.kind == P_APRON) {
        fan_flat(&mut apron, &p.pts, 0.02, 1.0 / 16.0);
    }
    let mut taxi = Acc::default();
    let mut center = Acc::default();
    let mut road_major = Acc::default();
    let mut road_minor = Acc::default();
    let mut service = Acc::default();
    let mut rail = Acc::default();
    let mut jetb = Acc::default();
    let mut jetb_roof = Acc::default();
    for l in &geo.lines {
        match l.kind {
            L_TAXIWAY | L_TAXILANE => {
                ribbon(&mut taxi, &l.pts, l.width, 0.035, true, &ter, 16.0, 0.0);
                if l.kind == L_TAXIWAY {
                    ribbon(&mut center, &l.pts, 0.30, 0.050, true, &ter, 16.0, 0.0);
                }
            }
            L_ROAD_MAJOR => ribbon(&mut road_major, &l.pts, l.width, 0.05, false, &ter, 16.0, 0.0),
            L_ROAD_MINOR => ribbon(&mut road_minor, &l.pts, l.width, 0.05, false, &ter, 16.0, 0.0),
            L_SERVICE => ribbon(&mut service, &l.pts, l.width, 0.045, false, &ter, 16.0, 0.0),
            L_RAIL => ribbon(&mut rail, &l.pts, l.width, 0.06, false, &ter, 8.0, 0.0),
            L_JETBRIDGE => {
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
    push(rail, identity_mat([0.34, 0.33, 0.31], 0.95, 0.0, 0.0, 2, 1.0, 0.8, ([0.0; 3], 0.0)), false);
    push(jetb, identity_mat([0.78, 0.80, 0.84], 0.45, 0.2, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)), true);
    push(jetb_roof, identity_mat([0.62, 0.64, 0.68], 0.6, 0.2, 0.0, 7, 1.0, 0.4, ([0.0; 3], 0.0)), true);

    // ---------------- Buildings ----------------
    const WALL_PALETTE: [[f32; 3]; 8] = [
        [0.86, 0.84, 0.78], [0.78, 0.72, 0.62], [0.88, 0.88, 0.86], [0.66, 0.46, 0.38],
        [0.74, 0.76, 0.78], [0.82, 0.70, 0.55], [0.58, 0.60, 0.64], [0.90, 0.86, 0.72],
    ];
    const ROOF_PALETTE: [[f32; 3]; 4] = [[0.30, 0.18, 0.15], [0.26, 0.27, 0.29], [0.42, 0.40, 0.38], [0.20, 0.22, 0.26]];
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
        let wacc = walls.entry(wall_slot).or_default();
        let racc = roofs.entry(roof_slot).or_default();
        extrude(wacc, racc, &p.pts, gmin - 0.4, gmin + p.height.max(2.5), if p.height > 14.0 { 14.0 } else { 6.0 });
    }
    for (slot, acc) in walls {
        let mat = match slot {
            100 => identity_mat([0.84, 0.88, 0.92], 0.35, 0.1, 0.0, 3, 1.0, 0.95, ([0.0; 3], 0.0)),
            101 => identity_mat([0.70, 0.72, 0.75], 0.55, 0.45, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)),
            102 => identity_mat([0.58, 0.58, 0.58], 0.9, 0.0, 0.0, 2, 1.0, 0.9, ([0.0; 3], 0.0)),
            103..=105 => {
                let tints = [[0.62, 0.74, 0.86], [0.70, 0.78, 0.80], [0.55, 0.62, 0.72]];
                identity_mat(tints[slot - 103], 0.3, 0.2, 0.0, 3, 1.0, 0.95, ([0.0; 3], 0.0))
            }
            s => identity_mat(WALL_PALETTE[s % 8], 0.9, 0.0, 0.0, 2, 0.5, 0.45, ([0.0; 3], 0.0)),
        };
        push(acc, mat, true);
    }
    for (slot, acc) in roofs {
        let mat = match slot {
            200 => identity_mat([0.72, 0.74, 0.77], 0.7, 0.1, 0.0, 2, 1.0, 0.6, ([0.0; 3], 0.0)),
            201 => identity_mat([0.58, 0.60, 0.63], 0.5, 0.5, 0.0, 7, 1.0, 0.5, ([0.0; 3], 0.0)),
            202 | 203 => identity_mat([0.38, 0.38, 0.40], 0.9, 0.0, 0.0, 2, 1.0, 0.8, ([0.0; 3], 0.0)),
            s => identity_mat(ROOF_PALETTE[(s - 204) % 4], 0.85, 0.0, 0.0, 9, 1.0, 0.7, ([0.0; 3], 0.0)),
        };
        push(acc, mat, true);
    }

    let sea_y = ter.sea_y();
    Some(GeoWorld { batches, landcover: ter.lc, sea_y })
}
