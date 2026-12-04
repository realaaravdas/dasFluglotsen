pub const TEX_SIZE: u32 = 512;
pub const TEX_LAYERS: u32 = 10;

#[inline]
fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1442695041));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32 & 0xffff) as f32 / 65535.0
}

#[inline]
fn value_noise_tile(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let fx = u * period as f32;
    let fy = v * period as f32;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);

    let x0w = x0.rem_euclid(period);
    let y0w = y0.rem_euclid(period);
    let x1w = (x0 + 1).rem_euclid(period);
    let y1w = (y0 + 1).rem_euclid(period);

    let a = hash2(x0w, y0w, seed);
    let b = hash2(x1w, y0w, seed);
    let c = hash2(x0w, y1w, seed);
    let d = hash2(x1w, y1w, seed);

    let ab = a + (b - a) * sx;
    let cd = c + (d - c) * sx;
    ab + (cd - ab) * sy
}

fn fbm_tile(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut p = base_period;
    for o in 0..octaves {
        sum += amp * value_noise_tile(u, v, p, seed + o * 31);
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm.max(0.001)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Generates all 10 tileable 512x512 RGBA8 procedural textures.
pub fn generate_texture_array() -> Vec<u8> {
    let layer_bytes = (TEX_SIZE * TEX_SIZE * 4) as usize;
    let mut out = vec![0u8; layer_bytes * TEX_LAYERS as usize];

    for layer in 0..TEX_LAYERS {
        let base = layer as usize * layer_bytes;
        for y in 0..TEX_SIZE {
            let v = y as f32 / TEX_SIZE as f32;
            for x in 0..TEX_SIZE {
                let u = x as f32 / TEX_SIZE as f32;
                let [r, g, b, a] = sample_layer(layer, u, v);
                let idx = base + ((y * TEX_SIZE + x) as usize) * 4;
                out[idx] = to_u8(r);
                out[idx + 1] = to_u8(g);
                out[idx + 2] = to_u8(b);
                out[idx + 3] = to_u8(a);
            }
        }
    }
    out
}

fn sample_layer(layer: u32, u: f32, v: f32) -> [f32; 4] {
    match layer {
        // 0: Worn Runway Asphalt — fine aggregate grit, rubber touchdown marks, hairline tar seams
        0 => {
            let grain = fbm_tile(u, v, 24, 3, 11);
            let streak = fbm_tile(u * 0.4, v * 3.0, 10, 2, 29);
            let rubber = ((u - 0.5).abs() * 2.5).clamp(0.0, 1.0);
            let skid = (1.0 - rubber) * 0.16 * (0.45 + 0.55 * streak);
            let crack = if (fbm_tile(u, v, 8, 2, 47) - 0.5).abs() < 0.012 { 0.18 } else { 0.0 };
            let val = (0.74 + grain * 0.34 - skid - crack).clamp(0.42, 1.0);
            [val, val * 1.01, val * 1.03, 1.0]
        }
        // 1: Painterly Gouache Terrain — rich organic brush strokes & subtle micro-relief
        1 => {
            let su = u + 0.07 * fbm_tile(u, v, 5, 2, 71);
            let sv = v + 0.03 * fbm_tile(u, v, 9, 2, 83);
            let b1 = fbm_tile(su * 2.4, sv * 0.8, 8, 3, 101);
            let b2 = fbm_tile(su * 0.9, sv * 2.4, 12, 3, 137);
            let raw = b1 * 0.62 + b2 * 0.38;
            let stepped = (raw * 9.0).floor() / 9.0;
            let luma = 0.72 + (raw * 0.72 + stepped * 0.28) * 0.36;
            [luma * 0.99, luma * 1.01, luma * 0.97, 1.0]
        }
        // 2: Architectural Concrete & Cladding — crisp panel joints & rain weathering
        2 => {
            let px = (u * 8.0).fract();
            let py = (v * 8.0).fract();
            let seam = if px < 0.03 || py < 0.03 { 0.20 } else { 0.0 };
            let streak = fbm_tile(u * 4.0, v * 0.5, 6, 2, 211);
            let stucco = fbm_tile(u, v, 14, 3, 223);
            let base = 0.80 + stucco * 0.18 + streak * 0.07 - seam;
            [base, base * 0.99, base * 0.98, 1.0]
        }
        // 3: Active Architectural Windows — crisp skyscraper/house panes with warm/cool lit interiors
        3 => {
            let gx = (u * 10.0).floor() as i32;
            let gy = (v * 10.0).floor() as i32;
            let fx = (u * 10.0).fract();
            let fy = (v * 10.0).fract();
            let in_pane = fx > 0.14 && fx < 0.86 && fy > 0.16 && fy < 0.84;
            if !in_pane {
                let wall = 0.64 + fbm_tile(u, v, 8, 2, 307) * 0.12;
                [wall, wall * 0.98, wall * 0.96, 0.0]
            } else {
                let h = hash2(gx, gy, 331);
                let curtain = if fy < 0.32 { 0.80 } else { 1.0 };
                let lit_mask = if h > 0.34 { 1.0 } else { 0.08 };
                if h > 0.70 {
                    [0.60 * curtain, 0.86 * curtain, 1.0, lit_mask]
                } else {
                    [1.0 * curtain, 0.80 * curtain, 0.46, lit_mask]
                }
            }
        }
        // 4: Warm Watchtower Walnut/Oak Wood Grain — rich timber planks & rings
        4 => {
            let plank = (v * 6.0).fract();
            let seam = if plank < 0.04 { 0.32 } else { 0.0 };
            let grain_arg = (v * 34.0) + fbm_tile(u * 0.5, v * 2.5, 5, 3, 401) * 10.0;
            let rings = 0.5 + 0.5 * grain_arg.sin();
            let r = (0.85 + rings * 0.18 - seam).clamp(0.32, 1.0);
            let g = (0.72 + rings * 0.15 - seam).clamp(0.26, 0.95);
            let b = (0.58 + rings * 0.11 - seam).clamp(0.18, 0.85);
            [r, g, b, 1.0]
        }
        // 5: Aircraft Fuselage Panels & Oval Cabin Windows
        5 => {
            let panel = if (u * 10.0).fract() < 0.024 || (v * 12.0).fract() < 0.02 { 0.11 } else { 0.0 };
            let brushed = fbm_tile(u * 0.5, v * 4.0, 14, 2, 503);
            let win_band = (v - 0.25).abs() < 0.036 || (v - 0.75).abs() < 0.036;
            let win_slot = (u * 26.0).fract() > 0.28 && (u * 26.0).fract() < 0.72;
            if win_band && win_slot {
                [0.14, 0.20, 0.28, 0.72]
            } else {
                let metal = 0.91 + brushed * 0.12 - panel;
                [metal, metal, metal * 1.01, 0.0]
            }
        }
        // 6: Ocean Water Ripples — multi-scale wave crests
        6 => {
            let w1 = fbm_tile(u * 2.0, v * 3.5, 10, 3, 607);
            let w2 = fbm_tile(u * 3.5 + 0.25, v * 1.5, 14, 2, 619);
            let crest = ((w1 * 0.6 + w2 * 0.4) * 6.0).fract();
            let foam = if crest > 0.87 { 0.24 } else { 0.0 };
            let base = 0.78 + w1 * 0.20 + foam;
            [base * 0.92, base * 0.98, base * 1.05, 1.0]
        }
        // 7: Weathered Anodized Enamel / Industrial Metal
        7 => {
            let grit = fbm_tile(u, v, 12, 2, 709);
            let edge = if u < 0.03 || u > 0.97 || v < 0.03 || v > 0.97 { 0.12 } else { 0.0 };
            let luma = 0.86 + grit * 0.16 - edge;
            [luma, luma, luma, 1.0]
        }
        // 8: Live macOS Yosemite + STARS ATC Monitor Display (for 3D cab iMacs!)
        8 => {
            // Top Yosemite menubar
            if v < 0.055 {
                return [0.88, 0.90, 0.94, 0.45];
            }
            // Dock bar at bottom
            if v > 0.89 && u > 0.22 && u < 0.78 {
                return [0.76, 0.82, 0.92, 0.55];
            }
            // Window frame
            let in_win = u > 0.05 && u < 0.95 && v > 0.08 && v < 0.87;
            if !in_win {
                return [0.10, 0.26, 0.56, 0.35];
            }
            // Window titlebar
            if v < 0.135 {
                if u > 0.07 && u < 0.085 && (v - 0.108).abs() < 0.012 {
                    return [0.98, 0.35, 0.32, 0.85];
                }
                if u > 0.092 && u < 0.107 && (v - 0.108).abs() < 0.012 {
                    return [0.98, 0.76, 0.22, 0.85];
                }
                if u > 0.114 && u < 0.129 && (v - 0.108).abs() < 0.012 {
                    return [0.20, 0.82, 0.34, 0.85];
                }
                return [0.86, 0.88, 0.91, 0.40];
            }
            // Left: Dark green STARS Radar Scope!
            if u < 0.62 {
                let rx = (u - 0.335) / 0.26;
                let ry = (v - 0.50) / 0.34;
                let r = (rx * rx + ry * ry).sqrt();
                let ring = ((r * 4.0).fract() < 0.04) && r < 1.02;
                let cross = ((rx.abs() < 0.015 || ry.abs() < 0.015) && r < 0.98)
                    || ((rx * 0.7 + ry * 0.7).abs() < 0.015 && r < 0.6);
                let blip1 = ((rx - 0.32).powi(2) + (ry + 0.18).powi(2)) < 0.0022;
                let blip2 = ((rx + 0.24).powi(2) + (ry - 0.26).powi(2)) < 0.0022;
                let blip3 = ((rx - 0.08).powi(2) + (ry - 0.12).powi(2)) < 0.0022;
                if blip1 || blip2 || blip3 {
                    [0.32, 1.0, 0.52, 1.0]
                } else if cross {
                    [0.36, 0.92, 0.84, 0.85]
                } else if ring {
                    [0.16, 0.62, 0.35, 0.75]
                } else {
                    [0.02, 0.09, 0.05, 0.55]
                }
            } else {
                // Right: Flight strips + Aqua buttons
                let strip_y = (v * 9.0).fract();
                if v < 0.34 && u > 0.66 && u < 0.92 {
                    return if u < 0.79 { [0.16, 0.52, 0.98, 0.85] } else { [0.18, 0.74, 0.34, 0.85] };
                }
                if strip_y < 0.16 || u < 0.65 || u > 0.93 {
                    [0.86, 0.89, 0.93, 0.35]
                } else if u < 0.665 {
                    [0.18, 0.45, 0.92, 0.75]
                } else {
                    [0.96, 0.97, 0.99, 0.45]
                }
            }
        }
        // 9: Residential Roof Shingles & Architectural Tiles
        _ => {
            let row = (v * 14.0).floor() as i32;
            let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
            let fy = (v * 14.0).fract();
            let fx = (u * 10.0 + stagger).fract();
            let seam = if fy < 0.09 || fx < 0.05 { 0.24 } else { 0.0 };
            let var_tile = hash2((u * 10.0 + stagger).floor() as i32, row, 907) * 0.16;
            let grit = fbm_tile(u, v, 16, 2, 919) * 0.10;
            let val = (0.76 + var_tile + grit - seam).clamp(0.38, 1.0);
            [val, val * 0.98, val * 0.96, 1.0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_textures_valid_and_varied() {
        let data = generate_texture_array();
        let expected = (TEX_SIZE * TEX_SIZE * 4 * TEX_LAYERS) as usize;
        assert_eq!(data.len(), expected);
        let layer_len = (TEX_SIZE * TEX_SIZE * 4) as usize;
        for l in 0..TEX_LAYERS as usize {
            let slice = &data[l * layer_len..(l + 1) * layer_len];
            let first = slice[0];
            assert!(slice.iter().step_by(4).any(|&px| px != first), "Layer {} is flat!", l);
        }
    }
}
