pub const TEX_SIZE: u32 = 512;
pub const TEX_LAYERS: u32 = 23;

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

#[inline]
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

struct TexelPbr {
    albedo: [f32; 4],
    height: f32,
    roughness: f32,
    ao: f32,
    normal_strength: f32,
}

#[inline]
fn sample_layer_pbr(layer: u32, u: f32, v: f32) -> TexelPbr {
    match layer {
        // 0: High-Detail Grooved Runway Asphalt — fine aggregate grit, rubber touchdown tracks, drainage grooves, tar cracks
        0 => {
            let coarse = fbm_tile(u, v, 12, 3, 11);
            let grit = value_noise_tile(u, v, 96, 19);
            let streak = fbm_tile(u * 0.5, v * 2.5, 10, 2, 29);
            let rubber_dist = ((u - 0.5).abs() * 2.4).clamp(0.0, 1.0);
            let skid = (1.0 - rubber_dist) * (0.35 + 0.65 * streak);
            let groove = if (v * 36.0).fract() < 0.13 { 1.0 } else { 0.0 };
            let crack = if (fbm_tile(u, v, 6, 3, 47) - 0.5).abs() < 0.010 { 1.0 } else { 0.0 };
            let val = (0.74 + coarse * 0.15 + grit * 0.16 - skid * 0.18 - groove * 0.08 - crack * 0.24).clamp(0.30, 1.0);
            TexelPbr {
                albedo: [val, val * 1.01, val * 1.03, 1.0],
                height: grit * 0.68 + coarse * 0.32 - groove * 0.30 - crack * 0.58,
                roughness: (0.86 - skid * 0.28 + grit * 0.04).clamp(0.58, 0.90),
                ao: (1.0 - groove * 0.24 - crack * 0.48).clamp(0.32, 1.0),
                normal_strength: 3.0,
            }
        }
        // 1: Natural Coastal Chaparral, Dry Golden Grass, Meadow & Rock Loam
        1 => {
            let su = u + 0.06 * fbm_tile(u, v, 4, 2, 71);
            let sv = v + 0.05 * fbm_tile(u, v, 6, 2, 83);
            let macro_n = fbm_tile(su, sv, 6, 3, 101);
            let ochre = fbm_tile(u * 1.5, v * 1.5, 8, 2, 127);
            let detail = value_noise_tile(u, v, 64, 137);
            let strata = (macro_n * 0.68 + detail * 0.32).clamp(0.0, 1.0);
            let dry = (ochre - 0.45).clamp(0.0, 0.45);
            let r = (0.68 + strata * 0.34 + dry * 0.32).clamp(0.35, 1.0);
            let g = (0.72 + strata * 0.32 + dry * 0.14).clamp(0.38, 1.0);
            let b = (0.62 + strata * 0.28 - dry * 0.08).clamp(0.30, 0.95);
            TexelPbr {
                albedo: [r, g, b, 1.0],
                height: macro_n * 0.68 + detail * 0.32,
                roughness: (0.94 - strata * 0.14).clamp(0.76, 0.98),
                ao: (0.74 + strata * 0.26).clamp(0.62, 1.0),
                normal_strength: 2.8,
            }
        }
        // 2: Poured Architectural Concrete Slabs — brushed joints, rain weathering streaks, aggregate bump
        2 => {
            let px = (u * 8.0).fract();
            let py = (v * 8.0).fract();
            let seam = if px < 0.025 || py < 0.025 { 1.0 } else { 0.0 };
            let chamfer = if px < 0.052 || py < 0.052 { 0.45 } else { 0.0 };
            let rain_streak = fbm_tile(u * 5.0, v * 0.5, 8, 2, 211);
            let agg = value_noise_tile(u, v, 64, 223);
            let stain = ((0.5 - rain_streak).max(0.0) * 0.28).clamp(0.0, 0.18);
            let luma = (0.83 + agg * 0.10 - stain - seam * 0.28).clamp(0.34, 1.0);
            TexelPbr {
                albedo: [luma, luma * 0.99, luma * 0.97, 1.0],
                height: 0.66 + agg * 0.20 + rain_streak * 0.12 - seam * 0.58 - chamfer * 0.16,
                roughness: (0.68 + agg * 0.18 + stain * 0.4 + seam * 0.18).clamp(0.54, 0.96),
                ao: (1.0 - seam * 0.64 - chamfer * 0.16 - stain * 0.4).clamp(0.24, 1.0),
                normal_strength: 2.7,
            }
        }
        // 3: Dark Mirrored Curtain-Wall Skyscraper Glass & Anodized Mullions (sparse warm/cool lit offices)
        3 => {
            let gx = (u * 8.0).floor() as i32;
            let gy = (v * 8.0).floor() as i32;
            let fx = (u * 8.0).fract();
            let fy = (v * 8.0).fract();
            let in_pane = fx > 0.10 && fx < 0.90 && fy > 0.14 && fy < 0.86;
            if !in_pane {
                // Dark anodized steel/aluminum structural spandrels & vertical mullions
                let metal = 0.20 + value_noise_tile(u, v, 24, 307) * 0.06;
                TexelPbr {
                    albedo: [metal, metal * 1.02, metal * 1.06, 0.0],
                    height: 0.92,
                    roughness: 0.34,
                    ao: 0.92,
                    normal_strength: 3.2,
                }
            } else {
                let h = hash2(gx, gy, 331);
                let floor_h = hash2(0, gy, 353);
                let is_lit = h > 0.72 && floor_h > 0.42;
                let near_frame = fx < 0.15 || fx > 0.85 || fy < 0.19 || fy > 0.81;
                if is_lit {
                    let curtain = if fy < 0.34 { 0.65 } else { 1.0 };
                    let rgb = if h > 0.88 {
                        [0.52 * curtain, 0.84 * curtain, 1.0]
                    } else {
                        [1.0 * curtain, 0.76 * curtain, 0.40]
                    };
                    TexelPbr {
                        albedo: [rgb[0], rgb[1], rgb[2], 0.90],
                        height: 0.32,
                        roughness: 0.03,
                        ao: if near_frame { 0.62 } else { 0.98 },
                        normal_strength: 3.2,
                    }
                } else {
                    // Deep reflective dark architectural curtain-wall glass
                    TexelPbr {
                        albedo: [0.03, 0.06, 0.10, 0.0],
                        height: 0.28,
                        roughness: 0.03,
                        ao: if near_frame { 0.52 } else { 0.96 },
                        normal_strength: 3.2,
                    }
                }
            }
        }
        // 4: Satin Rift-Cut Architectural Walnut Planking with Bevel Seams
        4 => {
            let plank = (v * 6.0).fract();
            let seam = if plank < 0.026 { 1.0 } else { 0.0 };
            let bevel = if plank < 0.055 { 0.45 } else { 0.0 };
            let grain_arg = (v * 48.0) + fbm_tile(u, v * 2.0, 5, 2, 401) * 7.5;
            let fiber = value_noise_tile(u * 2.0, v, 64, 419);
            let rings = 0.5 + 0.5 * grain_arg.sin();
            let r = (0.74 + rings * 0.20 + fiber * 0.05 - seam * 0.38).clamp(0.20, 1.0);
            let g = (0.61 + rings * 0.16 + fiber * 0.04 - seam * 0.34).clamp(0.15, 0.92);
            let b = (0.46 + rings * 0.11 + fiber * 0.03 - seam * 0.28).clamp(0.11, 0.80);
            TexelPbr {
                albedo: [r, g, b, 1.0],
                height: 0.58 + rings * 0.16 + fiber * 0.08 - seam * 0.60 - bevel * 0.18,
                roughness: (0.28 + (1.0 - rings) * 0.14 + seam * 0.32).clamp(0.24, 0.78),
                ao: (1.0 - seam * 0.70 - bevel * 0.18).clamp(0.22, 1.0),
                normal_strength: 2.0,
            }
        }
        // 5: Riveted Aircraft Aluminum Panels & Tinted Oval Cabin Windows
        5 => {
            let pu = (u * 8.0).fract();
            let pv = (v * 12.0).fract();
            let seam = if pu < 0.020 || pv < 0.018 { 1.0 } else { 0.0 };
            let rivet_u = (u * 64.0).fract();
            let rivet_v = if pu < 0.065 && pu > 0.032 && (v * 64.0).fract() > 0.35 && (v * 64.0).fract() < 0.65 {
                1.0
            } else if pv < 0.06 && pv > 0.03 && rivet_u > 0.35 && rivet_u < 0.65 {
                1.0
            } else {
                0.0
            };
            let brushed = value_noise_tile(u, v * 4.0, 24, 503);
            let win_band = (v - 0.25).abs() < 0.034 || (v - 0.75).abs() < 0.034;
            let win_slot = (u * 26.0).fract() > 0.30 && (u * 26.0).fract() < 0.70;
            if win_band && win_slot {
                TexelPbr {
                    albedo: [0.10, 0.16, 0.24, 0.75],
                    height: 0.35,
                    roughness: 0.05,
                    ao: 0.78,
                    normal_strength: 2.2,
                }
            } else {
                let metal = (0.90 + brushed * 0.09 - seam * 0.14 - rivet_u * 0.01).clamp(0.65, 1.0);
                TexelPbr {
                    albedo: [metal, metal, metal * 1.01, 0.0],
                    height: 0.65 + brushed * 0.08 + rivet_v * 0.22 - seam * 0.45,
                    roughness: (0.20 + seam * 0.25 + brushed * 0.06).clamp(0.14, 0.55),
                    ao: (1.0 - seam * 0.48).clamp(0.45, 1.0),
                    normal_strength: 2.4,
                }
            }
        }
        // 6: Ocean Wave Swell & Capillary Ripples
        6 => {
            let w1 = fbm_tile(u * 2.0, v * 3.0, 8, 3, 607);
            let w2 = fbm_tile(u * 3.0 + 0.25, v * 2.0, 14, 2, 619);
            let h = w1 * 0.62 + w2 * 0.38;
            let crest = (h * 6.0).fract();
            let foam = if crest > 0.89 { 0.22 } else { 0.0 };
            let base = 0.76 + h * 0.18 + foam;
            TexelPbr {
                albedo: [base * 0.90, base * 0.97, base * 1.05, 1.0],
                height: h,
                roughness: if foam > 0.01 { 0.32 } else { 0.05 },
                ao: 1.0,
                normal_strength: 1.8,
            }
        }
        // 7: Brushed Aerospace Anodized Aluminum & Clean Architectural Cladding
        7 => {
            let grain = value_noise_tile(u * 0.25, v * 12.0, 48, 709);
            let seam = if u < 0.014 || u > 0.986 || v < 0.014 || v > 0.986 { 1.0 } else { 0.0 };
            let luma = (0.94 + grain * 0.03 - seam * 0.12).clamp(0.75, 1.0);
            TexelPbr {
                albedo: [luma, luma, luma, 1.0],
                height: 0.62 + grain * 0.02 - seam * 0.28,
                roughness: (0.22 + grain * 0.04 + seam * 0.20).clamp(0.16, 0.48),
                ao: (1.0 - seam * 0.35).clamp(0.55, 1.0),
                normal_strength: 0.95,
            }
        }
        // 8: ATC monitor display (colleagues' screens, animated in the shader); 22: the player's own console, starts as the
        // same picture and is overwritten with the live radar / strips frame by `Renderer::update_live_screen`
        8 | 22 => {
            let albedo = sample_atc_screen(u, v);
            TexelPbr {
                albedo,
                height: 0.5,
                roughness: 0.05,
                ao: 1.0,
                normal_strength: 0.0,
            }
        }
        // 11..=14: fuselage livery masks (R = primary colour, G = secondary, B = grey).  u runs nose->tail,
        // v runs round the fuselage from the crown (0) over the belly (0.5) and back, so h = |v-0.5| is 0 at the belly.
        11..=14 => {
            let h = (v - 0.5).abs();
            #[allow(unused_assignments)]
            let (mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32);
            let sm = |e0: f32, e1: f32, x: f32| ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
            // grey belly on every scheme
            b = 1.0 - sm(0.07, 0.10, h);
            match layer {
                11 => {
                    // cheatline under the windows + painted rear fuselage
                    g = sm(0.248, 0.252, h) * (1.0 - sm(0.272, 0.276, h));
                    g = g.max(sm(0.282, 0.285, h) * (1.0 - sm(0.292, 0.295, h)) * 0.0);
                    r = sm(0.90, 0.93, u) * sm(0.10, 0.14, h);
                }
                12 => {
                    // coloured belly up to the window line, pinstripe at the join
                    r = 1.0 - sm(0.21, 0.215, h);
                    g = sm(0.215, 0.218, h) * (1.0 - sm(0.238, 0.241, h));
                    b *= 1.0 - r;
                }
                13 => {
                    // painted crown with a stripe along the window line
                    r = sm(0.34, 0.345, h);
                    g = sm(0.325, 0.328, h) * (1.0 - sm(0.338, 0.341, h));
                }
                _ => {
                    // swoosh sweeping up from the tail
                    let edge = 0.07 + 0.30 * (u - 0.5).max(0.0) * 2.0;
                    r = (1.0 - sm(edge, edge + 0.01, h)) * sm(0.5, 0.52, u);
                    g = sm(edge + 0.012, edge + 0.014, h) * (1.0 - sm(edge + 0.03, edge + 0.032, h)) * sm(0.5, 0.52, u);
                    b *= 1.0 - r;
                }
            }
            TexelPbr { albedo: [r, g, b, 1.0], height: 0.5, roughness: 0.3, ao: 1.0, normal_strength: 0.0 }
        }
        // 15: tail-fin livery mask (u chord LE->TE, v root->tip): R unused, G = emblem + band, B = white tip stripe
        15 => {
            let (du, dv) = (u - 0.55, v - 0.58);
            let disc: f32 = if (du * du * 1.6 + dv * dv) < 0.045 { 1.0 } else { 0.0 };
            let band: f32 = if u + v * 0.35 > 0.62 && u + v * 0.35 < 0.74  { 1.0 } else { 0.0 };
            let tip: f32 = if v > 0.93 { 1.0 } else { 0.0 };
            TexelPbr { albedo: [0.0, disc.max(band), tip, 1.0], height: 0.5, roughness: 0.3, ao: 1.0, normal_strength: 0.0 }
        }
        // 10: Curtain-wall facade tile: two bays wide, one storey high (v=0 top). Mullions, transoms, spandrels,
        // reflective glass with sky gradient, some bays with interior blinds.
        10 => {
            let bay = (u * 2.0).floor() as i32;
            let lu = (u * 2.0).fract();
            let hb = hash2(bay, 3, 1013);
            let mull = lu < 0.03 || lu > 0.97;
            let head = v < 0.10;
            let slab = v > 0.84;
            let transom = (v > 0.095 && v < 0.125) || (v > 0.80 && v < 0.84);
            let mid = (v - 0.46).abs() < 0.012;
            if mull || transom || mid {
                let g = 0.72 + hash2(bay, 5, 1019) * 0.04;
                return_texel([g, g * 1.01, g * 1.03, 1.0], 0.72, 0.30, 0.65, 1.6)
            } else if head || slab {
                let n = value_noise_tile(u * 2.0, v, 16, 1021);
                let g = 0.80 + n * 0.05;
                return_texel([g, g * 0.99, g * 0.96, 1.0], 0.5, 0.82, 0.8, 0.6)
            } else {
                // glass pane
                let t = ((v - 0.125) / 0.7).clamp(0.0, 1.0);
                let sky = 1.0 - t;
                let streak = value_noise_tile(u * 2.0, v * 0.3, 8, 1031);
                let blinds = hb > 0.72;
                let (r, g, b) = if blinds {
                    let slat = ((v * 90.0).fract() - 0.5).abs() * 2.0;
                    let k = 0.50 + 0.12 * slat + 0.05 * streak;
                    (k * 1.0, k * 0.96, k * 0.86)
                } else {
                    let k = 0.20 + 0.40 * sky * sky + streak * 0.07 + hb * 0.05;
                    (k * 0.78, k * 1.0, k * 1.22 + 0.02)
                };
                return_texel([r, g, b, if blinds { 0.4 } else { 1.0 }], if blinds { 0.55 } else { 0.06 }, 0.5, 1.0, 0.0)
            }
        }
        // 16: ground-floor shopfront tile (two bays wide, one storey high, v=0 top): lit fascia sign band, dark-anodised
        // frames, an automatic double door in the left bay, merchandise window in the right bay, stone kick plate.
        // alpha < 0.7 marks lit interior / sign surfaces (the shader makes them glow at night).
        16 => {
            let bay = (u * 2.0).floor() as i32;
            let lu = (u * 2.0).fract();
            let hb = hash2(bay, 7, 1103);
            let frame = |g: f32| return_texel([g, g * 1.02, g * 1.06, 1.0], 0.45, 0.35, 0.7, 1.4);
            if v < 0.16 {
                // fascia sign band: tinted panel with a lettering-like dark strip
                let strip = lu > 0.14 && lu < 0.86 && (v - 0.08).abs() < 0.028;
                let tint = [[0.95, 0.35, 0.22], [0.15, 0.45, 0.85], [0.95, 0.80, 0.20], [0.20, 0.65, 0.40]][(hb * 4.0) as usize % 4];
                if strip {
                    let notch = ((lu * 38.0).fract() - 0.5).abs() < 0.14;
                    let k = if notch { 0.97 } else { 0.18 };
                    return_texel([k, k, k * 0.96, 0.4], 0.4, 0.4, 1.0, 0.0)
                } else {
                    return_texel([tint[0] * 0.8, tint[1] * 0.8, tint[2] * 0.8, 0.4], 0.45, 0.4, 1.0, 0.0)
                }
            } else if v < 0.185 || lu < 0.025 || lu > 0.975 {
                frame(0.15 + hash2(bay, 3, 1109) * 0.03)
            } else if v > 0.93 {
                let n = value_noise_tile(u * 2.0, v, 24, 1117);
                let g = 0.42 + n * 0.12;
                return_texel([g, g * 0.97, g * 0.92, 1.0], 0.55, 0.5, 0.8, 2.2)
            } else if bay % 2 == 0 {
                // entrance bay: double doors with push bars
                let door = lu > 0.12 && lu < 0.88;
                let mid = (lu - 0.5).abs() < 0.012;
                let bar = (v > 0.56 && v < 0.585) && ((lu > 0.40 && lu < 0.47) || (lu > 0.53 && lu < 0.60));
                let rail = v > 0.36 && v < 0.375;
                let tr = v > 0.185 && v < 0.215;
                if !door || mid || bar || tr || (door && rail) {
                    frame(0.16 + if bar { 0.55 } else { 0.0 })
                } else {
                    let g = 0.55 + (1.0 - v) * 0.2;
                    return_texel([g * 1.0, g * 0.84, g * 0.58, 0.45], 0.05, 0.5, 1.0, 0.0)
                }
            } else {
                // display window: warm interior, shelves, goods silhouettes
                let shelf = (v - 0.55).abs() < 0.012 || (v - 0.74).abs() < 0.012;
                let gh = hash2((lu * 6.0).floor() as i32, ((v * 8.0).floor()) as i32, 1123);
                if shelf {
                    frame(0.22)
                } else if gh > 0.62 && v > 0.40 && v < 0.93 {
                    let c = [[0.85, 0.30, 0.25], [0.25, 0.55, 0.85], [0.90, 0.80, 0.35], [0.35, 0.75, 0.50]][(gh * 7.0) as usize % 4];
                    return_texel([c[0] * 0.8, c[1] * 0.8, c[2] * 0.8, 0.45], 0.4, 0.5, 1.0, 0.0)
                } else {
                    let g = 0.50 + (1.0 - v) * 0.22;
                    return_texel([g, g * 0.86, g * 0.62, 0.45], 0.05, 0.5, 1.0, 0.0)
                }
            }
        }
        // 17: single-ply roof membrane: light grey sheet with heat-welded seams every ~2 m, tar patches, drain stains
        17 => {
            let seam = (u * 6.0).fract();
            let line = seam < 0.018 || seam > 0.982;
            let n = value_noise_tile(u, v, 16, 1201);
            let n2 = value_noise_tile(u, v, 64, 1213);
            let stain = value_noise_tile(u, v, 6, 1217);
            let patch = hash2((u * 3.0).floor() as i32, (v * 3.0).floor() as i32, 1223) > 0.955
                && ((u * 3.0).fract() > 0.2 && (u * 3.0).fract() < 0.7 && (v * 3.0).fract() > 0.3 && (v * 3.0).fract() < 0.6);
            let mut g = 0.66 + n * 0.08 + n2 * 0.04 - stain * 0.10;
            if line {
                g -= 0.12;
            }
            if patch {
                g = 0.42 + n2 * 0.05;
            }
            return_texel([g, g * 0.99, g * 0.96, 1.0], if patch { 0.95 } else { 0.72 }, 0.5 + if line { -0.2 } else { 0.0 }, if line { 0.7 } else { 1.0 }, 1.6)
        }
        // 18: polished terrazzo / porcelain floor (2 x 2 large tiles per repeat): mineral chips in a pale matrix, per-tile
        // tone shifts, hairline grout joints, glossy with chip-scale roughness variation
        18 => {
            let (tx, ty) = ((u * 2.0).floor() as i32, (v * 2.0).floor() as i32);
            let (fu, fv) = ((u * 2.0).fract(), (v * 2.0).fract());
            let j = fu.min(1.0 - fu).min(fv.min(1.0 - fv)) * 2.0; // 0 at a joint
            let joint = if j < 0.012 { 1.0 } else { 0.0 };
            let bevel = (j / 0.03).clamp(0.0, 1.0);
            let tone = hash2(tx, ty, 1301);
            let n1 = value_noise_tile(u, v, 24, 1303);
            let chip_n = value_noise_tile(u, v, 140, 1307);
            let chip_n2 = value_noise_tile(u, v, 90, 1309);
            let chip = if chip_n > 0.80 { 1.0 } else { 0.0 };
            let chip2 = if chip_n2 > 0.84 { 1.0 } else { 0.0 };
            let veil = value_noise_tile(u, v, 5, 1311);
            let base = 0.80 + tone * 0.07 + (n1 - 0.5) * 0.06 + (veil - 0.5) * 0.05;
            let g = (base - chip * 0.22 - chip2 * 0.12 - joint * 0.35).clamp(0.2, 1.0);
            let warm = (tone - 0.5) * 0.02;
            TexelPbr {
                albedo: [g + warm, g, g - warm, 1.0],
                height: 0.5 + chip * 0.02 - joint * 0.10 + (1.0 - bevel) * -0.04,
                roughness: (0.14 + chip * 0.08 + n1 * 0.05 + joint * 0.5).clamp(0.08, 0.7),
                ao: (1.0 - joint * 0.5).clamp(0.4, 1.0),
                normal_strength: 0.6,
            }
        }
        // 19: eggshell wall paint over plasterboard: roller stipple, faint trowel mottling, soft stains near the bottom
        19 => {
            let stip = value_noise_tile(u, v, 120, 1401);
            let stip2 = value_noise_tile(u, v, 48, 1403);
            let mott = value_noise_tile(u, v, 6, 1405);
            let roll = value_noise_tile(u * 0.25, v, 20, 1407);
            let g = (0.93 + (mott - 0.5) * 0.06 + (roll - 0.5) * 0.03 + (stip - 0.5) * 0.025).clamp(0.6, 1.0);
            TexelPbr {
                albedo: [g, g * 0.995, g * 0.985, 1.0],
                height: 0.5 + (stip - 0.5) * 0.25 + (stip2 - 0.5) * 0.15,
                roughness: (0.62 + (stip2 - 0.5) * 0.10 + (mott - 0.5) * 0.10).clamp(0.4, 0.85),
                ao: 1.0,
                normal_strength: 0.8,
            }
        }
        // 20: suspended acoustic ceiling: 2 x 2 tiles (600 mm) per repeat, recessed T-grid, pinhole perforations, fissures
        20 => {
            let (fu, fv) = ((u * 2.0).fract(), (v * 2.0).fract());
            let d = fu.min(1.0 - fu).min(fv.min(1.0 - fv));
            let grid = if d < 0.012 { 1.0 } else { 0.0 };
            let lip = if d < 0.03 { 1.0 } else { 0.0 };
            let (tx, ty) = ((u * 2.0).floor() as i32, (v * 2.0).floor() as i32);
            let tone = hash2(tx, ty, 1501);
            let pin = value_noise_tile(u, v, 150, 1503);
            let hole = if pin > 0.86 { 1.0 } else { 0.0 };
            let fis = value_noise_tile(u, v, 36, 1505);
            let fis2 = value_noise_tile(u * 2.0, v, 18, 1507);
            let g = (0.90 + tone * 0.04 + (fis - 0.5) * 0.06 + (fis2 - 0.5) * 0.04 - hole * 0.22 - grid * 0.55 - lip * 0.04).clamp(0.2, 1.0);
            TexelPbr {
                albedo: [g, g, g * 0.99, 1.0],
                height: 0.5 + (fis - 0.5) * 0.2 - hole * 0.3 - lip * 0.2 + grid * 0.25,
                roughness: if grid > 0.5 { 0.45 } else { 0.93 },
                ao: (1.0 - hole * 0.3 - lip * 0.3).clamp(0.4, 1.0),
                normal_strength: 1.4,
            }
        }
        // 21: galvanised steel bar grating (walkways, catwalks): 20 bearing bars and 6 twisted cross rods per repeat
        //     (0.6 m tile = 30 mm x 100 mm mesh), zinc spangle on the bars, dark void between them
        21 => {
            let fv = (v * 20.0).fract();
            let fu = (u * 6.0).fract();
            let bar_d = (fv - 0.5).abs(); // 0 at the bar centre line
            let bar = 1.0 - ((bar_d - 0.13) / 0.04).clamp(0.0, 1.0);
            let rod_d = (fu - 0.5).abs();
            let rod = 1.0 - ((rod_d - 0.035) / 0.03).clamp(0.0, 1.0);
            let metal = bar.max(rod * 0.92);
            let span = hash2((u * 6.0).floor() as i32, (v * 20.0).floor() as i32, 2101);
            let spangle = value_noise_tile(u, v, 64, 2103);
            let grime = value_noise_tile(u, v, 6, 2107);
            let wear = value_noise_tile(u, v, 18, 2109);
            let zinc = 0.58 + (spangle - 0.5) * 0.16 + span * 0.05 - grime * 0.12 + (wear - 0.5) * 0.06;
            let void = 0.045 + grime * 0.03;
            let g = void + (zinc - void) * metal;
            TexelPbr {
                albedo: [g * 0.99, g, g * 1.02, 1.0],
                height: 0.12 + metal * 0.80 - rod * 0.08 + (spangle - 0.5) * 0.04 * metal,
                roughness: (0.36 + (1.0 - spangle) * 0.14 + grime * 0.2 + (1.0 - metal) * 0.4).clamp(0.2, 0.95),
                ao: (0.22 + metal * 0.78).clamp(0.2, 1.0),
                normal_strength: 2.6,
            }
        }
        // 9: Layered Slate / Terracotta Roof Shingles
        _ => {
            let row = (v * 14.0).floor() as i32;
            let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
            let fy = (v * 14.0).fract();
            let fx = (u * 10.0 + stagger).fract();
            let seam_y = if fy < 0.09 { 1.0 } else { 0.0 };
            let seam_x = if fx < 0.05 { 1.0 } else { 0.0 };
            let tile_var = hash2((u * 10.0 + stagger).floor() as i32, row, 907);
            let grit = value_noise_tile(u, v, 32, 919);
            let val = (0.72 + tile_var * 0.18 + grit * 0.08 - seam_y * 0.24 - seam_x * 0.18).clamp(0.32, 1.0);
            TexelPbr {
                albedo: [val, val * 0.98, val * 0.95, 1.0],
                height: (0.4 + fy * 0.45 + tile_var * 0.12 + grit * 0.08 - seam_x * 0.25 - seam_y * 0.30).clamp(0.0, 1.0),
                roughness: (0.74 + grit * 0.16).clamp(0.58, 0.94),
                ao: (1.0 - seam_y * 0.52 - seam_x * 0.35).clamp(0.35, 1.0),
                normal_strength: 3.2,
            }
        }
    }
}

fn return_texel(albedo: [f32; 4], roughness: f32, height: f32, ao: f32, normal_strength: f32) -> TexelPbr {
    TexelPbr { albedo, height, roughness, ao, normal_strength }
}

fn sample_atc_screen(u: f32, v: f32) -> [f32; 4] {
    if v < 0.055 {
        return [0.88, 0.90, 0.94, 0.45];
    }
    if v > 0.89 && u > 0.22 && u < 0.78 {
        return [0.76, 0.82, 0.92, 0.55];
    }
    let in_win = u > 0.05 && u < 0.95 && v > 0.08 && v < 0.87;
    if !in_win {
        return [0.10, 0.26, 0.56, 0.35];
    }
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

/// Generates dual (Albedo RGBA8, PBR NormalXY+Roughness+AO RGBA8) procedural 10-layer texture arrays
/// at arbitrary resolution (512x512 for Web Demo, 1024x1024 for Native Desktop Ultra GPU).
pub fn generate_pbr_texture_arrays(size: u32) -> (Vec<u8>, Vec<u8>) {
    let px_count = (size * size) as usize;
    let layer_bytes = px_count * 4;
    let mut albedo_out = vec![0u8; layer_bytes * TEX_LAYERS as usize];
    let mut pbr_out = vec![0u8; layer_bytes * TEX_LAYERS as usize];

    let mut heights = vec![0.0_f32; px_count];
    let mut roughs = vec![0.5_f32; px_count];
    let mut aos = vec![1.0_f32; px_count];
    let s = size as i32;
    let inv_size = 1.0 / size as f32;

    for layer in 0..TEX_LAYERS {
        let base = layer as usize * layer_bytes;
        let mut n_str = 2.0_f32;

        for y in 0..size {
            let v = y as f32 * inv_size;
            let row = (y * size) as usize;
            for x in 0..size {
                let u = x as f32 * inv_size;
                let t = sample_layer_pbr(layer, u, v);
                if x == 0 && y == 0 {
                    n_str = t.normal_strength;
                }
                let idx = row + x as usize;
                heights[idx] = t.height;
                roughs[idx] = t.roughness;
                aos[idx] = t.ao;

                let p = base + idx * 4;
                albedo_out[p] = to_u8(t.albedo[0]);
                albedo_out[p + 1] = to_u8(t.albedo[1]);
                albedo_out[p + 2] = to_u8(t.albedo[2]);
                albedo_out[p + 3] = to_u8(t.albedo[3]);
            }
        }

        // Convert heightfield into crisp tileable tangent-space normal map via wraparound Sobel gradients
        for y in 0..s {
            let ym = (y - 1).rem_euclid(s) as usize;
            let y0 = y as usize;
            let yp = (y + 1).rem_euclid(s) as usize;
            let w_ym = ym * size as usize;
            let w_y0 = y0 * size as usize;
            let w_yp = yp * size as usize;
            for x in 0..s {
                let xm = (x - 1).rem_euclid(s) as usize;
                let x0 = x as usize;
                let xp = (x + 1).rem_euclid(s) as usize;

                let (nx, ny) = if n_str <= 0.01 {
                    (0.5, 0.5)
                } else {
                    let tl = heights[w_ym + xm];
                    let t = heights[w_ym + x0];
                    let tr = heights[w_ym + xp];
                    let l = heights[w_y0 + xm];
                    let r = heights[w_y0 + xp];
                    let bl = heights[w_yp + xm];
                    let b = heights[w_yp + x0];
                    let br = heights[w_yp + xp];

                    let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
                    let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
                    let vx = -dx * n_str;
                    let vy = -dy * n_str;
                    let vz = 1.0_f32;
                    let inv_len = 1.0 / (vx * vx + vy * vy + vz * vz).sqrt();
                    (vx * inv_len * 0.5 + 0.5, vy * inv_len * 0.5 + 0.5)
                };

                let idx = w_y0 + x0;
                let p = base + idx * 4;
                pbr_out[p] = to_u8(nx);
                pbr_out[p + 1] = to_u8(ny);
                pbr_out[p + 2] = to_u8(roughs[idx]);
                pbr_out[p + 3] = to_u8(aos[idx]);
            }
        }
    }

    (albedo_out, pbr_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_textures_valid_and_varied() {
        let test_size = 128;
        let (albedo, pbr) = generate_pbr_texture_arrays(test_size);
        let expected = (test_size * test_size * 4 * TEX_LAYERS) as usize;
        assert_eq!(albedo.len(), expected);
        assert_eq!(pbr.len(), expected);
        let layer_len = (test_size * test_size * 4) as usize;
        for l in 0..TEX_LAYERS as usize {
            let a_slice = &albedo[l * layer_len..(l + 1) * layer_len];
            let first = a_slice[0];
            assert!(l == 15 || a_slice.iter().step_by(4).any(|&px| px != first), "Albedo layer {} is flat!", l);
            let p_slice = &pbr[l * layer_len..(l + 1) * layer_len];
            if l != 8 && l < 11 {
                let fnx = p_slice[0];
                assert!(p_slice.iter().step_by(4).any(|&px| px != fnx), "Normal map layer {} is flat!", l);
            }
        }
    }
}

/// Replace selected procedural layers with baked CC0 photo-scanned PBR materials (see tools/bake_textures.py).
/// Photo albedo is luminance-matched to the procedural layer it replaces so existing material tints stay valid.
pub fn apply_photo_layers(size: u32, albedo: &mut [u8], pbr: &mut [u8]) {
    if size != 1024 {
        return;
    }
    let Some(root) = crate::data::real::geo::assets_root() else { return };
    let dir = root.join("textures");
    let layer_bytes = (size * size * 4) as usize;
    let load = |name: String| -> Option<Vec<u8>> {
        let f = std::fs::File::open(dir.join(name)).ok()?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::IDENTITY);
        let mut r = dec.read_info().ok()?;
        let mut buf = vec![0u8; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).ok()?;
        (info.width == size && info.height == size && info.color_type == png::ColorType::Rgba && buf.len() >= layer_bytes).then_some(buf)
    };
    let lum_mean = |d: &[u8]| -> f32 {
        let mut s = 0.0f64;
        for p in d.chunks_exact(4).step_by(7) {
            s += (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0;
        }
        (s / (d.len() / 4 / 7) as f64) as f32
    };
    for layer in [0usize, 1, 2, 9] {
        let (Some(mut a), Some(p)) = (load(format!("L{layer}_albedo.png")), load(format!("L{layer}_pbr.png"))) else { continue };
        let base = layer * layer_bytes;
        let target = lum_mean(&albedo[base..base + layer_bytes]);
        let have = lum_mean(&a).max(0.01);
        let k = (target / have).clamp(0.35, 3.0);
        for px in a.chunks_exact_mut(4) {
            for c in 0..3 {
                px[c] = (px[c] as f32 * k).min(255.0) as u8;
            }
        }
        albedo[base..base + layer_bytes].copy_from_slice(&a[..layer_bytes]);
        pbr[base..base + layer_bytes].copy_from_slice(&p[..layer_bytes]);
    }
}

/// Full box-filtered mip chain for a layer-major RGBA8 array. Level 0 is `data` itself.
pub fn build_mip_chain(data: &[u8], size: u32, layers: u32) -> Vec<Vec<u8>> {
    let mut levels = vec![data.to_vec()];
    let mut s = size as usize;
    while s > 1 {
        let ns = s / 2;
        let prev = levels.last().unwrap();
        let mut next = vec![0u8; ns * ns * 4 * layers as usize];
        for l in 0..layers as usize {
            let pb = l * s * s * 4;
            let nb = l * ns * ns * 4;
            for y in 0..ns {
                for x in 0..ns {
                    for c in 0..4 {
                        let i = |xx: usize, yy: usize| prev[pb + (yy * s + xx) * 4 + c] as u32;
                        let v = i(2 * x, 2 * y) + i(2 * x + 1, 2 * y) + i(2 * x, 2 * y + 1) + i(2 * x + 1, 2 * y + 1);
                        next[nb + (y * ns + x) * 4 + c] = ((v + 2) / 4) as u8;
                    }
                }
            }
        }
        levels.push(next);
        s = ns;
    }
    levels
}

// ---------------------------------------------------------------------------------------------------------------------
// GLB-embedded model textures (aircraft / vehicles / tower shell), see render/models.rs
// ---------------------------------------------------------------------------------------------------------------------

/// GPU arrays for the GLB texture sets.  `*_base` is sRGB (hardware decodes before filtering), `*_nrm` is linear
/// RGBA = (normal.x, normal.y, roughness / 0.8, metallic).  `tile_*` hold the tileable families (square), `fus_*` the
/// per-aircraft fuselage maps in (t along, angle around) space.
pub struct ModelTexGpu {
    pub tile_base: wgpu::TextureView,
    pub tile_nrm: wgpu::TextureView,
    pub fus_base: wgpu::TextureView,
    pub fus_nrm: wgpu::TextureView,
    pub bytes: usize,
}

fn srgb_to_lin_lut() -> [f32; 256] {
    let mut t = [0.0f32; 256];
    for (i, v) in t.iter_mut().enumerate() {
        let c = i as f32 / 255.0;
        *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    }
    t
}

fn lin_to_srgb_u8(l: f32) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// Box-filtered mip chain of a layer-major RGBA8 array (`w x h` per layer); `srgb` averages the colour channels in linear light.
fn mip_chain_rgba(data: Vec<u8>, w: usize, h: usize, layers: usize, srgb: bool) -> Vec<(usize, usize, Vec<u8>)> {
    let lut = srgb_to_lin_lut();
    let mut levels = vec![(w, h, data)];
    let (mut cw, mut ch) = (w, h);
    while cw > 1 || ch > 1 {
        let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
        let prev = &levels.last().unwrap().2;
        let mut next = vec![0u8; nw * nh * 4 * layers];
        for l in 0..layers {
            let pb = l * cw * ch * 4;
            let nb = l * nw * nh * 4;
            for y in 0..nh {
                let y0 = (2 * y).min(ch - 1);
                let y1 = (2 * y + 1).min(ch - 1);
                for x in 0..nw {
                    let x0 = (2 * x).min(cw - 1);
                    let x1 = (2 * x + 1).min(cw - 1);
                    for c in 0..4 {
                        let px = [pb + (y0 * cw + x0) * 4 + c, pb + (y0 * cw + x1) * 4 + c, pb + (y1 * cw + x0) * 4 + c, pb + (y1 * cw + x1) * 4 + c];
                        let o = nb + (y * nw + x) * 4 + c;
                        if srgb && c < 3 {
                            let s: f32 = px.iter().map(|&i| lut[prev[i] as usize]).sum::<f32>() * 0.25;
                            next[o] = lin_to_srgb_u8(s);
                        } else {
                            next[o] = ((px.iter().map(|&i| prev[i] as u32).sum::<u32>() + 2) / 4) as u8;
                        }
                    }
                }
            }
        }
        levels.push((nw, nh, next));
        cw = nw;
        ch = nh;
    }
    levels
}

fn upload_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    sets: &[&[u8]],
    w: u32,
    h: u32,
    srgb: bool,
    skip_mips: u32,
    bytes: &mut usize,
) -> wgpu::TextureView {
    let layers = sets.len().max(1);
    let (w, h) = (w as usize, h as usize);
    let mut data = Vec::with_capacity(w * h * 4 * layers);
    for s in sets {
        data.extend_from_slice(s);
    }
    if sets.is_empty() {
        data = if srgb { vec![255u8; w * h * 4] } else { [128u8, 128, 204, 255].repeat(w * h) };
    }
    let chain = mip_chain_rgba(data, w, h, layers, srgb);
    let skip = (skip_mips as usize).min(chain.len().saturating_sub(1));
    let chain = &chain[skip..];
    let (tw, th) = (chain[0].0 as u32, chain[0].1 as u32);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: layers as u32 },
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (lvl, (lw, lh, px)) in chain.iter().enumerate() {
        *bytes += px.len();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: lvl as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            px,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*lw as u32 * 4), rows_per_image: Some(*lh as u32) },
            wgpu::Extent3d { width: *lw as u32, height: *lh as u32, depth_or_array_layers: layers as u32 },
        );
    }
    tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

/// Upload every texture set found in the GLB library.  `skip_mips` drops that many top mip levels (low-memory targets).
pub fn upload_model_textures(device: &wgpu::Device, queue: &wgpu::Queue, skip_mips: u32) -> ModelTexGpu {
    use crate::render::models::{lib, FUS_H, FUS_W, TILE_RES};
    let t = &lib().tex;
    let mut bytes = 0usize;
    let tb: Vec<&[u8]> = t.tiles.iter().map(|s| s.base.as_slice()).collect();
    let tn: Vec<&[u8]> = t.tiles.iter().map(|s| s.nrm.as_slice()).collect();
    let fb: Vec<&[u8]> = t.fus.iter().map(|s| s.base.as_slice()).collect();
    let fn_: Vec<&[u8]> = t.fus.iter().map(|s| s.nrm.as_slice()).collect();
    let tr = if tb.is_empty() { 4 } else { TILE_RES };
    let (fw, fh) = if fb.is_empty() { (4, 4) } else { (FUS_W, FUS_H) };
    let tile_base = upload_array(device, queue, "model_tile_base", &tb, tr, tr, true, skip_mips, &mut bytes);
    let tile_nrm = upload_array(device, queue, "model_tile_nrm", &tn, tr, tr, false, skip_mips, &mut bytes);
    let fus_base = upload_array(device, queue, "model_fus_base", &fb, fw, fh, true, skip_mips, &mut bytes);
    let fus_nrm = upload_array(device, queue, "model_fus_nrm", &fn_, fw, fh, false, skip_mips, &mut bytes);
    ModelTexGpu { tile_base, tile_nrm, fus_base, fus_nrm, bytes }
}
