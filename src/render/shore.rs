//! Signed distance to the shoreline, built once per airport from the land-cover water mask (green channel).
//!
//! The world shader uses it for surf: wave fronts that run parallel to the coast and travel shoreward, break
//! into whitewater a few metres out, and run up onto the land as a thin swash sheet. Positive = metres out over
//! the water, negative = metres inland. A second channel says how "built" the shore is (1 within ~0.8 km of a
//! runway, where airport shores are rock revetments and sea walls, fading to 0 by 1.4 km, where natural beaches
//! take over). Stored at half the land-cover resolution as Rg16Float (16 MB at 2048²).

/// Distances are clamped to this many metres either side of the shore (the shader only looks within ~120 m).
pub const SHORE_CLAMP_M: f32 = 250.0;

/// 1-D squared Euclidean distance transform (Felzenszwalb & Huttenlocher): `f` holds 0 at features and a large
/// value elsewhere; on return `d[i] = min_j ((i-j)² + f[j])`.
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    let inter = |q: usize, p: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
    for q in 1..n {
        let mut s = inter(q, v[k]);
        // z[0] = -inf, so k never drops below 0
        while s <= z[k] {
            k -= 1;
            s = inter(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        d[q] = dq * dq + f[p];
    }
}

/// Squared distance (in pixels²) from every pixel to the nearest pixel where `feature` is true.
fn edt_2d(feature: &[bool], n: usize) -> Vec<f32> {
    const BIG: f32 = 1.0e12;
    let mut g: Vec<f32> = feature.iter().map(|&b| if b { 0.0 } else { BIG }).collect();
    let mut f = vec![0.0f32; n];
    let mut d = vec![0.0f32; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f32; n + 1];
    // columns
    for x in 0..n {
        for y in 0..n {
            f[y] = g[y * n + x];
        }
        edt_1d(&f, &mut d, &mut v, &mut z);
        for y in 0..n {
            g[y * n + x] = d[y];
        }
    }
    // rows
    for y in 0..n {
        let row = &mut g[y * n..(y + 1) * n];
        f.copy_from_slice(row);
        edt_1d(&f, &mut d, &mut v, &mut z);
        row.copy_from_slice(&d);
    }
    g
}

/// f32 -> IEEE half bits (round to nearest; tiny values flush to zero, huge ones to infinity).
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u32;
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = b & 0x7f_ffff;
    if exp <= 0 {
        return sign as u16;
    }
    if exp >= 31 {
        return (sign | 0x7c00) as u16;
    }
    let mut h = sign | ((exp as u32) << 10) | (man >> 13);
    if man & 0x1000 != 0 {
        h += 1;
    }
    h as u16
}

/// Distance (m) from `p` to the segment a-b.
fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, abz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (abx * abx + abz * abz).max(1e-6);
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * abz) / l2).clamp(0.0, 1.0);
    let (dx, dz) = (p[0] - a[0] - abx * t, p[1] - a[1] - abz * t);
    (dx * dx + dz * dz).sqrt()
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shore field at half the land-cover resolution: returns (size, [signed shoreline distance m, built weight]) row-major
/// in the land-cover's own orientation (row = +z, column = +x, centred on the airport). `lc_rgba` is the land-cover
/// raster (`size`², RGBA8, water in G), `half_extent_m` its half size, `runways` the centre-line segments (x, z).
pub fn shore_sdf(lc_rgba: &[u8], lc_size: u32, half_extent_m: f32, runways: &[([f32; 2], [f32; 2])]) -> (u32, Vec<[f32; 2]>) {
    let ls = lc_size as usize;
    let n = (ls / 2).max(1);
    let px_m = 2.0 * half_extent_m / n as f32;
    // a half-res pixel is water when at least two of its four land-cover texels are
    let mut water = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut c = 0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (sx, sy) = ((2 * x + dx).min(ls - 1), (2 * y + dy).min(ls - 1));
                if lc_rgba.get((sy * ls + sx) * 4 + 1).copied().unwrap_or(0) > 127 {
                    c += 1;
                }
            }
            water[y * n + x] = c >= 2;
        }
    }
    let land: Vec<bool> = water.iter().map(|w| !w).collect();
    let to_land = edt_2d(&land, n);
    let to_water = edt_2d(&water, n);
    let out = (0..n * n)
        .map(|i| {
            // pixel centres sit half a pixel from the edge between the classes
            let m = if water[i] { to_land[i].sqrt() - 0.5 } else { -(to_water[i].sqrt() - 0.5) };
            let d = (m * px_m).clamp(-SHORE_CLAMP_M, SHORE_CLAMP_M);
            // only pixels near the shore need the (per-runway) built weight
            let built = if d.abs() < 150.0 {
                let p = [((i % n) as f32 + 0.5) * px_m - half_extent_m, ((i / n) as f32 + 0.5) * px_m - half_extent_m];
                let rd = runways.iter().map(|&(a, b)| seg_dist(p, a, b)).fold(f32::INFINITY, f32::min);
                1.0 - smoothstep(800.0, 1400.0, rd)
            } else {
                0.0
            };
            [d, built]
        })
        .collect();
    (n as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(size: usize, water: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        let mut v = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                if water(x, y) {
                    v[(y * size + x) * 4 + 1] = 255;
                }
            }
        }
        v
    }

    #[test]
    fn straight_shore_is_linear_and_signed() {
        // 128² raster over 128 m (1 m texels): water for x >= 64 -> 64² half-res at 2 m
        let lc = raster(128, |x, _| x >= 64);
        let (n, d) = shore_sdf(&lc, 128, 64.0, &[([-1000.0, 0.0], [-900.0, 0.0])]);
        assert_eq!(n, 64);
        let row: Vec<f32> = d[20 * 64..21 * 64].iter().map(|v| v[0]).collect();
        // half-res pixel 32 is the first water pixel (centre 1 m from the shore), 31 the last land one
        assert!((row[32] - 1.0).abs() < 1e-3, "{}", row[32]);
        assert!((row[31] + 1.0).abs() < 1e-3, "{}", row[31]);
        assert!((row[40] - 17.0).abs() < 1e-3, "{}", row[40]);
        assert!((row[10] + 43.0).abs() < 1e-3, "{}", row[10]);
        for x in 1..64 {
            assert!(row[x] > row[x - 1], "monotone offshore");
        }
    }

    #[test]
    fn round_island_is_euclidean() {
        // land disc of radius 20 px (half-res) in open water: distance offshore grows radially, not in a diamond
        let lc = raster(128, |x, y| {
            let (dx, dy) = (x as f32 - 64.0, y as f32 - 64.0);
            (dx * dx + dy * dy).sqrt() > 40.0
        });
        let (n, d) = shore_sdf(&lc, 128, 64.0, &[([-1000.0, 0.0], [-900.0, 0.0])]);
        let at = |x: usize, y: usize| d[y * n as usize + x][0];
        // 2 m per half-res pixel: the shore is ~40 m from the centre
        let axis = at(32 + 25, 32); // 25 px = 50 m out along x
        let diag = at(32 + 18, 32 + 18); // ~25.5 px along the diagonal
        assert!((axis - 10.0).abs() < 2.5, "axis {axis}");
        assert!((diag - 10.9).abs() < 2.5, "diag {diag}");
        assert!(at(32, 32) < -35.0, "centre is inland");
    }

    #[test]
    fn built_shore_follows_the_runways() {
        let lc = raster(128, |x, _| x >= 64);
        // 64 m half extent: a runway along x = -40 .. -20 at z = 0
        let (n, d) = shore_sdf(&lc, 128, 64.0, &[([-40.0, 0.0], [-20.0, 0.0])]);
        assert_eq!(n, 64);
        assert!(d.iter().all(|v| v[1] > 0.99), "the whole little raster is within 800 m of the runway");
        let (_, far) = shore_sdf(&lc, 128, 64.0, &[([-5000.0, 0.0], [-4900.0, 0.0])]);
        assert!(far.iter().all(|v| v[1] < 0.01), "a runway 5 km away builds nothing");
    }

    #[test]
    fn half_floats() {
        for &x in &[0.0f32, 1.0, -1.0, 2.5, -250.0, 0.333, 100.125] {
            let h = f16_bits(x);
            let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
            let e = ((h >> 10) & 0x1f) as i32;
            let m = (h & 0x3ff) as f32;
            let v = if e == 0 { 0.0 } else { s * (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
            assert!((v - x).abs() <= x.abs() * 0.001 + 1e-6, "{x} -> {v}");
        }
    }
}
