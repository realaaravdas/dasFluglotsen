pub const TEX_SIZE: u32 = 256;
pub const TEX_LAYERS: u32 = 8;

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1442695041));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32 & 0xffff) as f32 / 65535.0
}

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

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Generates all 8 tileable 256x256 RGBA8 painterly textures concatenated layer by layer.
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
        // 0: Worn Runway Asphalt — aggregate grain, rubber skid bands, hairline tar cracks
        0 => {
            let grain = fbm_tile(u, v, 16, 4, 11);
            let streak = fbm_tile(u * 0.4, v * 3.0, 8, 3, 29);
            let rubber = ((u - 0.5).abs() * 2.4).clamp(0.0, 1.0);
            let skid = (1.0 - rubber) * 0.14 * (0.5 + 0.5 * streak);
            let crack = if (fbm_tile(u, v, 6, 3, 47) - 0.5).abs() < 0.014 { 0.16 } else { 0.0 };
            let val = (0.76 + grain * 0.30 - skid - crack).clamp(0.45, 1.0);
            [val, val * 1.01, val * 1.03, 1.0]
        }
        // 1: Painterly Gouache Terrain — layered brush strokes (adapts to grass, snow, rock, sand)
        1 => {
            let stroke_u = u + 0.08 * fbm_tile(u, v, 4, 2, 71);
            let stroke_v = v + 0.03 * fbm_tile(u, v, 8, 2, 83);
            let brush1 = fbm_tile(stroke_u * 2.5, stroke_v * 0.75, 6, 4, 101);
            let brush2 = fbm_tile(stroke_u * 0.8, stroke_v * 2.2, 10, 3, 137);
            // Subtle stepped painterly tonal variation like The Long Dark ground!
            let raw = brush1 * 0.62 + brush2 * 0.38;
            let stepped = (raw * 7.0).floor() / 7.0;
            let blend = raw * 0.65 + stepped * 0.35;
            let luma = 0.72 + blend * 0.38;
            [luma * 0.99, luma * 1.01, luma * 0.97, 1.0]
        }
        // 2: Architectural Concrete & Cladding — panel seams, vertical rain weathering
        2 => {
            let panel_x = (u * 6.0).fract();
            let panel_y = (v * 6.0).fract();
            let seam = if panel_x < 0.04 || panel_y < 0.04 { 0.18 } else { 0.0 };
            let streak = fbm_tile(u * 3.0, v * 0.5, 6, 3, 211);
            let stucco = fbm_tile(u, v, 12, 3, 223);
            let base = 0.80 + stucco * 0.18 + streak * 0.08 - seam;
            [base, base * 0.99, base * 0.98, 1.0]
        }
        // 3: Active Architectural Windows — structured window grid with warm/cool rooms in alpha
        3 => {
            let gx = (u * 8.0).floor() as i32;
            let gy = (v * 8.0).floor() as i32;
            let fx = (u * 8.0).fract();
            let fy = (v * 8.0).fract();
            let in_pane = fx > 0.16 && fx < 0.84 && fy > 0.18 && fy < 0.82;
            if !in_pane {
                let wall = 0.66 + fbm_tile(u, v, 8, 2, 307) * 0.12;
                [wall, wall * 0.98, wall * 0.96, 0.0]
            } else {
                let h = hash2(gx, gy, 331);
                let curtain = if fy < 0.34 { 0.82 } else { 1.0 };
                let lit_mask = if h > 0.36 { 1.0 } else { 0.08 };
                // Warm amber vs cool fluorescent stored in RGB, emissive mask in Alpha!
                if h > 0.72 {
                    [0.62 * curtain, 0.85 * curtain, 0.98, lit_mask]
                } else {
                    [0.98 * curtain, 0.80 * curtain, 0.48, lit_mask]
                }
            }
        }
        // 4: Warm Watchtower Wood & Timber — plank seams + organic wood grain rings
        4 => {
            let plank = (v * 5.0).fract();
            let seam = if plank < 0.05 { 0.28 } else { 0.0 };
            let grain_arg = (v * 28.0) + fbm_tile(u * 0.6, v * 2.0, 4, 3, 401) * 9.0;
            let rings = 0.5 + 0.5 * grain_arg.sin();
            let r = (0.86 + rings * 0.16 - seam).clamp(0.35, 1.0);
            let g = (0.74 + rings * 0.14 - seam).clamp(0.28, 0.95);
            let b = (0.60 + rings * 0.10 - seam).clamp(0.20, 0.85);
            [r, g, b, 1.0]
        }
        // 5: Aircraft Fuselage Panels & Cabin Windows — brushed skin, seams, window strip
        5 => {
            let panel = if (u * 8.0).fract() < 0.03 || (v * 10.0).fract() < 0.025 { 0.10 } else { 0.0 };
            let brushed = fbm_tile(u * 0.5, v * 4.0, 12, 3, 503);
            // Mid-belt dark oval-ish cabin windows along v ~ 0.48..0.55 and 0.95..1.0 wrap
            let win_band = (v - 0.25).abs() < 0.038 || (v - 0.75).abs() < 0.038;
            let win_slot = (u * 24.0).fract() > 0.28 && (u * 24.0).fract() < 0.72;
            if win_band && win_slot {
                [0.16, 0.22, 0.30, 0.65]
            } else {
                let metal = 0.90 + brushed * 0.12 - panel;
                [metal, metal, metal * 1.01, 0.0]
            }
        }
        // 6: Painterly Water Ripples — stylized layered crests
        6 => {
            let w1 = fbm_tile(u * 1.5, v * 3.0, 8, 3, 607);
            let w2 = fbm_tile(u * 3.0 + 0.3, v * 1.5, 12, 2, 619);
            let crest = ((w1 * 0.6 + w2 * 0.4) * 5.0).fract();
            let foam = if crest > 0.84 { 0.26 } else { 0.0 };
            let base = 0.76 + w1 * 0.22 + foam;
            [base * 0.92, base * 0.98, base * 1.05, 1.0]
        }
        // 7: Weathered Enamel / Vehicle Metal
        _ => {
            let grit = fbm_tile(u, v, 10, 3, 709);
            let edge = if u < 0.04 || u > 0.96 || v < 0.04 || v > 0.96 { 0.10 } else { 0.0 };
            let luma = 0.85 + grit * 0.16 - edge;
            [luma, luma, luma, 1.0]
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
