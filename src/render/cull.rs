//! CPU visibility culling (no GPU types, unit-tested).
//!
//! Every pass (main view, three sun-shadow cascades) draws only what can land inside its clip volume. A mesh
//! instance is skipped when its bounding sphere lies entirely outside one of the six clip planes of the pass's
//! view-projection matrix; a tile of a baked world mesh when its box does. The GPU would clip that geometry away
//! anyway (the vertex shaders are plain transforms, no displacement), so the picture is unchanged; only the
//! vertex work, rasteriser setup and instance uploads for invisible things go.

use glam::{Mat4, Vec3, Vec4};

/// `DFL_NOCULL=1` draws everything in every pass (for A/B comparisons).
pub fn disabled() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("DFL_NOCULL").map(|v| v != "0").unwrap_or(false))
}

/// The six inward-facing, normalised clip planes of a view-projection matrix (wgpu clip space:
/// `-w ≤ x, y ≤ w`, `0 ≤ z ≤ w`; works for reversed-Z perspective and for orthographic matrices).
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn from_matrix(m: &Mat4) -> Self {
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        Self {
            planes: raw.map(|p| {
                let l = p.truncate().length();
                if l > 0.0 {
                    p / l
                } else {
                    p
                }
            }),
        }
    }

    /// False only when the sphere is certainly outside.
    #[inline]
    pub fn sphere(&self, c: Vec3, r: f32) -> bool {
        self.planes.iter().all(|p| p.truncate().dot(c) + p.w >= -r)
    }

    /// False only when the axis-aligned box is certainly outside.
    #[inline]
    pub fn aabb(&self, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().all(|p| {
            let v = Vec3::new(
                if p.x >= 0.0 { max.x } else { min.x },
                if p.y >= 0.0 { max.y } else { min.y },
                if p.z >= 0.0 { max.z } else { min.z },
            );
            p.truncate().dot(v) + p.w >= 0.0
        })
    }
}

/// Object-space bounding sphere `[cx, cy, cz, r]` (centre of the box round the points).
pub fn mesh_sphere<I: IntoIterator<Item = [f32; 3]>>(points: I) -> [f32; 4] {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut pts = Vec::new();
    for p in points {
        let v = Vec3::from(p);
        lo = lo.min(v);
        hi = hi.max(v);
        pts.push(v);
    }
    if pts.is_empty() {
        return [0.0; 4];
    }
    let c = (lo + hi) * 0.5;
    let r = pts.iter().map(|p| p.distance(c)).fold(0.0f32, f32::max);
    // a hair of slack for float rounding in the transform
    [c.x, c.y, c.z, r * 1.0001 + 1e-4]
}

/// World-space bounding sphere of an instance (`model` column-major as in `InstanceRaw`).
#[inline]
pub fn instance_sphere(m: &[[f32; 4]; 4], s: [f32; 4]) -> (Vec3, f32) {
    let c = Vec3::new(
        m[0][0] * s[0] + m[1][0] * s[1] + m[2][0] * s[2] + m[3][0],
        m[0][1] * s[0] + m[1][1] * s[1] + m[2][1] * s[2] + m[3][1],
        m[0][2] * s[0] + m[1][2] * s[1] + m[2][2] * s[2] + m[3][2],
    );
    let len2 = |k: usize| m[k][0] * m[k][0] + m[k][1] * m[k][1] + m[k][2] * m[k][2];
    let scale = len2(0).max(len2(1)).max(len2(2)).sqrt();
    (c, s[3] * scale)
}

/// A run of triangles of a world mesh that share a ground tile, with its world-space box.
#[derive(Clone, Copy, Debug)]
pub struct Tile {
    /// first index and index count in the (re-ordered) index buffer
    pub first: u32,
    pub count: u32,
    pub min: Vec3,
    pub max: Vec3,
}

/// Triangles per mesh below which a world mesh stays one tile.
const TILE_MIN_TRIS: usize = 4096;
/// Tiles per side at most; the tile edge is at least this many metres.
const TILES_PER_SIDE: f32 = 16.0;
const TILE_MIN_EDGE_M: f32 = 250.0;

/// Re-order a world mesh's triangles by ground tile (stable: triangles keep their order within a tile) and
/// return the tiles in index order. `model` is the instance matrix the mesh is drawn with.
pub fn tile_mesh(pos: &[[f32; 3]], idx: &mut Vec<u32>, model: &Mat4) -> Vec<Tile> {
    let world: Vec<Vec3> = pos.iter().map(|p| model.transform_point3(Vec3::from(*p))).collect();
    let ntri = idx.len() / 3;
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &i in idx.iter() {
        let p = world[i as usize];
        lo = lo.min(p);
        hi = hi.max(p);
    }
    if ntri == 0 {
        return Vec::new();
    }
    let ext = (hi.x - lo.x).max(hi.z - lo.z);
    let edge = (ext / TILES_PER_SIDE).max(TILE_MIN_EDGE_M);
    if ntri < TILE_MIN_TRIS || ext <= edge {
        return vec![Tile { first: 0, count: idx.len() as u32, min: lo, max: hi }];
    }
    let n = ((hi.x - lo.x) / edge).floor() as usize + 1;
    let m = ((hi.z - lo.z) / edge).floor() as usize + 1;
    let keys: Vec<u32> = (0..ntri)
        .map(|t| {
            let c = (world[idx[3 * t] as usize] + world[idx[3 * t + 1] as usize] + world[idx[3 * t + 2] as usize]) / 3.0;
            let tx = (((c.x - lo.x) / edge).floor().max(0.0) as usize).min(n - 1);
            let tz = (((c.z - lo.z) / edge).floor().max(0.0) as usize).min(m - 1);
            (tz * n + tx) as u32
        })
        .collect();
    // counting sort by tile (stable, linear): triangles keep their order within a tile
    let mut start = vec![0usize; n * m + 1];
    for &k in &keys {
        start[k as usize + 1] += 1;
    }
    for k in 0..n * m {
        start[k + 1] += start[k];
    }
    let mut cursor = start.clone();
    let mut out_idx = vec![0u32; idx.len()];
    for (t, &k) in keys.iter().enumerate() {
        let o = cursor[k as usize] * 3;
        out_idx[o..o + 3].copy_from_slice(&idx[3 * t..3 * t + 3]);
        cursor[k as usize] += 1;
    }
    let mut tiles: Vec<Tile> = Vec::new();
    for k in 0..n * m {
        let (a, b) = (start[k] * 3, start[k + 1] * 3);
        if a == b {
            continue;
        }
        let (mut tmin, mut tmax) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &vi in &out_idx[a..b] {
            let p = world[vi as usize];
            tmin = tmin.min(p);
            tmax = tmax.max(p);
        }
        tiles.push(Tile { first: a as u32, count: (b - a) as u32, min: tmin, max: tmax });
    }
    *idx = out_idx;
    tiles
}

/// Append the index ranges of the visible tiles to `out`, merging neighbours that are contiguous in the buffer.
pub fn visible_ranges(tiles: &[Tile], fr: &Frustum, out: &mut Vec<(u32, u32)>) {
    for t in tiles {
        if !fr.aabb(t.min, t.max) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == t.first => last.1 = t.first + t.count,
            _ => out.push((t.first, t.first + t.count)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Mat4 {
        // reversed-Z perspective like the renderer, looking down -Z from the origin
        let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 18000.0, 0.25);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        proj * view
    }

    #[test]
    fn perspective_planes() {
        let f = Frustum::from_matrix(&cam());
        assert!(f.sphere(Vec3::new(0.0, 0.0, -100.0), 1.0));
        assert!(!f.sphere(Vec3::new(0.0, 0.0, 100.0), 1.0), "behind the eye");
        assert!(!f.sphere(Vec3::new(500.0, 0.0, -100.0), 1.0), "far right");
        assert!(f.sphere(Vec3::new(500.0, 0.0, -100.0), 450.0), "big enough to reach in");
        assert!(!f.sphere(Vec3::new(0.0, 0.0, -19000.0), 10.0), "beyond the far plane");
        assert!(f.sphere(Vec3::new(0.0, 0.0, -0.2), 0.1), "straddles the near plane");
        assert!(!f.sphere(Vec3::new(0.0, 0.0, 0.2), 0.1), "just behind the eye");
        assert!(f.aabb(Vec3::new(-1.0, -1.0, -50.0), Vec3::new(1.0, 1.0, -40.0)));
        assert!(!f.aabb(Vec3::new(-1.0, -1.0, 40.0), Vec3::new(1.0, 1.0, 50.0)));
    }

    #[test]
    fn ortho_planes() {
        let light_view = Mat4::look_at_rh(Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO, Vec3::Z);
        let m = Mat4::orthographic_rh(-10.0, 10.0, -10.0, 10.0, 10.0, 200.0) * light_view;
        let f = Frustum::from_matrix(&m);
        assert!(f.sphere(Vec3::new(5.0, 0.0, 5.0), 0.5));
        assert!(!f.sphere(Vec3::new(30.0, 0.0, 0.0), 0.5));
        assert!(!f.sphere(Vec3::new(0.0, 95.0, 0.0), 1.0), "between the light and its near plane");
    }

    /// The culling test must never reject anything the GPU would draw: sample points inside the clip volume.
    #[test]
    fn never_rejects_visible_points() {
        let m = cam();
        let f = Frustum::from_matrix(&m);
        let inv = m.inverse();
        let mut s = 12345u32;
        let mut rnd = || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..20000 {
            let ndc = Vec3::new(rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0, rnd().powi(6));
            let p = inv.project_point3(ndc);
            assert!(f.sphere(p, 1e-4 * p.length().max(1.0)) || p.length() > 17990.0, "{ndc:?} -> {p:?}");
        }
    }

    #[test]
    fn instance_sphere_scaled() {
        let m = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 5.0, 1.0), glam::Quat::from_rotation_y(0.7), Vec3::new(10.0, 0.0, 3.0));
        let (c, r) = instance_sphere(&m.to_cols_array_2d(), [1.0, 0.0, 0.0, 1.0]);
        assert!((c - m.transform_point3(Vec3::X)).length() < 1e-4);
        assert!((r - 5.0).abs() < 1e-4);
    }

    #[test]
    fn tiling_keeps_every_triangle() {
        // a 40 x 40 grid of quads over 8 km
        let n = 41;
        let pos: Vec<[f32; 3]> = (0..n * n).map(|i| [(i % n) as f32 * 200.0 - 4000.0, 0.0, (i / n) as f32 * 200.0 - 4000.0]).collect();
        let mut idx = Vec::new();
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let a = (z * n + x) as u32;
                idx.extend_from_slice(&[a, a + n as u32, a + 1, a + 1, a + n as u32, a + n as u32 + 1]);
            }
        }
        // repeat so it passes the tiling threshold
        let base = idx.clone();
        for _ in 0..2 {
            idx.extend_from_slice(&base);
        }
        let mut sorted = idx.clone();
        let tiles = tile_mesh(&pos, &mut sorted, &Mat4::IDENTITY);
        assert!(tiles.len() > 50);
        assert_eq!(tiles.iter().map(|t| t.count as usize).sum::<usize>(), idx.len());
        let mut a: Vec<[u32; 3]> = idx.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        let mut b: Vec<[u32; 3]> = sorted.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        // every triangle lies in its tile's box
        for t in &tiles {
            for k in (t.first..t.first + t.count).step_by(3) {
                for j in 0..3 {
                    let p = Vec3::from(pos[sorted[(k + j) as usize] as usize]);
                    assert!(p.cmpge(t.min).all() && p.cmple(t.max).all());
                }
            }
        }
        // ranges merge
        let f = Frustum::from_matrix(&Mat4::orthographic_rh(-1e5, 1e5, -1e5, 1e5, -1e5, 1e5));
        let mut out = Vec::new();
        visible_ranges(&tiles, &f, &mut out);
        assert_eq!(out, vec![(0, idx.len() as u32)]);
    }
}
